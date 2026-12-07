//! The `imsmanifest.xml` reader: organizations, items, resources and mastery, for SCORM 1.2
//! and 2004. Names are read by local part, so whatever prefixes a producer chose work.

use std::collections::HashMap;

use craft_xml::{El, Error, Local, Names, Options};

use crate::package::{Package, resolve};
use crate::{Limits, ScormImportError, ScormVersion};

/// What the manifest says.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Manifest {
    pub(crate) version: Option<ScormVersion>,
    pub(crate) title: Option<String>,
    /// The title the package's `metadata` gives (plain or LOM), when the organization has none.
    pub(crate) metadata_title: Option<String>,
    pub(crate) language: Option<String>,
    pub(crate) mastery_percent: Option<f64>,
    pub(crate) items: Vec<Item>,
    pub(crate) resources: Vec<Resource>,
    /// Resource identifier to its place in `resources`; the first of a repeated id wins.
    pub(crate) index: HashMap<String, usize>,
    pub(crate) notes: Vec<String>,
}

/// One entry of the course outline.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Item {
    pub(crate) title: String,
    pub(crate) resource: Option<String>,
    pub(crate) mastery_percent: Option<f64>,
    pub(crate) children: Vec<Item>,
}

/// One resource: its launch file and the files it carries, as package paths.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Resource {
    pub(crate) id: String,
    /// The resource `type`, lowercased (`webcontent`, `imsqti_item_xmlv2p1`, ...).
    pub(crate) kind: String,
    /// The ADL `scormType` (`sco` or `asset`), lowercased; the name is matched ignoring case.
    pub(crate) scorm_type: Option<String>,
    pub(crate) href: Option<String>,
    pub(crate) files: Vec<String>,
    pub(crate) dependencies: Vec<String>,
}

impl Manifest {
    pub(crate) fn resource(&self, id: &str) -> Option<&Resource> {
        self.resources.get(*self.index.get(id)?)
    }
}

/// Most manifest notes kept; the rest are counted in one last note. The report caps its notes
/// again, so this only keeps a hostile manifest's notes from growing while it is read.
const MAX_NOTES: usize = crate::report::MAX_NOTES;

/// Longest item or organization title kept, in characters.
pub(crate) const MAX_TITLE_CHARS: usize = 200;

/// Read and understand `imsmanifest.xml`.
pub(crate) fn read(pkg: &Package, limits: &Limits) -> Result<Manifest, ScormImportError> {
    let bytes = pkg
        .get(crate::MANIFEST)
        .ok_or(ScormImportError::NoManifest)?;
    let xml_limits = craft_xml::Limits {
        max_input: limits.max_xml_bytes,
        max_nodes: limits.max_xml_nodes,
        ..craft_xml::Limits::DEFAULT
    };
    let root = Options {
        limits: xml_limits,
        names: Names::Local,
        ns_decls: true,
        ..Options::default()
    }
    .parse(bytes)
    .map_err(|e| match e {
        Error::TooDeep(_) => ScormImportError::Limit("item nesting depth"),
        e if e.is_limit() => ScormImportError::Limit("manifest size"),
        e => ScormImportError::BadManifest(e.to_string()),
    })?;
    if root.local() != "manifest" {
        return Err(ScormImportError::BadManifest(
            "the root element is not <manifest>".into(),
        ));
    }
    let mut manifest = Manifest {
        version: version(&root),
        metadata_title: root.child(Local("metadata")).and_then(metadata_title),
        language: root
            .attr("lang")
            .map(str::to_string)
            .or_else(|| {
                root.find(Local("language"))
                    .map(|e| e.text().trim().to_string())
            })
            .filter(|s| !s.is_empty()),
        ..Manifest::default()
    };
    let base = root.attr("base").unwrap_or("");
    read_resources(&root, base, limits, &mut manifest)?;
    for (i, r) in manifest.resources.iter().enumerate() {
        manifest.index.entry(r.id.clone()).or_insert(i);
    }
    if let Some(orgs) = root.child(Local("organizations")) {
        read_organization(orgs, limits, &mut manifest)?;
    }
    if manifest.notes.len() > MAX_NOTES {
        let more = manifest.notes.len() - MAX_NOTES;
        manifest.notes.truncate(MAX_NOTES);
        manifest.notes.push(format!("…and {more} more."));
    }
    Ok(manifest)
}

