//! Command Search (`Ctrl+K` / `Cmd+K`): quick-open palette for actions, slides, objects,
//! panels, and view toggles.

use std::collections::HashSet;

use coursecraft_course::ObjectKind;
use coursecraft_render::{ThemePref, dialog_shadow, palette, theme_mode};
use egui::{
    Area, CornerRadius, FontId, Id, Key, Modifiers, Order, Rect, RichText, ScrollArea, Sense,
    Stroke, TextEdit, pos2, vec2,
};
use serde_json::json;

use crate::dock::Panel;
use crate::ribbon::spec::{
    Action, CONTEXT_TABS, ContextOp, EffectOp, FEEDBACK_TAB, Item, MASTER_TAB, Menu, TABS, TabWhen,
    TextOp, UiAction,
};
use crate::{Editor, EditorRequest, tl};

const DIALOG_WIDTH: f32 = 560.0;
const DIALOG_MAX_HEIGHT: f32 = 460.0;
const MAX_RESULTS: usize = 60;
const MAX_RECENT_EMPTY: usize = 8;
pub(crate) const MAX_RECENT_STORED: usize = 12;

/// Persistent UI state for the Command Search overlay.
#[derive(Debug, Clone, Default)]
pub struct CommandSearchState {
    pub open: bool,
    pub query: String,
    pub selected_index: usize,
    pub focus_input: bool,
    pub scroll_to_selected: bool,
}

impl CommandSearchState {
    pub fn open_fresh(&mut self) {
        self.open = true;
        self.query.clear();
        self.selected_index = 0;
        self.focus_input = true;
        self.scroll_to_selected = false;
    }

    pub fn close(&mut self) {
        self.open = false;
        self.query.clear();
        self.selected_index = 0;
        self.focus_input = false;
        self.scroll_to_selected = false;
    }
}

#[derive(Clone)]
enum EntryTarget {
    Ribbon {
        action: Action,
    },
    Align {
        edge: &'static str,
    },
    Distribute {
        axis: &'static str,
    },
    MatchSize {
        dimension: &'static str,
    },
    Slide {
        slide_id: String,
    },
    Object {
        layer_id: Option<String>,
        object_id: String,
    },
    Panel(Panel),
    ViewToggle(ViewToggleKind),
    /// A slide design, given to the selected slides.
    Design {
        design: String,
    },
    ThemePack(crate::theme_packs::Action),
    /// The texts of the Translations window, where AI translation is.
    TranslateWithAi,
    /// File › Course Info.
    CourseInfo,
    /// A new question of this kind.
    Question(coursecraft_course::QuestionKind),
}

#[derive(Clone, Copy)]
enum ViewToggleKind {
    ThemeLight,
    ThemeDark,
    ThemeSystem,
    Rulers,
    Grid,
    ShowOffSlideObjects,
    Guides,
    SnapToGrid,
    SnapToGuides,
}

pub(crate) struct SearchEntry {
    pub(crate) id: String,
    label: String,
    english_label: String,
    category: String,
    english_category: String,
    help: String,
    english_help: &'static str,
    shortcut: Option<&'static str>,
    synonyms: String,
    target: EntryTarget,
    disabled_reason: Option<String>,
    recent_rank: Option<usize>,
    is_common: bool,
}

struct ScoredEntry {
    entry: SearchEntry,
    score: i32,
}

struct SynonymRule {
    triggers: &'static [&'static str],
    targets: &'static [&'static str],
}

const SYNONYM_RULES: &[SynonymRule] = &[
    SynonymRule {
        triggers: &["delete", "remove", "erase", "trash"],
        targets: &["remove", "delete", "cut"],
    },
    SynonymRule {
        triggers: &["picture", "photo", "img", "image"],
        targets: &["image", "picture"],
    },
    SynonymRule {
        triggers: &["sound", "voice", "mic", "audio"],
        targets: &["audio", "sound", "narration", "record"],
    },
    SynonymRule {
        triggers: &["movie", "clip", "film"],
        targets: &["video", "movie"],
    },
    SynonymRule {
        triggers: &["theme", "appearance", "color"],
        targets: &["dark", "light", "system", "themes"],
    },
    SynonymRule {
        triggers: &["box", "rect", "rectangle"],
        targets: &["shape", "text box"],
    },
    SynonymRule {
        triggers: &["quiz", "test", "exam"],
        targets: &["question", "results"],
    },
    SynonymRule {
        triggers: &[
            "languages",
            "export translation",
            "import translation",
            "translate",
            "xliff",
        ],
        targets: &["translations"],
    },
    SynonymRule {
        triggers: &["export", "scorm", "xapi"],
        targets: &["publish", "export"],
    },
];

fn object_kind_label(kind: &ObjectKind) -> &'static str {
    match kind {
        ObjectKind::Text { .. } => "Text Box",
        ObjectKind::Shape { .. } => "Shape",
        ObjectKind::Image { .. } => "Image",
        ObjectKind::Video { .. } => "Video",
        ObjectKind::Audio { .. } => "Audio",
        ObjectKind::Button { .. } => "Button",
        ObjectKind::Web { .. } => "Web Object",
        ObjectKind::Slider { .. } => "Slider",
        ObjectKind::Dial { .. } => "Dial",
        ObjectKind::TextEntry { .. } => "Text Entry",
        ObjectKind::Checkbox { .. } => "Checkbox",
        ObjectKind::RadioGroup { .. } => "Radio Group",
        ObjectKind::Marker { .. } => "Marker",
        ObjectKind::ScrollPanel { .. } => "Scroll Panel",
        ObjectKind::Timer { .. } => "Timer",
        ObjectKind::ProgressMeter { .. } => "Progress Meter",
        ObjectKind::Lottie { .. } => "Lottie",
        ObjectKind::Table { .. } => "Table",
        ObjectKind::Chart { .. } => "Chart",
        ObjectKind::Path { .. } => "Path",
        ObjectKind::Icon { .. } => "Icon",
        ObjectKind::Spotlight { .. } => "Spotlight",
        ObjectKind::Hotspot { .. } => "Hotspot",
    }
}

fn localized_synonyms_for(english_label: &str, id: &str) -> String {
    let label_lc = english_label.to_ascii_lowercase();
    let id_lc = id.to_ascii_lowercase();
    let mut terms = Vec::new();
    for rule in SYNONYM_RULES {
        let matches_target = rule
            .targets
            .iter()
            .any(|t| label_lc.contains(t) || id_lc.contains(t));
        if matches_target {
            for &trig in rule.triggers {
                terms.push(tl!(trig).to_owned());
                terms.push(trig.to_owned());
            }
        }
    }
    terms.join(" ")
}

