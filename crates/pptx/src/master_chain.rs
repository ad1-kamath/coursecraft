//! Slide masters and layouts as CourseCraft masters and layouts (M88).
//!
//! A PowerPoint slide shows, under its own shapes, the non-placeholder shapes of its layout and
//! of that layout's master. They are imported once per part: each used slide master becomes a
//! course master and each used slide layout a layout under it (`Slide::master` names the
//! parent), and a slide's `master` names its layout. A layout and master without any drawn
//! shape link to nothing, so a deck without shared graphics imports as before.

use std::collections::{HashMap, HashSet};

use coursecraft_course::{Object, ObjectKind, Slide};

use crate::archive::Entries;
use crate::master_layout::{
    GroupTransform, PlaceholderResolver, SlideLayout, process_non_placeholder_children,
};
use crate::tables_charts::parse_table_styles;
use crate::xml_tree::XmlNode;
use crate::{Limits, PptxError, SlideContext, SlideTracker};

/// The drawn (non-placeholder) shapes of one master or layout part, and its name.
struct PartObjects {
    objects: Vec<Object>,
    name: Option<String>,
}

/// Everything `import_pptx` needs from the master and layout parts while it walks the slides.
#[derive(Default)]
pub(crate) struct MasterChain {
    parts: HashMap<String, PartObjects>,
    master_ids: HashMap<String, String>,
    layout_ids: HashMap<String, String>,
    /// The course masters and layouts made so far, in creation order.
    pub(crate) masters: Vec<Slide>,
}

/// What one slide needs to import its chain.
pub(crate) struct ChainParams<'a, 'z> {
    pub(crate) layout: &'a SlideLayout,
    pub(crate) entries: &'a Entries<'z>,
    pub(crate) limits: &'a Limits,
    pub(crate) slide_parts: &'a HashMap<String, String>,
    pub(crate) slide_idx: usize,
}

/// The media state the parts import into.
pub(crate) struct MediaState<'a> {
    pub(crate) imported_media: &'a mut Vec<(String, Vec<u8>)>,
    pub(crate) existing_media_names: &'a mut HashSet<String>,
    pub(crate) media_by_archive_path: &'a mut HashMap<String, String>,
}