/// The title in `<metadata>`: a plain `title`, or LOM `general/title` with a `string` or
/// `langstring` inside. Trimmed, non-empty, at most 200 characters.
fn metadata_title(metadata: &El) -> Option<String> {
    let title = metadata
        .find(Local("general"))
        .and_then(|g| g.child(Local("title")))
        .or_else(|| metadata.child(Local("title")))?;
    let text = title
        .child(Local("string"))
        .or_else(|| title.child(Local("langstring")))
        .map_or_else(|| title.text(), |e| e.text());
    let text: String = text.trim().chars().take(200).collect();
    let text = text.trim().to_owned();
    (!text.is_empty()).then_some(text)
}

/// SCORM edition: `schemaversion`, else the `adlcp` namespace the manifest declares.
fn version(root: &El) -> Option<ScormVersion> {
    if let Some(v) = root.find(Local("schemaversion")) {
        let v = v.text();
        let v = v.trim();
        if v == "1.2" {
            return Some(ScormVersion::V12);
        }
        if v.starts_with("2004") || v.starts_with("CAM") {
            return Some(ScormVersion::V2004);
        }
    }
    root.attrs.iter().find_map(|(_, uri)| {
        if uri.contains("adlcp_rootv1p2") {
            Some(ScormVersion::V12)
        } else if uri.contains("adlcp_v1p3") {
            Some(ScormVersion::V2004)
        } else {
            None
        }
    })
}

/// Join `xml:base` values: each is a folder reference added to the one before.
fn join_base(parts: &[&str], href: &str) -> String {
    let mut out = String::new();
    for p in parts.iter().copied().chain(std::iter::once(href)) {
        if p.is_empty() {
            continue;
        }
        if !out.is_empty() && !out.ends_with('/') {
            out.push('/');
        }
        out.push_str(p);
    }
    out
}

fn read_resources(
    root: &El,
    manifest_base: &str,
    limits: &Limits,
    manifest: &mut Manifest,
) -> Result<(), ScormImportError> {
    for resources in root.children(Local("resources")) {
        let rs_base = resources.attr("base").unwrap_or("");
        for res in resources.children(Local("resource")) {
            if manifest.resources.len() >= limits.max_resources {
                return Err(ScormImportError::Limit("manifest resource count"));
            }
            let res_base = res.attr("base").unwrap_or("");
            let bases = [manifest_base, rs_base, res_base];
            let id = res.attr("identifier").unwrap_or("").to_string();
            let mut resolve_ref = |what: &str, href: &str| -> Option<String> {
                let joined = join_base(&bases, href);
                let path = resolve(crate::MANIFEST, &joined);
                if path.is_none() {
                    manifest.notes.push(crate::report::clamp_detail(format!(
                        "Resource {id}: {what} \"{href}\" is outside the package and was left out."
                    )));
                }
                path
            };
            let href = res.attr("href").filter(|h| !h.is_empty()).and_then(|h| {
                // The query and fragment stay: the page is launched with them.
                let suffix = h.find(['?', '#']).map_or("", |i| h.get(i..).unwrap_or(""));
                resolve_ref("the address", h).map(|p| format!("{p}{suffix}"))
            });
            let mut files = Vec::new();
            let mut file_count = 0usize;
            for f in res.children(Local("file")) {
                file_count += 1;
                if file_count > limits.max_files_per_resource {
                    return Err(ScormImportError::Limit("resource file count"));
                }
                if let Some(h) = f.attr("href").filter(|h| !h.is_empty())
                    && let Some(path) = resolve_ref("the file", h)
                {
                    files.push(path);
                }
            }
            let dependencies = res
                .children(Local("dependency"))
                .filter_map(|d| d.attr("identifierref"))
                .map(str::to_string)
                .collect();
            let kind = res.attr("type").unwrap_or("").to_lowercase();
            let scorm_type = res
                .attrs
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case("scormtype"))
                .map(|(_, v)| v.trim().to_lowercase())
                .filter(|v| !v.is_empty());
            manifest.resources.push(Resource {
                id: id.clone(),
                kind,
                scorm_type,
                href,
                files,
                dependencies,
            });
        }
    }
    Ok(())
}