fn is_common_action(id: &str) -> bool {
    matches!(
        id,
        "ribbon.slide.new"
            | "ribbon.slide.duplicate"
            | "ribbon.insert.text_box"
            | "ribbon.insert.shape"
            | "ribbon.insert.picture"
            | "ribbon.insert.button"
            | "ribbon.publish.preview"
            | "ribbon.publish.publish"
            | "edit.undo"
            | "edit.redo"
    )
}

fn should_skip_ribbon_action(action: Action) -> bool {
    match action {
        Action::Ui(
            UiAction::Arrange
            | UiAction::ApplyLayout
            | UiAction::MorePanels
            | UiAction::Open(crate::ribbon::spec::RibbonMenu::More)
            | UiAction::Gallery(_)
            | UiAction::Context(
                ContextOp::Frame(_)
                | ContextOp::ChartTypeMenu
                | ContextOp::ChartLegendMenu
                | ContextOp::ChartNumberFormatMenu
                | ContextOp::SpotlightTargets
                | ContextOp::SpotlightVeil
                | ContextOp::SpotlightOpacity
                | ContextOp::SpotlightPadding
                | ContextOp::SpotlightShape
                | ContextOp::SpotlightDuration(_)
                | ContextOp::SpotlightEasing(_),
            )
            | UiAction::Effect(EffectOp::Options(_) | EffectOp::Duration(_) | EffectOp::PathOptions),
        ) => true,
        Action::Text(op) if op.main_opens() => true,
        _ => false,
    }
}

/// Engine command ids already represented by a ribbon `UiAction`, so the registry
/// fallback does not emit duplicates.
fn ribbon_covered_command_id(action: UiAction) -> Option<&'static str> {
    match action {
        UiAction::NewSlide => Some("slide.add"),
        UiAction::NewScene => Some("scene.add"),
        UiAction::StartSection => Some("scene.update"),
        UiAction::HideMasterGraphics => Some("slide.update"),
        UiAction::FeedbackLayouts => Some("feedback_layouts.init"),
        UiAction::ResetFeedbackLayout => Some("feedback_layouts.reset"),
        UiAction::ApplyFeedbackLayout => Some("feedback_layouts.apply"),
        UiAction::MouseCursor => Some("slide.update"),
        UiAction::Components => Some("component.create"),
        UiAction::ConvertToQuestion => Some("question.convert_slide"),
        UiAction::SlideLayer => Some("layer.add"),
        UiAction::Question => Some("question.insert"),
        UiAction::ResultsSlide => Some("results.insert"),
        UiAction::Certificate => Some("certificate.insert"),
        UiAction::Trigger => Some("trigger.add"),
        UiAction::FindReplace => Some("course.find"),
        UiAction::ImportOutline => Some("course.import_outline"),
        UiAction::Player => Some("course.set_player"),
        UiAction::Themes => Some("theme.apply"),
        _ => None,
    }
}

struct CollectCtx {
    seen_commands: HashSet<&'static str>,
    seen_panels: HashSet<Panel>,
    seen_ui: Vec<UiAction>,
    seen_text: Vec<TextOp>,
    entries: Vec<SearchEntry>,
}

fn collect_ribbon_item(
    editor: &Editor,
    item: &'static Item,
    path_en: &str,
    path_loc: &str,
    slide_open_only: bool,
    ctx: &mut CollectCtx,
) {
    if item.is_hidden() {
        return;
    }

    if !should_skip_ribbon_action(item.action) {
        let mut already_seen = false;
        match item.action {
            Action::Command(cmd_id) => {
                if !ctx.seen_commands.insert(cmd_id) {
                    already_seen = true;
                }
            }
            Action::Ui(UiAction::Panel(panel)) => {
                if !ctx.seen_panels.insert(panel) {
                    already_seen = true;
                }
            }
            Action::Ui(ui_action) => {
                if let Some(cmd_id) = ribbon_covered_command_id(ui_action) {
                    ctx.seen_commands.insert(cmd_id);
                }
                if ctx.seen_ui.contains(&ui_action) {
                    already_seen = true;
                } else {
                    ctx.seen_ui.push(ui_action);
                }
            }
            Action::Text(op) => {
                if ctx.seen_text.contains(&op) {
                    already_seen = true;
                } else {
                    ctx.seen_text.push(op);
                }
            }
            Action::NotYet(_) | Action::NotPlanned(_) => {}
        }

        if !already_seen {
            let blocked = (slide_open_only && editor.ui.story_view).then_some("Open a slide first");
            let avail = crate::ribbon::action_availability(editor, item.action, blocked);
            let id = match item.action {
                Action::Command(cmd_id) => cmd_id.to_owned(),
                _ => format!("ribbon.{}", item.id),
            };
            let recent_rank = editor.recent_commands().iter().position(|r| r == &id);
            let is_common = is_common_action(&id);
            let help_loc = if item.help.is_empty() {
                String::new()
            } else {
                tl!(item.help).to_owned()
            };
            ctx.entries.push(SearchEntry {
                synonyms: localized_synonyms_for(item.label, &id),
                id,
                label: crate::ribbon::item_label(item).to_owned(),
                english_label: item.label.to_owned(),
                category: path_loc.to_owned(),
                english_category: path_en.to_owned(),
                help: help_loc,
                english_help: item.help,
                shortcut: crate::ribbon::shortcut_of(item.action),
                target: EntryTarget::Ribbon {
                    action: item.action,
                },
                disabled_reason: avail.err(),
                recent_rank,
                is_common,
            });
        }
    }

    if let Menu::Items(sub_items) = item.menu {
        let sub_en = format!("{path_en} › {}", item.label);
        let sub_loc = format!("{path_loc} › {}", tl!(item.label));
        for sub in sub_items {
            collect_ribbon_item(editor, sub, &sub_en, &sub_loc, slide_open_only, ctx);
        }
    }
}