impl MasterChain {
    /// The id a slide using `layout_path` / `master_path` takes as its `master`, creating the
    /// course master and layout on first use; `None` when neither part draws anything.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn link(
        &mut self,
        layout_path: Option<&str>,
        master_path: Option<&str>,
        layout_hides_master: bool,
        params: &ChainParams<'_, '_>,
        resolver: &mut PlaceholderResolver,
        media: &mut MediaState<'_>,
        report: &mut Vec<crate::ReportItem>,
    ) -> Result<Option<String>, PptxError> {
        // The master is imported with its own colours only (no layout colour-map override
        // and no layout placeholder lookup): it is shared by every layout and slide below it.
        if let Some(path) = master_path {
            self.ensure_part(path, None, true, params, resolver, media, report)?;
        }
        if let Some(path) = layout_path {
            self.ensure_part(path, Some(path), false, params, resolver, media, report)?;
        }
        let draws = |chain: &Self, path: Option<&str>| {
            path.and_then(|p| chain.parts.get(p))
                .is_some_and(|part| !part.objects.is_empty())
        };
        if !draws(self, master_path) && !draws(self, layout_path) {
            return Ok(None);
        }
        let master_id = master_path.map(|path| self.master_record(path));
        let Some(layout_path) = layout_path else {
            return Ok(master_id);
        };
        Ok(Some(self.layout_record(
            layout_path,
            master_id,
            layout_hides_master,
        )))
    }

    fn master_record(&mut self, path: &str) -> String {
        if let Some(id) = self.master_ids.get(path) {
            return id.clone();
        }
        let n = self.master_ids.len().saturating_add(1);
        let id = format!("master{n}");
        let mut objects = self
            .parts
            .get(path)
            .map(|part| part.objects.clone())
            .unwrap_or_default();
        prefix_ids(&mut objects, &format!("m{n}_"));
        let title = self
            .parts
            .get(path)
            .and_then(|part| part.name.clone())
            .unwrap_or_else(|| format!("Slide master {n}"));
        self.masters.push(blank_master(&id, title, None, objects));
        self.master_ids.insert(path.to_owned(), id.clone());
        id
    }

    fn layout_record(&mut self, path: &str, parent: Option<String>, hides_master: bool) -> String {
        if let Some(id) = self.layout_ids.get(path) {
            return id.clone();
        }
        let n = self.layout_ids.len().saturating_add(1);
        let id = format!("layout{n}");
        let mut objects = self
            .parts
            .get(path)
            .map(|part| part.objects.clone())
            .unwrap_or_default();
        prefix_ids(&mut objects, &format!("l{n}_"));
        let title = self
            .parts
            .get(path)
            .and_then(|part| part.name.clone())
            .unwrap_or_else(|| format!("Layout {n}"));
        let mut layout = blank_master(&id, title, parent, objects);
        layout.hide_master_graphics = hides_master;
        self.masters.push(layout);
        self.layout_ids.insert(path.to_owned(), id.clone());
        id
    }

    /// Import the shapes of part `path` once.
    #[allow(clippy::too_many_arguments)]
    fn ensure_part(
        &mut self,
        path: &str,
        layout_path: Option<&str>,
        is_master: bool,
        params: &ChainParams<'_, '_>,
        resolver: &mut PlaceholderResolver,
        media: &mut MediaState<'_>,
        report: &mut Vec<crate::ReportItem>,
    ) -> Result<(), PptxError> {
        if self.parts.contains_key(path) {
            return Ok(());
        }
        let mut objects: Vec<Object> = Vec::new();
        let mut name = None;
        if let Some(tree) = resolver.tree(params.entries, path).cloned() {
            name = tree
                .child("cSld")
                .and_then(|c| c.attr("name"))
                .map(str::trim)
                .filter(|n| !n.is_empty())
                .map(str::to_owned);
            if let Some(sp_tree) = tree.find_descendant("spTree") {
                // The part's own colours: the theme with the master's and layout's colour map,
                // never one slide's override (the part is shared by every slide using it).
                let no_slide = XmlNode {
                    name: String::new(),
                    attributes: Vec::new(),
                    text: String::new(),
                    children: Vec::new(),
                };
                let theme = if is_master {
                    resolver.resolve_master_palette(params.entries, path)
                } else {
                    resolver.resolve_palette(params.entries, layout_path, &no_slide)
                };
                let table_styles = parse_table_styles(params.entries, &theme);
                let rels = resolver.rels_of(params.entries, path);
                let mut tracker = SlideTracker::new(params.slide_idx);
                let mut cx = SlideContext {
                    layout: params.layout,
                    slide_rels: &rels,
                    entries: params.entries,
                    objects: &mut objects,
                    slide_title: &mut None,
                    imported_media: media.imported_media,
                    existing_media_names: media.existing_media_names,
                    media_by_archive_path: media.media_by_archive_path,
                    tracker: &mut tracker,
                    limits: params.limits,
                    resolver,
                    layout_path: layout_path.map(str::to_owned),
                    slide_parts: params.slide_parts,
                    theme: &theme,
                    table_styles: &table_styles,
                };
                process_non_placeholder_children(sp_tree, GroupTransform::default(), 0, &mut cx)?;
                crate::shapes::resolve_connector_glues(&mut objects, &mut tracker);
                report.append(&mut tracker.items);
            }
        }
        self.parts
            .insert(path.to_owned(), PartObjects { objects, name });
        Ok(())
    }
}

fn blank_master(id: &str, title: String, parent: Option<String>, objects: Vec<Object>) -> Slide {
    Slide {
        hide_from_menu: false,
        hide_master_graphics: false,
        hidden_placeholders: Vec::new(),
        preserve: false,
        cursor: None,
        title_from_slide: None,
        id: id.to_owned(),
        uid: String::new(),
        title,
        duration_ms: 5000,
        background: None,
        background_fill: None,
        objects,
        layers: Vec::new(),
        groups: Vec::new(),
        triggers: Vec::new(),
        cue_points: Vec::new(),
        transition: None,
        question: None,
        draw: None,
        notes: String::new(),
        master: parent,
        revisit: coursecraft_course::RevisitMode::Auto,
        player: None,
        pack: String::new(),
    }
}

/// Give every object (its group, and the connector ends that name one) a prefixed id, so a master, its
/// layout and the slides never share an object id: a shared id means "this slide object
/// fills or overrides that master object".
fn prefix_ids(objects: &mut [Object], prefix: &str) {
    for object in objects {
        object.id = format!("{prefix}{}", object.id);
        if let Some(group) = &mut object.group {
            *group = format!("{prefix}{group}");
        }
        if let ObjectKind::Path { path } = &mut object.kind {
            for glue in [&mut path.start_glue, &mut path.end_glue]
                .into_iter()
                .flatten()
            {
                glue.object = format!("{prefix}{}", glue.object);
            }
        }
    }
}