/// Read the default organization (else the first) into `manifest.items`.
fn read_organization(
    orgs: &El,
    limits: &Limits,
    manifest: &mut Manifest,
) -> Result<(), ScormImportError> {
    let default = orgs.attr("default");
    let org = default
        .and_then(|d| {
            orgs.children(Local("organization"))
                .find(|o| o.attr("identifier") == Some(d))
        })
        .or_else(|| orgs.child(Local("organization")));
    let Some(org) = org else { return Ok(()) };
    manifest.title = title_of(org);
    manifest.mastery_percent = mastery(org, &mut manifest.notes);

    // Explicit stack: the item being built and the child elements it has still to visit.
    struct Frame<'a> {
        item: Item,
        kids: Vec<&'a El>,
        next: usize,
    }
    let mut count = 0usize;
    let mut top: Vec<Item> = Vec::new();
    let mut stack: Vec<Frame<'_>> = Vec::new();
    let roots: Vec<&El> = org.children(Local("item")).collect();
    let mut next_root = 0usize;
    loop {
        // Next element to open: from the innermost frame, else from the organization.
        let next = match stack.last_mut() {
            Some(f) => {
                let el = f.kids.get(f.next).copied();
                f.next += 1;
                el
            }
            None => {
                let el = roots.get(next_root).copied();
                next_root += 1;
                el
            }
        };
        match next {
            Some(el) => {
                count += 1;
                if count > limits.max_items {
                    return Err(ScormImportError::Limit("manifest item count"));
                }
                if stack.len() >= limits.max_item_depth {
                    return Err(ScormImportError::Limit("item nesting depth"));
                }
                let item = Item {
                    title: title_of(el).unwrap_or_default(),
                    resource: el
                        .attr("identifierref")
                        .filter(|s| !s.is_empty())
                        .map(str::to_string),
                    mastery_percent: mastery(el, &mut manifest.notes),
                    children: Vec::new(),
                };
                stack.push(Frame {
                    item,
                    kids: el.children(Local("item")).collect(),
                    next: 0,
                });
            }
            None => {
                // Innermost frame is finished: attach it to its parent.
                let Some(done) = stack.pop() else { break };
                match stack.last_mut() {
                    Some(parent) => parent.item.children.push(done.item),
                    None => top.push(done.item),
                }
            }
        }
    }
    manifest.items = top;
    Ok(())
}

/// The `title` child of an item or organization: trimmed, non-empty, at most
/// [`MAX_TITLE_CHARS`] characters.
fn title_of(el: &El) -> Option<String> {
    el.child(Local("title"))
        .map(|t| {
            let text: String = t.text().trim().chars().take(MAX_TITLE_CHARS).collect();
            text.trim_end().to_owned()
        })
        .filter(|t| !t.is_empty())
}