fn collect_registry_entries(
    editor: &Editor,
    seen_commands: &mut HashSet<&'static str>,
    entries: &mut Vec<SearchEntry>,
) {
    for cmd in coursecraft_engine::registry() {
        if cmd.menu.is_empty() || !seen_commands.insert(cmd.id) {
            continue;
        }
        if crate::menu::adapter(editor, cmd.id).is_none()
            && crate::menu::adapter_reason(editor, cmd.id) == "Command not yet implemented"
        {
            continue;
        }
        let action = Action::Command(cmd.id);
        let disabled_reason =
            if cmd.id == "slide.delete" && editor.session.course.slides().count() <= 1 {
                Some(tl!("A course needs at least one slide").to_owned())
            } else {
                crate::ribbon::action_availability(editor, action, None).err()
            };
        let eng_label = if cmd.id == "object.reorder" {
            "Bring forward"
        } else {
            cmd.label
        };
        let id = cmd.id.to_owned();
        let recent_rank = editor.recent_commands().iter().position(|r| r == &id);
        let menu_loc = cmd
            .menu
            .split('/')
            .map(|part| tl!(part))
            .collect::<Vec<_>>()
            .join(" › ");
        entries.push(SearchEntry {
            synonyms: localized_synonyms_for(eng_label, &id),
            label: crate::i18n::tid(&id, eng_label).to_owned(),
            id,
            english_label: eng_label.to_owned(),
            category: menu_loc,
            english_category: cmd.menu.replace('/', " › "),
            help: String::new(),
            english_help: "",
            shortcut: crate::shortcuts::shortcut_for_command(cmd.id),
            target: EntryTarget::Ribbon { action },
            disabled_reason,
            recent_rank,
            is_common: is_common_action(cmd.id),
        });
    }

    // Send backward (paired with Bring forward in menu::adapter)
    let action = Action::Command("object.send_backward");
    let disabled_reason = crate::ribbon::action_availability(editor, action, None).err();
    let id = "object.send_backward";
    let eng_label = "Send backward";
    entries.push(SearchEntry {
        synonyms: localized_synonyms_for(eng_label, id),
        id: id.to_owned(),
        label: tl!(eng_label).to_owned(),
        english_label: eng_label.to_owned(),
        category: format!("{} › {}", tl!("Arrange"), tl!("Order")),
        english_category: "Arrange › Order".to_owned(),
        help: String::new(),
        english_help: "",
        shortcut: None,
        target: EntryTarget::Ribbon { action },
        disabled_reason,
        recent_rank: editor.recent_commands().iter().position(|r| r == id),
        is_common: false,
    });
}

fn collect_arrange_entries(editor: &Editor, entries: &mut Vec<SearchEntry>) {
    let align_cat = format!("{} › {}", tl!("Arrange"), tl!("Align"));
    for (eng_label, edge, id_str) in [
        ("Align left", "left", "arrange.align_left"),
        ("Align centre", "center", "arrange.align_center"),
        ("Align right", "right", "arrange.align_right"),
        ("Align top", "top", "arrange.align_top"),
        ("Align middle", "middle", "arrange.align_middle"),
        ("Align bottom", "bottom", "arrange.align_bottom"),
    ] {
        let disabled_reason = if editor.ui.story_view {
            Some(tl!("Open a slide first").to_owned())
        } else if crate::menu::align_params(editor, edge).is_some() {
            None
        } else {
            Some(tl!("Select an object first").to_owned())
        };
        let recent_rank = editor.recent_commands().iter().position(|r| r == id_str);
        entries.push(SearchEntry {
            synonyms: localized_synonyms_for(eng_label, id_str),
            id: id_str.to_owned(),
            label: tl!(eng_label).to_owned(),
            english_label: eng_label.to_owned(),
            category: align_cat.clone(),
            english_category: "Arrange › Align".to_owned(),
            help: String::new(),
            english_help: "",
            shortcut: None,
            target: EntryTarget::Align { edge },
            disabled_reason,
            recent_rank,
            is_common: false,
        });
    }

    let arrange_cat = format!("{} › {}", tl!("Home"), tl!("Arrange"));
    for (eng_label, axis, id_str) in [
        (
            "Distribute horizontally",
            "horizontal",
            "arrange.distribute_horizontal",
        ),
        (
            "Distribute vertically",
            "vertical",
            "arrange.distribute_vertical",
        ),
    ] {
        let disabled_reason = if editor.ui.story_view {
            Some(tl!("Open a slide first").to_owned())
        } else if crate::menu::distribute_params(editor, axis).is_some() {
            None
        } else {
            Some(tl!("Select at least three objects").to_owned())
        };
        let recent_rank = editor.recent_commands().iter().position(|r| r == id_str);
        entries.push(SearchEntry {
            synonyms: localized_synonyms_for(eng_label, id_str),
            id: id_str.to_owned(),
            label: tl!(eng_label).to_owned(),
            english_label: eng_label.to_owned(),
            category: arrange_cat.clone(),
            english_category: "Home › Arrange".to_owned(),
            help: String::new(),
            english_help: "",
            shortcut: None,
            target: EntryTarget::Distribute { axis },
            disabled_reason,
            recent_rank,
            is_common: false,
        });
    }

    for (eng_label, dimension, id_str) in [
        ("Match width", "width", "arrange.match_width"),
        ("Match height", "height", "arrange.match_height"),
    ] {
        let disabled_reason = if editor.ui.story_view {
            Some(tl!("Open a slide first").to_owned())
        } else if crate::menu::match_size_params(editor, dimension).is_some() {
            None
        } else {
            Some(tl!("Select at least two objects").to_owned())
        };
        let recent_rank = editor.recent_commands().iter().position(|r| r == id_str);
        entries.push(SearchEntry {
            synonyms: localized_synonyms_for(eng_label, id_str),
            id: id_str.to_owned(),
            label: tl!(eng_label).to_owned(),
            english_label: eng_label.to_owned(),
            category: arrange_cat.clone(),
            english_category: "Home › Arrange".to_owned(),
            help: String::new(),
            english_help: "",
            shortcut: None,
            target: EntryTarget::MatchSize { dimension },
            disabled_reason,
            recent_rank,
            is_common: false,
        });
    }
}

fn collect_entries(editor: &Editor) -> Vec<SearchEntry> {
    let mut ctx = CollectCtx {
        seen_commands: HashSet::new(),
        seen_panels: HashSet::new(),
        seen_ui: Vec::new(),
        seen_text: Vec::new(),
        entries: Vec::new(),
    };

    // 1. Ribbon tabs (main + master + contextual)
    let all_tabs = TABS
        .iter()
        .chain(std::iter::once(&MASTER_TAB))
        .chain(std::iter::once(&FEEDBACK_TAB))
        .chain(CONTEXT_TABS.iter().map(|ct| &ct.tab));

    for tab in all_tabs {
        let slide_open_only = tab.when == TabWhen::SlideOpen;
        let tab_loc = crate::ribbon::tab_label(tab);
        for group in tab.groups {
            if !group.has_visible_items() {
                continue;
            }
            let path_en = format!("{} › {}", tab.label, group.label);
            let path_loc = format!("{tab_loc} › {}", tl!(group.label));
            for item in group.items {
                collect_ribbon_item(editor, item, &path_en, &path_loc, slide_open_only, &mut ctx);
            }
        }
    }

    // Preview and Publish, fixed on the tab strip.
    for item in crate::ribbon::spec::STRIP.items {
        let label = crate::ribbon::spec::STRIP.label;
        collect_ribbon_item(editor, item, label, tl!(label), false, &mut ctx);
    }

    let CollectCtx {
        mut seen_commands,
        mut seen_panels,
        mut seen_ui,
        seen_text: _,
        mut entries,
    } = ctx;

    // 2. Remaining user-callable commands from the engine registry and Arrange menu
    collect_registry_entries(editor, &mut seen_commands, &mut entries);
    collect_arrange_entries(editor, &mut entries);

    // 3. Panels (any not already added via ribbon)
    for &panel in &Panel::ALL {
        if panel == Panel::Canvas || !seen_panels.insert(panel) {
            continue;
        }
        let id = format!("panel.{panel:?}");
        let recent_rank = editor.recent_commands().iter().position(|r| r == &id);
        let eng_label = panel.label();
        entries.push(SearchEntry {
            synonyms: localized_synonyms_for(eng_label, &id),
            label: crate::i18n::tid(&id, eng_label).to_owned(),
            id,
            english_label: eng_label.to_owned(),
            category: tl!("Panel").to_owned(),
            english_category: "Panel".to_owned(),
            help: String::new(),
            english_help: "",
            shortcut: None,
            target: EntryTarget::Panel(panel),
            disabled_reason: None,
            recent_rank,
            is_common: false,
        });
    }

    // 4. View toggles (deduped against ribbon UiActions)
    let view_toggles: &[(UiAction, ViewToggleKind, &str, &str)] = &[
        (
            UiAction::ThemeDark,
            ViewToggleKind::ThemeDark,
            "toggle.theme_dark",
            "Dark theme",
        ),
        (
            UiAction::ThemeLight,
            ViewToggleKind::ThemeLight,
            "toggle.theme_light",
            "Light theme",
        ),
        (
            UiAction::ThemeSystem,
            ViewToggleKind::ThemeSystem,
            "toggle.theme_system",
            "System theme",
        ),
        (
            UiAction::Rulers,
            ViewToggleKind::Rulers,
            "toggle.rulers",
            "Rulers",
        ),
        (UiAction::Grid, ViewToggleKind::Grid, "toggle.grid", "Grid"),
        (
            UiAction::ShowOffSlideObjects,
            ViewToggleKind::ShowOffSlideObjects,
            "toggle.show_off_slide_objects",
            "Show objects off the slide",
        ),
        (
            UiAction::Guides,
            ViewToggleKind::Guides,
            "toggle.guides",
            "Guides",
        ),
        (
            UiAction::SnapToGrid,
            ViewToggleKind::SnapToGrid,
            "toggle.snap_to_grid",
            "Snap to Grid",
        ),
        (
            UiAction::SnapToGuides,
            ViewToggleKind::SnapToGuides,
            "toggle.snap_to_guides",
            "Snap to Guides",
        ),
    ];
    for &(ui_act, kind, id_str, eng_label) in view_toggles {
        if seen_ui.contains(&ui_act) {
            continue;
        }
        seen_ui.push(ui_act);
        let recent_rank = editor.recent_commands().iter().position(|r| r == id_str);
        entries.push(SearchEntry {
            synonyms: localized_synonyms_for(eng_label, id_str),
            id: id_str.to_owned(),
            label: tl!(eng_label).to_owned(),
            english_label: eng_label.to_owned(),
            category: tl!("View").to_owned(),
            english_category: "View".to_owned(),
            help: String::new(),
            english_help: "",
            shortcut: None,
            target: EntryTarget::ViewToggle(kind),
            disabled_reason: None,
            recent_rank,
            is_common: false,
        });
    }

    // 5. Slides
    let slide_word = tl!("Slide");
    for (idx, slide) in editor.session.course.slides().enumerate() {
        let num = idx.saturating_add(1);
        let eng_label = if slide.title.trim().is_empty() {
            format!("Slide {num}")
        } else {
            format!("Slide {num} — {}", slide.title.trim())
        };
        let loc_label = if slide.title.trim().is_empty() {
            format!("{slide_word} {num}")
        } else {
            format!("{slide_word} {num} — {}", slide.title.trim())
        };
        let id = format!("slide:{}", slide.id);
        entries.push(SearchEntry {
            synonyms: format!("s{num}"),
            id,
            label: loc_label,
            english_label: eng_label,
            category: slide_word.to_owned(),
            english_category: "Slide".to_owned(),
            help: String::new(),
            english_help: "",
            shortcut: None,
            target: EntryTarget::Slide {
                slide_id: slide.id.clone(),
            },
            disabled_reason: None,
            recent_rank: None,
            is_common: false,
        });
    }

    // 6. Objects on the current slide (base + layers)
    if let Some(slide) = editor.session.course.slide(&editor.selection.slide) {
        let obj_word = tl!("Object");
        for obj in &slide.objects {
            let kind_en = object_kind_label(&obj.kind);
            let (loc_label, eng_label) = if obj.name.trim().is_empty() {
                (
                    format!("{} ({})", tl!(kind_en), obj.id),
                    format!("{kind_en} ({})", obj.id),
                )
            } else {
                (obj.name.clone(), obj.name.clone())
            };
            let id = format!("object:base:{}", obj.id);
            entries.push(SearchEntry {
                synonyms: format!("{kind_en} {} {}", tl!(kind_en), obj.id),
                id,
                label: loc_label,
                english_label: eng_label,
                category: obj_word.to_owned(),
                english_category: "Object".to_owned(),
                help: String::new(),
                english_help: "",
                shortcut: None,
                target: EntryTarget::Object {
                    layer_id: None,
                    object_id: obj.id.clone(),
                },
                disabled_reason: None,
                recent_rank: None,
                is_common: false,
            });
        }
        for layer in &slide.layers {
            for obj in &layer.objects {
                let kind_en = object_kind_label(&obj.kind);
                let (loc_label, eng_label) = if obj.name.trim().is_empty() {
                    (
                        format!("{} ({})", tl!(kind_en), obj.id),
                        format!("{kind_en} ({})", obj.id),
                    )
                } else {
                    (obj.name.clone(), obj.name.clone())
                };
                let cat = if layer.name.trim().is_empty() {
                    obj_word.to_owned()
                } else {
                    format!("{obj_word} › {}", layer.name)
                };
                let id = format!("object:{}:{}", layer.id, obj.id);
                entries.push(SearchEntry {
                    synonyms: format!("{kind_en} {} {}", tl!(kind_en), obj.id),
                    id,
                    label: loc_label,
                    english_label: eng_label,
                    category: cat,
                    english_category: "Object".to_owned(),
                    help: String::new(),
                    english_help: "",
                    shortcut: None,
                    target: EntryTarget::Object {
                        layer_id: Some(layer.id.clone()),
                        object_id: obj.id.clone(),
                    },
                    disabled_reason: None,
                    recent_rank: None,
                    is_common: false,
                });
            }
        }
    }

    entries
}