/// The pass mark of an item or organization, as a percent. 1.2 `masteryscore` (0-100, as an
/// element or an attribute); 2004 `minNormalizedMeasure` (0-1) of a `primaryObjective` that
/// is satisfied by measure.
fn mastery(el: &El, notes: &mut Vec<String>) -> Option<f64> {
    let (raw, scale) = if let Some(v) = el.child(Local("masteryscore")) {
        (v.text().trim().to_string(), 1.0)
    } else if let Some(v) = el.attr("masteryscore") {
        (v.trim().to_string(), 1.0)
    } else {
        let objective = el
            .child(Local("sequencing"))
            .and_then(|s| s.child(Local("objectives")))
            .and_then(|o| o.child(Local("primaryObjective")))?;
        if objective.attr("satisfiedByMeasure").map(str::trim) != Some("true") {
            return None;
        }
        let m = objective.child(Local("minNormalizedMeasure"))?;
        (m.text().trim().to_string(), 100.0)
    };
    let max = if scale == 1.0 { 100.0 } else { 1.0 };
    match raw.parse::<f64>() {
        Ok(v) if v.is_finite() && (0.0..=max).contains(&v) => {
            Some((v * scale * 10_000.0).round() / 10_000.0)
        }
        _ => {
            notes.push(crate::report::clamp_detail(format!(
                "The pass mark \"{raw}\" is out of range and was ignored."
            )));
            None
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::*;
    use craft_zip::{Compression, Writer};

    fn package(manifest: &str) -> Package {
        let mut w = Writer::new();
        w.add("imsmanifest.xml", manifest.as_bytes(), Compression::Stored)
            .unwrap();
        let bytes = w.finish().unwrap();
        Package::open(&bytes, &Limits::default()).unwrap()
    }

    fn read_text(manifest: &str) -> Result<Manifest, ScormImportError> {
        read(&package(manifest), &Limits::default())
    }

    #[test]
    fn resources_are_found_by_an_index() {
        let n = 9_999;
        let mut resources = String::new();
        for i in 0..n {
            resources.push_str(&format!(
                r#"<resource identifier="r{i}" href="p{i}.html"/>"#
            ));
        }
        resources.push_str(r#"<resource identifier="r7" href="second.html"/>"#);
        let m = read_text(&format!(
            "<manifest><resources>{resources}</resources></manifest>"
        ))
        .unwrap();
        assert_eq!(m.index.len(), n);
        let started = std::time::Instant::now();
        for i in (0..n).rev() {
            let r = m.resource(&format!("r{i}")).unwrap();
            assert_eq!(r.href.as_deref(), Some(format!("p{i}.html").as_str()));
        }
        assert!(started.elapsed().as_secs() < 120);
        // The first resource with an identifier wins, as before.
        assert_eq!(m.resource("r7").unwrap().href.as_deref(), Some("p7.html"));
        assert!(m.resource("nope").is_none());
    }

    #[test]
    fn long_titles_and_notes_are_cut() {
        let huge = "t".repeat(100_000);
        let m = read_text(&format!(
            r#"<manifest><organizations><organization><title>{huge}</title><item identifier="i"><title>{huge}</title></item></organization></organizations>
<resources><resource identifier="r" href="/{huge}"/></resources></manifest>"#
        ))
        .unwrap();
        assert_eq!(m.title.unwrap().chars().count(), MAX_TITLE_CHARS);
        assert_eq!(m.items[0].title.chars().count(), MAX_TITLE_CHARS);
        assert_eq!(m.notes.len(), 1);
        assert!(m.notes[0].chars().count() <= crate::report::MAX_NOTE_CHARS + 1);
    }

    const V12: &str = r#"<?xml version="1.0"?>
<manifest identifier="m" xmlns="http://www.imsproject.org/xsd/imscp_rootv1p1p2"
  xmlns:adlcp="http://www.adlnet.org/xsd/adlcp_rootv1p2">
  <metadata><schema>ADL SCORM</schema><schemaversion>1.2</schemaversion></metadata>
  <organizations default="org1">
    <organization identifier="org1">
      <title>Safety</title>
      <item identifier="i1" identifierref="r1"><title>Intro</title></item>
      <item identifier="i2"><title>Module</title>
        <item identifier="i3" identifierref="r2"><title>Quiz</title><adlcp:masteryscore>80</adlcp:masteryscore></item>
        <item identifier="i4" identifierref="r3"><title>Wrap</title></item>
      </item>
    </organization>
  </organizations>
  <resources>
    <resource identifier="r1" type="webcontent" adlcp:scormtype="sco" href="intro.html"><file href="intro.html"/><file href="a.png"/></resource>
    <resource identifier="r2" type="webcontent" href="quiz.html"><dependency identifierref="r3"/></resource>
    <resource identifier="r3" type="webcontent" href="../escape.html"/>
  </resources>
</manifest>"#;

    #[test]
    fn reads_scorm12_organization_and_mastery() {
        let m = read_text(V12).unwrap();
        assert_eq!(m.version, Some(ScormVersion::V12));
        assert_eq!(m.title.as_deref(), Some("Safety"));
        assert_eq!(m.items.len(), 2);
        assert_eq!(m.items[0].title, "Intro");
        assert_eq!(m.items[0].resource.as_deref(), Some("r1"));
        assert_eq!(m.items[1].children.len(), 2);
        assert_eq!(m.items[1].children[0].mastery_percent, Some(80.0));
        let r1 = m.resource("r1").unwrap();
        assert_eq!(r1.href.as_deref(), Some("intro.html"));
        assert_eq!(r1.files, vec!["intro.html", "a.png"]);
        assert_eq!(r1.kind, "webcontent");
        assert_eq!(r1.scorm_type.as_deref(), Some("sco"));
        assert_eq!(m.resource("r2").unwrap().dependencies, vec!["r3"]);
        // A reference that climbs out of the package is dropped, with a note.
        assert_eq!(m.resource("r3").unwrap().href, None);
        assert!(!m.notes.is_empty());
    }

    #[test]
    fn reads_scorm2004_minimum_measure() {
        let m = read_text(
            r#"<manifest xmlns="http://www.imsglobal.org/xsd/imscp_v1p1"
  xmlns:imsss="http://www.imsglobal.org/xsd/imsss">
  <metadata><schemaversion>2004 4th Edition</schemaversion></metadata>
  <organizations default="o"><organization identifier="o"><title>T</title>
    <item identifier="i" identifierref="r"><title>Quiz</title>
      <imsss:sequencing><imsss:objectives>
        <imsss:primaryObjective satisfiedByMeasure="true"><imsss:minNormalizedMeasure>0.75</imsss:minNormalizedMeasure></imsss:primaryObjective>
      </imsss:objectives></imsss:sequencing>
    </item>
  </organization></organizations>
  <resources><resource identifier="r" type="webcontent" href="q.html"/></resources>
</manifest>"#,
        )
        .unwrap();
        assert_eq!(m.version, Some(ScormVersion::V2004));
        assert_eq!(m.items[0].mastery_percent, Some(75.0));
    }

    #[test]
    fn out_of_range_mastery_is_ignored_with_a_note() {
        let m = read_text(
            r#"<manifest xmlns:adlcp="http://www.adlnet.org/xsd/adlcp_rootv1p2">
  <organizations><organization identifier="o">
    <item identifier="i"><title>Q</title><adlcp:masteryscore>180</adlcp:masteryscore></item>
  </organization></organizations><resources/></manifest>"#,
        )
        .unwrap();
        assert_eq!(m.items[0].mastery_percent, None);
        assert_eq!(m.version, Some(ScormVersion::V12));
        assert_eq!(m.notes.len(), 1);
    }

    #[test]
    fn default_organization_wins() {
        let m = read_text(
            r#"<manifest><organizations default="b">
  <organization identifier="a"><title>A</title><item identifier="x"><title>X</title></item></organization>
  <organization identifier="b"><title>B</title><item identifier="y"><title>Y</title></item></organization>
</organizations><resources/></manifest>"#,
        )
        .unwrap();
        assert_eq!(m.title.as_deref(), Some("B"));
        assert_eq!(m.items[0].title, "Y");
    }

    #[test]
    fn resource_type_and_scorm_type_are_both_kept() {
        let m = read_text(
            r#"<manifest xmlns:adlcp="http://www.adlnet.org/xsd/adlcp_v1p3"><organizations/>
  <resources>
    <resource identifier="q" type="IMSQTI_item_xmlv2p1" adlcp:scormtype="asset" href="q.xml"/>
    <resource identifier="s" type="webcontent" adlcp:scormType="sco" href="s.html"/>
  </resources></manifest>"#,
        )
        .unwrap();
        let q = m.resource("q").unwrap();
        assert!(q.kind.contains("qti"));
        assert_eq!(q.scorm_type.as_deref(), Some("asset"));
        assert_eq!(m.resource("s").unwrap().scorm_type.as_deref(), Some("sco"));
    }

    #[test]
    fn unknown_default_organization_falls_back_to_the_first() {
        let m = read_text(
            r#"<manifest><organizations default="nope">
  <organization identifier="a"><title>A</title><item identifier="x"><title>X</title></item></organization>
  <organization identifier="b"><title>B</title></organization>
</organizations><resources/></manifest>"#,
        )
        .unwrap();
        assert_eq!(m.title.as_deref(), Some("A"));
    }

    #[test]
    fn notes_are_capped() {
        let mut s = String::from("<manifest><organizations/><resources>");
        for i in 0..150 {
            s.push_str(&format!("<resource identifier=\"r{i}\" href=\"../x\"/>"));
        }
        s.push_str("</resources></manifest>");
        let m = read_text(&s).unwrap();
        assert_eq!(m.notes.len(), 101);
        assert!(m.notes[100].contains("50 more"));
    }

    #[test]
    fn xml_base_is_applied() {
        let m = read_text(
            r#"<manifest xml:base="pkg/"><organizations/>
  <resources xml:base="content/"><resource identifier="r" href="a.html" xml:base="sub"><file href="b.css"/></resource></resources>
</manifest>"#,
        )
        .unwrap();
        let r = m.resource("r").unwrap();
        assert_eq!(r.href.as_deref(), Some("pkg/content/sub/a.html"));
        assert_eq!(r.files, vec!["pkg/content/sub/b.css"]);
    }

    fn nested(levels: usize) -> String {
        let mut s = String::from("<manifest><organizations><organization identifier=\"o\">");
        for _ in 0..levels {
            s.push_str("<item identifier=\"i\"><title>t</title>");
        }
        for _ in 0..levels {
            s.push_str("</item>");
        }
        s.push_str("</organization></organizations><resources/></manifest>");
        s
    }

    #[test]
    fn deep_nesting_is_refused_without_recursion() {
        let text = nested(40_000);
        let handle = std::thread::Builder::new()
            .stack_size(2 * 1024 * 1024)
            .spawn(move || read_text(&text).map(|_| ()))
            .unwrap();
        assert_eq!(
            handle.join().unwrap(),
            Err(ScormImportError::Limit("item nesting depth"))
        );
    }

    #[test]
    fn items_at_the_depth_limit_read() {
        let m = read_text(&nested(32)).unwrap();
        let mut depth = 0;
        let mut item = &m.items[0];
        loop {
            depth += 1;
            match item.children.first() {
                Some(c) => item = c,
                None => break,
            }
        }
        assert_eq!(depth, 32);
        assert_eq!(
            read_text(&nested(33)).map(|_| ()),
            Err(ScormImportError::Limit("item nesting depth"))
        );
    }

    #[test]
    fn too_many_items_are_refused() {
        let mut s = String::from("<manifest><organizations><organization identifier=\"o\">");
        for _ in 0..5_001 {
            s.push_str("<item identifier=\"i\"><title>t</title></item>");
        }
        s.push_str("</organization></organizations><resources/></manifest>");
        assert_eq!(
            read_text(&s).map(|_| ()),
            Err(ScormImportError::Limit("manifest item count"))
        );
        let ok = s.replacen("<item identifier=\"i\"><title>t</title></item>", "", 1);
        assert_eq!(read_text(&ok).unwrap().items.len(), 5_000);
    }

    /// M79-4: an oversized manifest or one exceeding the XML node limit is refused cleanly.
    #[test]
    fn m79_oversized_manifest_is_refused_cleanly() {
        let small = "<manifest><resources/></manifest>";
        let pkg = package(small);
        let tight_bytes = Limits {
            max_xml_bytes: 10,
            ..Limits::default()
        };
        assert_eq!(
            read(&pkg, &tight_bytes).map(|_| ()),
            Err(ScormImportError::Limit("manifest size"))
        );

        let tight_nodes = Limits {
            max_xml_nodes: 3,
            ..Limits::default()
        };
        let nodes = "<manifest><resources><resource identifier=\"r\" href=\"a.html\"><file href=\"a.html\"/></resource></resources></manifest>";
        assert_eq!(
            read(&package(nodes), &tight_nodes).map(|_| ()),
            Err(ScormImportError::Limit("manifest size"))
        );

        let pad = " ".repeat(16 * 1024 * 1024);
        let huge = format!("<manifest>{pad}<resources/></manifest>");
        assert_eq!(
            read_text(&huge).map(|_| ()),
            Err(ScormImportError::Limit("manifest size"))
        );
    }

    /// M79-4: manifests with more than 10,000 resources or 10,000 files in one resource are refused.
    #[test]
    fn m79_too_many_resources_and_files_are_refused() {
        let mut resources = String::new();
        for i in 0..10_001 {
            resources.push_str(&format!(r#"<resource identifier="r{i}" href="p.html"/>"#));
        }
        assert_eq!(
            read_text(&format!(
                "<manifest><resources>{resources}</resources></manifest>"
            ))
            .map(|_| ()),
            Err(ScormImportError::Limit("manifest resource count"))
        );

        let files = r#"<file href="a.html"/>"#.repeat(10_001);
        let one_res = format!(
            r#"<manifest><resources><resource identifier="r1" href="a.html">{files}</resource></resources></manifest>"#
        );
        assert_eq!(
            read_text(&one_res).map(|_| ()),
            Err(ScormImportError::Limit("resource file count"))
        );
    }
}