/// Forgiving case- and accent-insensitive matcher returning a score (higher is better).
fn match_text_score(haystack: &str, query_key: &str, folder: craft_i18n::Folder) -> Option<i32> {
    if query_key.is_empty() {
        return Some(0);
    }
    if haystack.is_empty() {
        return None;
    }
    let hay_key = folder.key(&crate::i18n::strip_rlm(haystack));
    if hay_key == query_key {
        return Some(1000);
    }
    if hay_key.starts_with(query_key) {
        return Some(850);
    }
    // Word-boundary prefix
    if hay_key
        .split(|c: char| !c.is_alphanumeric())
        .any(|word| word.starts_with(query_key))
    {
        return Some(750);
    }
    // Substring match
    if let Some(pos) = hay_key.find(query_key) {
        return Some(650 - pos.min(100) as i32);
    }
    // Ordered subsequence match (e.g. "algn" -> "Align", "s2" -> "Slide 2")
    let mut q_chars = query_key.chars();
    let mut current = q_chars.next()?;
    let mut gaps = 0i32;
    let mut started = false;
    for hc in hay_key.chars() {
        if hc == current {
            started = true;
            if let Some(next_q) = q_chars.next() {
                current = next_q;
            } else {
                return Some(400 - gaps.min(150));
            }
        } else if started {
            gaps = gaps.saturating_add(1);
        }
    }
    None
}

/// Non-fuzzy substring / word-boundary matcher for longer prose such as help text.
fn match_help_score(haystack: &str, query_key: &str, folder: craft_i18n::Folder) -> Option<i32> {
    if query_key.is_empty() || haystack.is_empty() {
        return None;
    }
    let hay_key = folder.key(&crate::i18n::strip_rlm(haystack));
    if hay_key
        .split(|c: char| !c.is_alphanumeric())
        .any(|word| word.starts_with(query_key))
    {
        return Some(620);
    }
    hay_key.find(query_key).map(|pos| 520 - pos.min(100) as i32)
}

fn score_entry(
    entry: &SearchEntry,
    query_ui: &str,
    query_en: &str,
    ui_folder: craft_i18n::Folder,
    en_folder: craft_i18n::Folder,
) -> Option<i32> {
    if query_ui.is_empty() && query_en.is_empty() {
        if let Some(rank) = entry.recent_rank {
            return Some(1000 - rank.min(1000) as i32);
        }
        if entry.is_common {
            return Some(500);
        }
        return None;
    }

    let mut best: Option<i32> = None;
    let mut consider = |candidate: Option<i32>, penalty: i32| {
        if let Some(s) = candidate {
            let adjusted = s - penalty;
            best = Some(best.map_or(adjusted, |b| b.max(adjusted)));
        }
    };

    consider(match_text_score(&entry.label, query_ui, ui_folder), 0);
    consider(
        match_text_score(&entry.english_label, query_en, en_folder),
        20,
    );
    consider(match_text_score(&entry.synonyms, query_ui, ui_folder), 60);
    consider(match_text_score(&entry.category, query_ui, ui_folder), 120);
    consider(
        match_text_score(&entry.english_category, query_en, en_folder),
        140,
    );
    consider(match_text_score(&entry.id, query_en, en_folder), 160);
    consider(match_help_score(&entry.help, query_ui, ui_folder), 180);
    consider(
        match_help_score(entry.english_help, query_en, en_folder),
        200,
    );

    // Multi-word query fallback: all whitespace-separated tokens must match somewhere
    if best.is_none() && query_ui.contains(' ') {
        let combined_ui = format!(
            "{} {} {} {} {} {}",
            entry.label, entry.english_label, entry.category, entry.synonyms, entry.help, entry.id
        );
        let all_match = query_ui
            .split_whitespace()
            .all(|tok| match_text_score(&combined_ui, tok, ui_folder).is_some());
        if all_match {
            best = Some(300);
        }
    }

    best.map(|s| {
        let recent_bonus = entry
            .recent_rank
            .map_or(0, |r| 40_i32.saturating_sub(r.min(20) as i32 * 3));
        let avail_penalty = if entry.disabled_reason.is_some() {
            -50
        } else {
            0
        };
        s + recent_bonus + avail_penalty
    })
}

/// Each question kind by name (New Slide › Question).
fn push_question_entries(editor: &Editor, entries: &mut Vec<SearchEntry>) {
    let unavailable = crate::ribbon::ui_available(editor, crate::ribbon::spec::UiAction::Question)
        .err()
        .map(|reason| tl!(reason).to_owned());
    for kind in crate::question::ALL_QUESTION_KINDS {
        let name = crate::question::question_kind_name(kind);
        let id = format!("question:{name}");
        let recent_rank = editor.recent_commands().iter().position(|r| r == &id);
        entries.push(SearchEntry {
            synonyms: localized_synonyms_for("question", &id),
            id,
            label: tl!(name).to_owned(),
            english_label: name.to_owned(),
            category: format!("{} › {}", tl!("New Slide"), tl!("Question")),
            english_category: "New Slide › Question".to_owned(),
            help: tl!("Add a question slide.").to_owned(),
            english_help: "Add a question slide.",
            shortcut: None,
            target: EntryTarget::Question(kind),
            disabled_reason: unavailable.clone(),
            recent_rank,
            is_common: false,
        });
    }
}

/// Course Info, which is in the File page and behind the corner button of Design › Setup.
fn push_course_info_entry(editor: &Editor, entries: &mut Vec<SearchEntry>) {
    let id = "file:course_info".to_owned();
    let recent_rank = editor.recent_commands().iter().position(|r| r == &id);
    entries.push(SearchEntry {
        synonyms: String::new(),
        id,
        label: tl!("Course Info…").to_owned(),
        english_label: "Course Info…".to_owned(),
        category: tl!("File").to_owned(),
        english_category: "File".to_owned(),
        help: String::new(),
        english_help: "",
        shortcut: None,
        target: EntryTarget::CourseInfo,
        disabled_reason: None,
        recent_rank,
        is_common: false,
    });
}

/// Translate with AI, which is in the Translations window.
fn push_translate_entry(editor: &Editor, entries: &mut Vec<SearchEntry>) {
    use crate::ribbon::spec::UiAction;
    let id = "translate:ai".to_owned();
    let recent_rank = editor.recent_commands().iter().position(|r| r == &id);
    entries.push(SearchEntry {
        synonyms: localized_synonyms_for("translate", &id),
        id,
        label: tl!("Translate with AI…").to_owned(),
        english_label: "Translate with AI…".to_owned(),
        category: format!("{} › {}", tl!("Slides"), tl!("Languages and Captions")),
        english_category: "Slides › Languages and Captions".to_owned(),
        help: String::new(),
        english_help: "",
        shortcut: None,
        target: EntryTarget::TranslateWithAi,
        disabled_reason: crate::ribbon::ui_available(editor, UiAction::Translations)
            .err()
            .map(|reason| tl!(reason).to_owned()),
        recent_rank,
        is_common: false,
    });
}

/// Each slide design by name (Design › Slide designs).
fn push_design_entries(
    editor: &Editor,
    designs: Vec<(crate::design_gallery::DesignEntry, Option<String>)>,
    entries: &mut Vec<SearchEntry>,
) {
    let unavailable = crate::design_gallery::available(editor)
        .err()
        .map(|reason| tl!(reason).to_owned());
    for (design, blocked) in designs {
        let id = format!("design:{}", design.id);
        let recent_rank = editor.recent_commands().iter().position(|r| r == &id);
        entries.push(SearchEntry {
            synonyms: String::new(),
            id,
            label: design.name,
            english_label: design.english_name,
            category: format!("{} › {}", tl!("Design"), tl!("Slide designs")),
            english_category: "Design › Slide designs".to_owned(),
            help: design.group,
            english_help: design.english_group,
            shortcut: None,
            target: EntryTarget::Design { design: design.id },
            disabled_reason: unavailable.clone().or(blocked),
            recent_rank,
            is_common: false,
        });
    }
}

/// The theme pack actions, and one entry for each installed pack.
pub(crate) fn push_theme_pack_entries(editor: &Editor, entries: &mut Vec<SearchEntry>) {
    use crate::theme_packs::Action;
    let state = &editor.ui.theme_packs;
    let mut actions = vec![
        (
            "theme_pack:open".to_owned(),
            tl!("Open theme pack…").to_owned(),
            "Open theme pack…".to_owned(),
            Action::Open,
        ),
        (
            "theme_pack:save".to_owned(),
            tl!("Save theme as pack…").to_owned(),
            "Save theme as pack…".to_owned(),
            Action::Save,
        ),
    ];
    // Without pack files only the built-in packs can be applied.
    if !state.files_available {
        actions.clear();
    }
    if state.library_available || state.files_available {
        actions.push((
            "theme_pack:manage".to_owned(),
            tl!("Manage theme packs…").to_owned(),
            "Manage theme packs…".to_owned(),
            Action::Manage,
        ));
    }
    let builtin = coursecraft_engine::builtin_theme_pack_list();
    let installed = state.library.iter().filter(|e| e.damaged.is_none());
    for (key, name, shown) in builtin
        .iter()
        .map(|info| (info.key, info.name, tl!(info.name).to_owned()))
        .chain(installed.map(|e| (e.key.as_str(), e.name.as_str(), crate::i18n::ltr(&e.name))))
    {
        actions.push((
            format!("theme_pack:apply:{key}"),
            crate::i18n::translate_with("Apply theme pack: {name}", &[("name", &shown)]),
            format!("Apply theme pack: {name}"),
            Action::Apply(key.to_owned()),
        ));
    }
    for (id, label, english_label, action) in actions {
        let recent_rank = editor.recent_commands().iter().position(|r| r == &id);
        entries.push(SearchEntry {
            synonyms: String::new(),
            id,
            label,
            english_label,
            category: format!("{} › {}", tl!("Design"), tl!("Themes")),
            english_category: "Design › Themes".to_owned(),
            help: String::new(),
            english_help: "",
            shortcut: None,
            target: EntryTarget::ThemePack(action),
            disabled_reason: None,
            recent_rank,
            is_common: false,
        });
    }
}

fn build_results(editor: &mut Editor, query: &str) -> Vec<ScoredEntry> {
    let designs = crate::design_gallery::choices(editor);
    let mut entries = collect_entries(editor);
    push_design_entries(editor, designs, &mut entries);
    push_theme_pack_entries(editor, &mut entries);
    push_question_entries(editor, &mut entries);
    push_translate_entry(editor, &mut entries);
    push_course_info_entry(editor, &mut entries);
    let trimmed = crate::i18n::strip_rlm(query.trim());
    let ui_code = crate::i18n::I18N.code(crate::i18n::current());
    let ui_folder = craft_i18n::Folder::new(ui_code);
    let en_folder = craft_i18n::Folder::new("en");
    let query_ui = ui_folder.key(&trimmed);
    let query_en = en_folder.key(&trimmed);
    let mut scored: Vec<ScoredEntry> = entries
        .into_iter()
        .filter_map(|entry| {
            let score = score_entry(&entry, &query_ui, &query_en, ui_folder, en_folder)?;
            Some(ScoredEntry { entry, score })
        })
        .collect();

    scored.sort_by(|a, b| {
        b.score
            .cmp(&a.score)
            .then_with(|| a.entry.label.cmp(&b.entry.label))
    });

    if query_ui.is_empty() && query_en.is_empty() {
        // Recent items first (up to MAX_RECENT_EMPTY), then common actions
        let mut recent_count = 0usize;
        scored.retain(|s| {
            if s.entry.recent_rank.is_some() {
                if recent_count < MAX_RECENT_EMPTY {
                    recent_count += 1;
                    true
                } else {
                    false
                }
            } else {
                true
            }
        });
    }
    scored.truncate(MAX_RESULTS);
    scored
}

fn record_recent(editor: &mut Editor, id: &str, requests: &mut Vec<EditorRequest>) {
    let mut recent = editor.recent_commands().to_vec();
    recent.retain(|existing| existing != id);
    recent.insert(0, id.to_owned());
    recent.truncate(MAX_RECENT_STORED);
    editor.set_recent_commands(recent.clone());
    requests.push(EditorRequest::SetRecentCommands(recent));
}

fn execute_entry(
    editor: &mut Editor,
    entry: &SearchEntry,
    ctx: &egui::Context,
    requests: &mut Vec<EditorRequest>,
) -> bool {
    if entry.disabled_reason.is_some() {
        return false;
    }
    let id = entry.id.clone();
    let mut record = true;
    match &entry.target {
        EntryTarget::Ribbon { action } => {
            crate::ribbon::dispatch_action(editor, *action, ctx, requests);
        }
        EntryTarget::Align { edge } => {
            if let Some(params) = crate::menu::align_params(editor, edge) {
                editor.run("object.align", params);
            }
        }
        EntryTarget::Distribute { axis } => {
            if let Some(params) = crate::menu::distribute_params(editor, axis) {
                editor.run("object.distribute", params);
            }
        }
        EntryTarget::MatchSize { dimension } => {
            if let Some(params) = crate::menu::match_size_params(editor, dimension) {
                editor.run("object.match_size", params);
            }
        }
        EntryTarget::Slide { slide_id } => {
            editor.ui.story_view = false;
            editor.ui.editing_state = None;
            if editor.ui.master_view {
                editor.toggle_master_view();
            }
            editor.selection.slide = slide_id.clone();
            editor.selection.layer = None;
            editor.selection.object = None;
            editor.selection.also.clear();
            editor.selection.also_slides.clear();
            record = false;
        }
        EntryTarget::Object {
            layer_id,
            object_id,
        } => {
            editor.ui.story_view = false;
            editor.ui.editing_state = None;
            editor.selection.layer = layer_id.clone();
            editor.selection.object = Some(object_id.clone());
            editor.selection.also.clear();
            editor.ui.scroll_to_object = Some(object_id.clone());
            ctx.request_repaint();
            record = false;
        }
        EntryTarget::ThemePack(action) => {
            crate::theme_packs::run_action(editor, action, requests);
        }
        EntryTarget::TranslateWithAi => {
            editor.open_translations_at(crate::languages::TranslationsCategory::Texts, None);
        }
        EntryTarget::CourseInfo => {
            editor.open_course_info(crate::course_settings::CourseSettingsTab::General);
        }
        EntryTarget::Question(kind) => crate::toolbar::insert_question(editor, *kind),
        EntryTarget::Design { design } => {
            crate::slides::apply_layout(editor, design);
        }
        EntryTarget::Panel(panel) => {
            crate::panels::open_at(editor, *panel, None);
        }
        EntryTarget::ViewToggle(kind) => match kind {
            ViewToggleKind::ThemeLight => {
                editor.theme_pref = ThemePref::Light;
                requests.push(EditorRequest::SetTheme(ThemePref::Light));
            }
            ViewToggleKind::ThemeDark => {
                editor.theme_pref = ThemePref::Dark;
                requests.push(EditorRequest::SetTheme(ThemePref::Dark));
            }
            ViewToggleKind::ThemeSystem => {
                editor.theme_pref = ThemePref::System;
                requests.push(EditorRequest::SetTheme(ThemePref::System));
            }
            ViewToggleKind::Rulers => {
                let on = !editor.session.course.editor.show_rulers;
                editor.run("view.set", json!({ "show_rulers": on }));
            }
            ViewToggleKind::Grid => {
                let on = !editor.session.course.editor.show_grid;
                editor.run("view.set", json!({ "show_grid": on }));
            }
            ViewToggleKind::ShowOffSlideObjects => {
                editor.set_show_off_slide_objects(!editor.ui.prefs.show_off_slide_objects);
            }
            ViewToggleKind::Guides => {
                let on = !editor.session.course.editor.show_guides;
                editor.run("view.set", json!({ "show_guides": on }));
            }
            ViewToggleKind::SnapToGrid => {
                let on = !editor.session.course.editor.snap_to_grid;
                editor.run("view.set", json!({ "snap_to_grid": on }));
            }
            ViewToggleKind::SnapToGuides => {
                editor.ui.snap_to_guides = !editor.ui.snap_to_guides;
            }
        },
    }
    if record {
        record_recent(editor, &id, requests);
    }
    true
}

/// Render the Command Search modal overlay when `editor.ui.command_search.open` is true.
pub fn show_command_search(
    editor: &mut Editor,
    ctx: &egui::Context,
    requests: &mut Vec<EditorRequest>,
) {
    if !editor.ui.command_search.open {
        return;
    }

    if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
        editor.ui.command_search.close();
        return;
    }

    let p = palette(ctx);
    let mode = theme_mode(ctx);
    let screen_rect = ctx.content_rect();
    let mut close = false;

    // Backdrop
    Area::new(Id::unique("command_search_backdrop"))
        .order(Order::Middle)
        .fixed_pos(screen_rect.min)
        .show(ctx, |ui| {
            ui.painter()
                .rect_filled(screen_rect, 0.0, crate::widgets::modal_backdrop_color(mode));
            let (_, resp) = ui.allocate_exact_size(screen_rect.size(), Sense::click());
            if resp.clicked() {
                close = true;
            }
        });

    if close {
        editor.ui.command_search.close();
        return;
    }

    if !editor.ui.ribbon.visible {
        crate::ribbon::refresh_text_state(editor);
    }

    // Consume navigation and execution keys before TextEdit sees them.
    let arrow_down = ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::ArrowDown));
    let arrow_up = ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::ArrowUp));
    let enter_pressed = ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter));

    let area = crate::dialog::dialog_area(ctx);
    let dialog_w = DIALOG_WIDTH.min((area.width() - 32.0).max(240.0));
    let dialog_h = DIALOG_MAX_HEIGHT.min((area.height() - 32.0).max(200.0));
    let dialog_x = area.min.x + (area.width() - dialog_w) * 0.5;
    let dialog_y = area.min.y + (area.height() - dialog_h) * 0.35;
    let dialog_pos = pos2(dialog_x, dialog_y);

    let mut chosen_entry: Option<SearchEntry> = None;

    Area::new(Id::unique("command_search_dialog"))
        .order(Order::Foreground)
        .fade_in(false)
        .constrain_to(area)
        .fixed_pos(dialog_pos)
        .show(ctx, |ui| {
            let frame = egui::Frame::NONE
                .fill(p.raised)
                .corner_radius(CornerRadius::same(10))
                .stroke(Stroke::new(1.0, p.border))
                .shadow(dialog_shadow(mode))
                .inner_margin(12.0);

            frame.show(ui, |ui| {
                let inner_w = dialog_w - 24.0;
                ui.set_width(inner_w);
                ui.set_max_height(dialog_h - 24.0);

                // Search input runs before build_results so every keystroke updates
                // the list on the same frame with zero lag.
                let edit_resp = crate::widgets::text_field_sized(
                    ui,
                    vec2(inner_w, 32.0),
                    TextEdit::singleline(&mut editor.ui.command_search.query)
                        .align(crate::i18n::text_edit_align())
                        .id(Id::unique("command_search_input"))
                        .hint_text(tl!("Search commands, slides, objects…"))
                        .font(FontId::proportional(14.0)),
                );
                if editor.ui.command_search.focus_input {
                    edit_resp.request_focus();
                    editor.ui.command_search.focus_input = false;
                }
                if edit_resp.changed() {
                    editor.ui.command_search.selected_index = 0;
                    editor.ui.command_search.scroll_to_selected = true;
                }

                let query = editor.ui.command_search.query.clone();
                let mut results = build_results(editor, &query);
                if results.is_empty() {
                    editor.ui.command_search.selected_index = 0;
                } else {
                    if editor.ui.command_search.selected_index >= results.len() {
                        editor.ui.command_search.selected_index = results.len() - 1;
                    }
                    if arrow_down {
                        editor.ui.command_search.selected_index =
                            editor.ui.command_search.selected_index.saturating_add(1)
                                % results.len();
                        editor.ui.command_search.scroll_to_selected = true;
                    }
                    if arrow_up {
                        editor.ui.command_search.selected_index =
                            if editor.ui.command_search.selected_index == 0 {
                                results.len() - 1
                            } else {
                                editor.ui.command_search.selected_index - 1
                            };
                        editor.ui.command_search.scroll_to_selected = true;
                    }
                }

                ui.add_space(8.0);
                ui.separator();
                ui.add_space(4.0);

                if results.is_empty() {
                    ui.add_space(16.0);
                    ui.centered_and_justified(|ui| {
                        ui.label(
                            RichText::new(tl!("No matching commands"))
                                .color(p.text_secondary)
                                .size(13.0),
                        );
                    });
                    ui.add_space(16.0);
                    return;
                }

                let mut clicked_idx: Option<usize> = None;
                let list_h = (dialog_h - 86.0).max(100.0);
                ScrollArea::vertical()
                    .id_salt("command_search_results")
                    .max_height(list_h)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        for (idx, item) in results.iter().enumerate() {
                            let is_selected = idx == editor.ui.command_search.selected_index;
                            let entry = &item.entry;
                            let enabled = entry.disabled_reason.is_none();
                            let row_h = if entry.disabled_reason.is_some() {
                                42.0
                            } else {
                                32.0
                            };

                            let (row_rect, row_resp) = ui.allocate_exact_size(
                                vec2(ui.available_width(), row_h),
                                if enabled {
                                    Sense::click()
                                } else {
                                    Sense::hover()
                                },
                            );

                            row_resp.widget_info(|| {
                                egui::WidgetInfo::labeled(egui::Role::Button, enabled, &entry.label)
                            });

                            if is_selected && editor.ui.command_search.scroll_to_selected {
                                ui.scroll_to_rect(row_rect, None);
                            }

                            // The keyboard selection is an accent tint with a left accent bar; the
                            // pointer gets the opaque raised hover tone, so the two never look alike.
                            if is_selected {
                                let fill = if enabled && row_resp.hovered() {
                                    crate::widgets::selected_hover_fill(&p)
                                } else {
                                    p.accent_subtle
                                };
                                ui.painter()
                                    .rect_filled(row_rect, CornerRadius::same(6), fill);
                                ui.painter().rect_filled(
                                    egui::Rect::from_min_size(
                                        row_rect.min + vec2(0.0, 6.0),
                                        vec2(3.0, (row_rect.height() - 12.0).max(0.0)),
                                    ),
                                    CornerRadius::same(2),
                                    p.accent,
                                );
                            } else if enabled && row_resp.hovered() {
                                ui.painter().rect_filled(
                                    row_rect,
                                    CornerRadius::same(6),
                                    p.hover_raised,
                                );
                            }
                            let row_resp = crate::widgets::with_pointer(row_resp, enabled);

                            let text_color = if enabled { p.text } else { p.text_disabled };
                            let mut content_rect = row_rect.shrink2(vec2(10.0, 4.0));

                            // Shortcut keycap on the right
                            if let Some(sc) = entry.shortcut {
                                let sc_label = crate::menu::shortcut_label(ctx, sc);
                                let galley = ui.painter().layout_no_wrap(
                                    sc_label,
                                    FontId::proportional(11.0),
                                    p.text_secondary,
                                );
                                let cap_w = galley.size().x + 12.0;
                                let cap_h = 20.0;
                                let cap_rect = Rect::from_min_size(
                                    pos2(
                                        content_rect.max.x - cap_w,
                                        row_rect.center().y - cap_h * 0.5,
                                    ),
                                    vec2(cap_w, cap_h),
                                );
                                ui.painter().rect(
                                    cap_rect,
                                    CornerRadius::same(4),
                                    p.panel,
                                    Stroke::new(1.0, p.border),
                                    egui::StrokeKind::Inside,
                                );
                                ui.painter().galley(
                                    pos2(
                                        cap_rect.min.x + 6.0,
                                        cap_rect.center().y - galley.size().y * 0.5,
                                    ),
                                    galley,
                                    p.text_secondary,
                                );
                                content_rect.max.x = cap_rect.min.x - 8.0;
                            }

                            // Primary label + category pill
                            let label_galley = ui.painter().layout_no_wrap(
                                entry.label.clone(),
                                FontId::proportional(13.0),
                                text_color,
                            );
                            let label_y = if entry.disabled_reason.is_some() {
                                content_rect.min.y + 1.0
                            } else {
                                row_rect.center().y - label_galley.size().y * 0.5
                            };
                            let label_w = label_galley.size().x;
                            ui.painter().galley(
                                pos2(content_rect.min.x, label_y),
                                label_galley,
                                text_color,
                            );

                            if !entry.category.is_empty() {
                                let cat_x = content_rect.min.x + label_w + 8.0;
                                if cat_x + 20.0 < content_rect.max.x {
                                    let cat_galley = ui.painter().layout_no_wrap(
                                        entry.category.clone(),
                                        FontId::proportional(11.0),
                                        p.text_secondary,
                                    );
                                    let cat_y = label_y + 1.5;
                                    ui.painter().galley(
                                        pos2(cat_x, cat_y),
                                        cat_galley,
                                        p.text_secondary,
                                    );
                                }
                            }

                            if let Some(reason) = &entry.disabled_reason {
                                let reason_galley = ui.painter().layout_no_wrap(
                                    reason.clone(),
                                    FontId::proportional(11.0),
                                    p.text_disabled,
                                );
                                ui.painter().galley(
                                    pos2(content_rect.min.x, content_rect.min.y + 18.0),
                                    reason_galley,
                                    p.text_disabled,
                                );
                            }

                            if enabled && row_resp.clicked() {
                                clicked_idx = Some(idx);
                            }
                        }
                    });

                editor.ui.command_search.scroll_to_selected = false;

                let chosen_idx = clicked_idx
                    .or_else(|| enter_pressed.then_some(editor.ui.command_search.selected_index));
                if let Some(idx) = chosen_idx
                    && idx < results.len()
                {
                    chosen_entry = Some(results.swap_remove(idx).entry);
                }
            });
        });

    if let Some(entry) = chosen_entry
        && execute_entry(editor, &entry, ctx, requests)
    {
        editor.ui.command_search.close();
        ctx.request_repaint();
    }
}
