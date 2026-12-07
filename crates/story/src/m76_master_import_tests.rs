//! M76: a Storyline master's and layout's triggers and interactive objects import onto
//! the CourseCraft master, not as copies on every slide. Small packages built here
//! from the format notes; no sample project is ever committed.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::io::Write as _;

use coursecraft_course::{Action, Course, Event};
use coursecraft_logic::{Effect, Input, Player};

use crate::{Limits, import_story, import_story_with_limits};

const VAR_SECTION: &str = "11111111-0000-0000-0000-000000000011";
const VAR_TITLE: &str = "11111111-0000-0000-0000-000000000012";
const VAR_COUNT: &str = "11111111-0000-0000-0000-000000000013";
const LAYOUT_INTERNAL: &str = "66666666-0000-0000-0000-000000000012";

fn zip(parts: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let mut out = std::io::Cursor::new(Vec::new());
    {
        let mut w = zip::ZipWriter::new(&mut out);
        let opts = zip::write::SimpleFileOptions::default();
        for (name, bytes) in parts {
            w.start_file(*name, opts).unwrap();
            w.write_all(bytes).unwrap();
        }
        w.finish().unwrap();
    }
    out.into_inner()
}

fn rels(body: &str) -> Vec<u8> {
    format!(
        r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{body}</Relationships>"#
    )
    .into_bytes()
}

/// Two slides on one layout. The master draws a footer and, on its timeline start,
/// sets `Title` when `Section` is 1; the layout draws Back and Next buttons and counts
/// each slide start in `Count`. The slides have no triggers of their own except the
/// second, which sets `Title` itself on its start.
fn package() -> Vec<u8> {
    package_with("")
}

/// [`package`] with `extra` triggers after the master's own.
fn package_with(extra: &str) -> Vec<u8> {
    build(1, extra, "", &[2], "")
}

/// The package: `Section` starts at `section`, `extra` triggers follow the master's
/// own, `extra_shapes` follow the layout's buttons, and scene `i` holds `scenes[i]`
/// slides, all on the layout, each drawing `slide_shapes`.
fn build(
    section: u32,
    extra: &str,
    extra_shapes: &str,
    scenes: &[usize],
    slide_shapes: &str,
) -> Vec<u8> {
    let footer = r#"&lt;Document&gt;&lt;Content&gt;&lt;Block&gt;&lt;Span Text=&quot;Footer&quot; /&gt;&lt;/Block&gt;&lt;/Content&gt;&lt;/Document&gt;"#;
    let master_shapes = format!(
        r#"<textBox g="footer" name="Footer"><loc l="0" t="700" r="200" b="720" /><text>{footer}</text></textBox>"#
    );
    let master_trigs = format!(
        r#"<trigLst><trig type="user"><data event="OnStart" action="adjustVar"><other varG="{VAR_TITLE}" op="ass" varVal1="Indice" /></data><condLst><trigCond dataType="value" op="eq" varG="{VAR_SECTION}" floatVal1="1" andOr="and" /></condLst></trig>{extra}</trigLst>"#
    );
    let layout_shapes = format!(
        r#"<oval g="back" name="Back"><loc l="0" t="600" r="80" b="640" /><trigLst><trig type="user"><data event="OnClick" action="jumpToSlide" actSubType="prev" /><condLst /></trig></trigLst></oval><oval g="next" name="Next"><loc l="1100" t="600" r="1180" b="640" /><trigLst><trig type="user"><data event="OnClick" action="jumpToSlide" actSubType="next" /><condLst /></trig></trigLst></oval>{extra_shapes}"#
    );
    let layout_trigs = format!(
        r#"<trigLst><trig type="user"><data event="OnStart" action="adjustVar"><other varG="{VAR_COUNT}" op="add" dblVal="1" /></data><condLst /></trig></trigLst>"#
    );
    let slide2_trigs = format!(
        r#"<trigLst><trig type="user"><data event="OnStart" action="adjustVar"><other varG="{VAR_TITLE}" op="ass" varVal1="Own" /></data><condLst /></trig></trigLst>"#
    );
    let total: usize = scenes.iter().sum();
    let slide_g = |k: usize| format!("22222222-0000-0000-0000-0000000001{k:02}");
    let mut k = 0usize;
    let scene_xml: String = scenes
        .iter()
        .enumerate()
        .map(|(i, &count)| {
            let ids: String = (0..count)
                .map(|_| {
                    k += 1;
                    format!("<sldId>Rs{k}</sldId>")
                })
                .collect();
            format!(r#"<scene g="s{i}" name="S{i}"><sldIdLst>{ids}</sldIdLst></scene>"#)
        })
        .collect();
    let slide_rels: String = (1..=total)
        .map(|k| {
            format!(
                r#"<Relationship Type="slide" Target="/story/slides/slide{k}.xml" Id="Rs{k}" />"#
            )
        })
        .collect();
    let mut parts: Vec<(String, Vec<u8>)> = (1..=total)
        .map(|k| {
            let own = if k == 2 { slide2_trigs.as_str() } else { "" };
            (
                format!("story/slides/slide{k}.xml"),
                format!(
                    r#"<sld g="{}" layoutG="{LAYOUT_INTERNAL}" name="Slide {k}"><shapeLst>{slide_shapes}</shapeLst>{own}</sld>"#,
                    slide_g(k)
                )
                .into_bytes(),
            )
        })
        .collect();
    let fixed = [
        (
            "_rels/.rels",
            rels(r#"<Relationship Type="main" Target="/story/story.xml" Id="R1" />"#),
        ),
        (
            "story/story.xml",
            format!(
                r#"<story id="p"><varLst>
<var g="{VAR_SECTION}" name="Section" dataType="num" val="{section}" type="user" />
<var g="{VAR_TITLE}" name="Title" dataType="text" val="Start" type="user" />
<var g="{VAR_COUNT}" name="Count" dataType="num" val="0" type="user" />
</varLst><sceneLst>{scene_xml}</sceneLst><propLst><prop id="15"><sz w="1280" h="720" /></prop></propLst></story>"#
            )
            .into_bytes(),
        ),
        (
            "story/_rels/story.xml.rels",
            rels(&format!(
                r#"{slide_rels}<Relationship Type="theme" Target="/story/theme/theme.xml" Id="Rt" />"#
            )),
        ),
        ("story/theme/theme.xml", b"<theme />".to_vec()),
        (
            "story/theme/_rels/theme.xml.rels",
            rels(
                r#"<Relationship Type="slideMaster" Target="/story/slideMasters/slideMaster.xml" Id="Rm" />"#,
            ),
        ),
        (
            "story/slideMasters/slideMaster.xml",
            format!(r#"<master g="m1" name="Clean"><bg><solidFill><clr><srgbClr val="FFFFFF" /></clr></solidFill></bg><shapeLst>{master_shapes}</shapeLst>{master_trigs}</master>"#).into_bytes(),
        ),
        (
            "story/slideMasters/_rels/slideMaster.xml.rels",
            rels(
                r#"<Relationship Type="slideLayout" Target="/story/slideLayouts/slideLayout.xml" Id="Rl" />"#,
            ),
        ),
        (
            "story/slideLayouts/slideLayout.xml",
            format!(r#"<layout g="66666666-0000-0000-0000-000000000011" internalG="{LAYOUT_INTERNAL}" name="Title Only"><shapeLst>{layout_shapes}</shapeLst>{layout_trigs}</layout>"#).into_bytes(),
        ),
        ("[Content_Types].xml", b"<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\" />".to_vec()),
    ];
    parts.extend(fixed.into_iter().map(|(n, b)| (n.to_string(), b)));
    let refs: Vec<(&str, Vec<u8>)> = parts.iter().map(|(n, b)| (n.as_str(), b.clone())).collect();
    zip(&refs)
}

fn import() -> Course {
    import_story(&package(), "T").unwrap().course
}

/// The id of the object named `name`, on the master or on `slide`'s base layer.
fn object_id(c: &Course, slide: usize, name: &str) -> String {
    let s = &c.scenes[0].slides[slide];
    c.masters
        .iter()
        .flat_map(|m| m.objects.iter())
        .chain(s.objects.iter())
        .find(|o| o.name == name)
        .map(|o| o.id.clone())
        .unwrap_or_else(|| panic!("no object named {name}"))
}

#[test]
fn m76_master_on_start_set_variable_stays_on_master() {
    let c = import();
    assert_eq!(c.masters.len(), 1);
    let m = &c.masters[0];
    let starts: Vec<_> = m
        .triggers
        .iter()
        .filter(|t| matches!(t.when, Event::TimelineStarts { .. }))
        .collect();
    assert_eq!(starts.len(), 2, "the master's then the layout's");
    let first = serde_json::to_value(starts[0]).unwrap();
    assert_eq!(first["action"]["action"], "set_variable");
    assert_eq!(first["action"]["variable"], "Title");
    assert_eq!(
        first["condition"]["compare"]["variable"], "Section",
        "the condition comes along: {first}"
    );
    let second = serde_json::to_value(starts[1]).unwrap();
    assert_eq!(second["action"]["variable"], "Count");
    for s in &c.scenes[0].slides {
        assert_eq!(s.master.as_deref(), Some(m.id.as_str()));
        assert!(
            s.triggers.iter().all(|t| !matches!(
                &t.action,
                Action::SetVariable { variable, .. } if variable == "Count"
            )),
            "no slide carries a copy of a master trigger: {:?}",
            s.triggers
        );
    }
    assert!(c.scenes[0].slides[0].triggers.is_empty());
    assert_eq!(c.scenes[0].slides[1].triggers.len(), 1, "its own only");
}

#[test]
fn m76_layout_back_next_buttons_stay_on_master() {
    let c = import();
    let m = &c.masters[0];
    let names: Vec<&str> = m.objects.iter().map(|o| o.name.as_str()).collect();
    assert_eq!(names, ["Footer", "Back", "Next"]);
    for name in ["Back", "Next"] {
        let id = m
            .objects
            .iter()
            .find(|o| o.name == name)
            .unwrap()
            .id
            .clone();
        let click = m
            .triggers
            .iter()
            .find(|t| matches!(&t.when, Event::Click { object } if *object == id))
            .unwrap_or_else(|| panic!("{name}'s click trigger is on the master"));
        assert!(matches!(click.action, Action::JumpToSlide { .. }));
    }
    for s in &c.scenes[0].slides {
        assert!(
            s.objects.is_empty(),
            "no copies on {}: {:?}",
            s.id,
            s.objects
        );
        assert!(
            s.triggers
                .iter()
                .all(|t| !matches!(t.when, Event::Click { .. })),
            "no copied click triggers on {}",
            s.id
        );
    }
}

#[test]
fn m76_master_and_slide_ids_are_disjoint() {
    let c = import();
    let master_ids: Vec<&str> = c.masters[0].objects.iter().map(|o| o.id.as_str()).collect();
    for s in &c.scenes[0].slides {
        for o in &s.objects {
            assert!(!master_ids.contains(&o.id.as_str()));
        }
    }
}

#[test]
fn m76_imported_course_validates() {
    let c = import();
    let issues = c.validate();
    let errors: Vec<_> = issues
        .iter()
        .filter(|i| i.severity == coursecraft_course::Severity::Error)
        .collect();
    assert!(errors.is_empty(), "{errors:#?}");
}

/// Start, Next, Back, Next on the imported course, as the effects the player reports.
fn simulate(c: &Course) -> Vec<String> {
    let play = c.for_play();
    let mut p = Player::new(&play).expect("player");
    let mut out = Vec::new();
    let mut record = |fx: Vec<Effect>| {
        for e in fx {
            out.push(serde_json::to_string(&e).unwrap());
        }
    };
    record(p.handle(&Input::Start));
    for (slide, name) in [(0, "Next"), (1, "Back"), (0, "Next")] {
        let object = object_id(c, slide, name);
        record(p.handle(&Input::Click { object }));
    }
    out.push(format!("Title={:?}", p.variable("Title")));
    out.push(format!("Count={:?}", p.variable("Count")));
    out
}

#[test]
fn m76_imported_course_simulates_like_before() {
    // Recorded from the importer that copied master and layout triggers and buttons
    // onto every slide, before M76.
    let expected = [
        r#"{"effect":"slide_entered","slide":"slide1"}"#,
        r#"{"effect":"variable_changed","variable":"Title","value":"Indice"}"#,
        r#"{"effect":"variable_changed","variable":"Count","value":1.0}"#,
        r#"{"effect":"slide_entered","slide":"slide2"}"#,
        r#"{"effect":"variable_changed","variable":"Count","value":2.0}"#,
        r#"{"effect":"variable_changed","variable":"Title","value":"Own"}"#,
        r#"{"effect":"slide_entered","slide":"slide1"}"#,
        r#"{"effect":"variable_changed","variable":"Title","value":"Indice"}"#,
        r#"{"effect":"variable_changed","variable":"Count","value":3.0}"#,
        r#"{"effect":"slide_entered","slide":"slide2"}"#,
        r#"{"effect":"variable_changed","variable":"Count","value":4.0}"#,
        r#"{"effect":"variable_changed","variable":"Title","value":"Own"}"#,
        r#"Title=Some(Text("Own"))"#,
        r#"Count=Some(Number(4.0))"#,
    ];
    let c = import();
    assert!(c.masters_need_play(), "the master plays: {:?}", c.masters);
    assert_eq!(simulate(&c), expected);
}

#[test]
fn m76_master_trigger_naming_a_layer_is_reported_not_kept() {
    let extra = r#"<trig type="user"><data event="OnStart" action="hideSubSlide" actSubType="me" /></trig><trig type="user"><data event="OnStart" action="showSubSlide" actSubType="spec"><sldLayer showG="44444444-0000-0000-0000-000000000099" /></data></trig>"#;
    let imported = import_story(&package_with(extra), "T").unwrap();
    let c = &imported.course;
    let json = serde_json::to_string(&c.masters[0].triggers).unwrap();
    assert!(!json.contains("layer"), "{json}");
    assert_eq!(c.masters[0].triggers.len(), 4, "the other triggers stay");
    let notes: Vec<&str> = imported
        .report
        .notes
        .iter()
        .map(|n| n.detail.as_str())
        .collect();
    assert!(
        notes.contains(
            &"master or layout trigger that names a layer, left out on every slide made from the layout"
        ),
        "{notes:?}"
    );
    assert!(
        notes.contains(&"show a layer that was not imported"),
        "{notes:?}"
    );
    let errors: Vec<_> = c
        .validate()
        .into_iter()
        .filter(|i| i.severity == coursecraft_course::Severity::Error)
        .collect();
    assert!(errors.is_empty(), "{errors:#?}");
}

#[test]
fn m76_master_condition_stops_its_trigger_when_section_is_not_1() {
    let c = import_story(&build(2, "", "", &[2], ""), "T")
        .unwrap()
        .course;
    let expected = [
        r#"{"effect":"slide_entered","slide":"slide1"}"#,
        r#"{"effect":"variable_changed","variable":"Count","value":1.0}"#,
        r#"{"effect":"slide_entered","slide":"slide2"}"#,
        r#"{"effect":"variable_changed","variable":"Count","value":2.0}"#,
        r#"{"effect":"variable_changed","variable":"Title","value":"Own"}"#,
        r#"{"effect":"slide_entered","slide":"slide1"}"#,
        r#"{"effect":"variable_changed","variable":"Count","value":3.0}"#,
        r#"{"effect":"slide_entered","slide":"slide2"}"#,
        r#"{"effect":"variable_changed","variable":"Count","value":4.0}"#,
        r#"Title=Some(Text("Own"))"#,
        r#"Count=Some(Number(4.0))"#,
    ];
    assert_eq!(simulate(&c), expected);
}

/// A layout button that jumps to the next scene, and the layout's own Next-button
/// trigger that does the same.
const NEXT_SCENE: &str = r#"<oval g="nextscene" name="Next Scene"><loc l="600" t="600" r="680" b="640" /><trigLst><trig type="user"><data event="OnClick" action="jumpToScene" actSubType="next" /><condLst /></trig></trigLst></oval>"#;
const NEXT_BUTTON_SCENE: &str = r#"<trig type="user"><data event="OnNextButtonClick" action="jumpToScene" actSubType="next" /></trig>"#;

fn slide<'c>(c: &'c Course, id: &str) -> &'c coursecraft_course::Slide {
    c.scenes
        .iter()
        .flat_map(|s| s.slides.iter())
        .find(|s| s.id == id)
        .unwrap()
}

#[test]
fn m76_layout_next_scene_trigger_resolves_on_each_slide() {
    // Scenes: [slide1, slide2], [slide3, slide4], [slide5].
    let imported = import_story(
        &build(1, NEXT_BUTTON_SCENE, NEXT_SCENE, &[2, 2, 1], ""),
        "T",
    )
    .unwrap();
    let c = &imported.course;
    let m = &c.masters[0];
    assert!(
        m.objects.iter().all(|o| o.name != "Next Scene"),
        "the scene-relative button goes to each slide"
    );
    let master_trigs = serde_json::to_string(&m.triggers).unwrap();
    assert!(!master_trigs.contains("slide3") && !master_trigs.contains("slide5"));
    assert_eq!(m.triggers.len(), 4, "OnStart ×2, Back and Next stay");
    let target_of = |id: &str| {
        let s = slide(c, id);
        let button = s.objects.iter().find(|o| o.name == "Next Scene").unwrap();
        let t = s
            .triggers
            .iter()
            .find(|t| matches!(&t.when, Event::Click { object } if *object == button.id))
            .map(|t| serde_json::to_value(&t.action).unwrap());
        t.map(|a| a["target"]["id"].as_str().unwrap_or_default().to_string())
    };
    assert_eq!(
        target_of("slide1").as_deref(),
        Some("slide3"),
        "middle of a scene"
    );
    assert_eq!(
        target_of("slide2").as_deref(),
        Some("slide3"),
        "last of a scene"
    );
    assert_eq!(
        target_of("slide3").as_deref(),
        Some("slide5"),
        "middle of a scene"
    );
    assert_eq!(
        target_of("slide4").as_deref(),
        Some("slide5"),
        "last of a scene"
    );
    assert_eq!(target_of("slide5"), None, "no next scene");
    let notes = &imported.report.notes;
    assert!(
        notes
            .iter()
            .any(|n| n.slide == Some(5) && n.detail.contains("scene")),
        "the last scene's jump is reported: {notes:?}"
    );
    // The Next-button trigger is the player's own Next on a scene's last slide and is
    // reported on the others: never dropped silently.
    for n in [1, 3] {
        assert!(
            notes
                .iter()
                .any(|x| x.slide == Some(n) && x.detail.contains("OnNextButtonClick")),
            "slide {n}: {notes:?}"
        );
    }
    // No slide carries a copy of the master's other triggers: each has its button's
    // click (and slide2 its own start trigger) only.
    for s in c.scenes.iter().flat_map(|s| s.slides.iter()) {
        let own = usize::from(s.id == "slide2");
        let clicks = usize::from(s.id != "slide5");
        assert_eq!(s.triggers.len(), own + clicks, "{}: {:?}", s.id, s.triggers);
        assert!(s.triggers.iter().all(|t| !matches!(
            &t.action,
            Action::SetVariable { variable, .. } if variable == "Count"
        )));
    }
    let errors: Vec<_> = c
        .validate()
        .into_iter()
        .filter(|i| i.severity == coursecraft_course::Severity::Error)
        .collect();
    assert!(errors.is_empty(), "{errors:#?}");
    // Played: Next Scene from slide1 lands on slide3; Next, then Next Scene from the
    // scene's last slide lands on slide5.
    let play = c.for_play();
    let mut p = Player::new(&play).expect("player");
    p.handle(&Input::Start);
    let button = |id: &str| {
        slide(c, id)
            .objects
            .iter()
            .find(|o| o.name == "Next Scene")
            .unwrap()
            .id
            .clone()
    };
    let fx = p.handle(&Input::Click {
        object: button("slide1"),
    });
    assert!(
        fx.contains(&Effect::SlideEntered {
            slide: "slide3".into()
        }),
        "{fx:?}"
    );
    let next = object_id(c, 0, "Next");
    let fx = p.handle(&Input::Click { object: next });
    assert!(
        fx.contains(&Effect::SlideEntered {
            slide: "slide4".into()
        }),
        "{fx:?}"
    );
    let fx = p.handle(&Input::Click {
        object: button("slide4"),
    });
    assert!(
        fx.contains(&Effect::SlideEntered {
            slide: "slide5".into()
        }),
        "{fx:?}"
    );
}

fn errors(c: &Course) -> Vec<coursecraft_course::Issue> {
    c.validate()
        .into_iter()
        .filter(|i| i.severity == coursecraft_course::Severity::Error)
        .collect()
}

#[test]
fn m76_master_trigger_naming_a_copied_object_is_copied_per_slide() {
    // The master hides the Next Scene button on its start: the button goes to each
    // slide, so the trigger that names it goes with it.
    let hide = r#"<trig type="user"><data event="OnStart" action="changeShapeState"><shape setStateG="nextscene" setStateName="Hidden" /></data></trig>"#;
    let c = import_story(&build(1, hide, NEXT_SCENE, &[2, 1], ""), "T")
        .unwrap()
        .course;
    let m = &c.masters[0];
    assert!(
        m.triggers
            .iter()
            .all(|t| !matches!(t.action, Action::ChangeState { .. })),
        "{:?}",
        m.triggers
    );
    for s in c.scenes.iter().flat_map(|s| s.slides.iter()) {
        let button = s.objects.iter().find(|o| o.name == "Next Scene").unwrap();
        let hides = s
            .triggers
            .iter()
            .filter(
                |t| matches!(&t.action, Action::ChangeState { object, .. } if *object == button.id),
            )
            .count();
        assert_eq!(hides, 1, "{}: {:?}", s.id, s.triggers);
    }
    assert!(errors(&c).is_empty(), "{:#?}", errors(&c));
}

#[test]
fn m76_copies_over_the_budget_stay_on_the_master_and_are_reported() {
    // One button, its owner and its trigger cost 3 on each of 5 slides: 15 > 10.
    let limits = Limits {
        max_master_copies: 10,
        ..Limits::default()
    };
    let bytes = build(1, "", NEXT_SCENE, &[2, 2, 1], "");
    let imported = import_story_with_limits(&bytes, "T", limits).unwrap();
    let c = &imported.course;
    assert!(
        c.masters[0].objects.iter().any(|o| o.name == "Next Scene"),
        "the button stays on the master"
    );
    for s in c.scenes.iter().flat_map(|s| s.slides.iter()) {
        assert!(s.objects.is_empty(), "no copies on {}", s.id);
        assert!(
            s.triggers
                .iter()
                .all(|t| !matches!(t.when, Event::Click { .. })),
            "no copied triggers on {}",
            s.id
        );
    }
    assert!(
        imported
            .report
            .notes
            .iter()
            .any(|n| n.detail.contains("too many slides")),
        "{:?}",
        imported.report.notes
    );
    assert!(errors(c).is_empty(), "{:#?}", errors(c));
    // Under the budget the same project copies the button onto each slide.
    let c = import_story(&bytes, "T").unwrap().course;
    assert!(
        c.scenes[0].slides[0]
            .objects
            .iter()
            .any(|o| o.name == "Next Scene")
    );
}

#[test]
fn m76_a_slide_at_the_object_limit_gets_no_copies() {
    // The layout reads its 3 buttons; each slide's own 3 shapes fill it up.
    let limits = Limits {
        max_objects: 3,
        ..Limits::default()
    };
    let shapes = (1..=3)
        .map(|i| {
            format!(r#"<oval g="own{i}" name="Own {i}"><loc l="0" t="0" r="10" b="10" /></oval>"#)
        })
        .collect::<String>();
    let bytes = build(1, "", NEXT_SCENE, &[2, 1], &shapes);
    let imported = import_story_with_limits(&bytes, "T", limits).unwrap();
    let c = &imported.course;
    for s in c.scenes.iter().flat_map(|s| s.slides.iter()) {
        assert!(s.objects.len() <= 3, "{}: {}", s.id, s.objects.len());
        assert!(s.objects.iter().all(|o| o.name != "Next Scene"));
        assert!(
            s.triggers
                .iter()
                .all(|t| !matches!(t.when, Event::Click { .. })),
            "no trigger names the missing copy on {}",
            s.id
        );
    }
    assert!(
        imported
            .report
            .notes
            .iter()
            .any(|n| n.detail.contains("object limit")),
        "{:?}",
        imported.report.notes
    );
    assert!(errors(c).is_empty(), "{:#?}", errors(c));
}

#[test]
fn m76_scene_relative_button_with_state_icons_moves_whole() {
    // A Next Scene button whose states draw an icon: the button, the icon and their
    // interactive group all go to each slide, so nothing is left dangling on the master.
    let icon = |fill: &str| {
        format!(
            r#"<oval name="Icon"><loc l="40" t="10" r="70" b="30" /><bG><solidFill><clr><srgbClr val="{fill}" /></clr></solidFill></bG></oval>"#
        )
    };
    let copy = |fill: &str| {
        format!(
            r#"<oval><loc l="0" t="0" r="80" b="40" /><bG><solidFill><clr><srgbClr val="{fill}" /></clr></solidFill></bG></oval>"#
        )
    };
    let button = format!(
        r#"<oval g="nextscene" name="Next Scene"><loc l="600" t="600" r="680" b="640" /><trigLst><trig type="user"><data event="OnClick" action="jumpToScene" actSubType="next" /><condLst /></trig></trigLst><stateLst><state name="Normal"><shapeLst>{n}{ni}</shapeLst></state><state name="Hover"><shapeLst>{h}{hi}</shapeLst></state></stateLst></oval>"#,
        n = copy("FFFFFF"),
        ni = icon("4D4D4D"),
        h = copy("4D4D4D"),
        hi = icon("FFFFFF"),
    );
    let c = import_story(&build(1, "", &button, &[2, 1], ""), "T")
        .unwrap()
        .course;
    let m = &c.masters[0];
    assert!(
        m.objects
            .iter()
            .all(|o| o.name != "Next Scene" && o.name != "Icon"),
        "button and icon leave the master: {:?}",
        m.objects.iter().map(|o| &o.name).collect::<Vec<_>>()
    );
    for o in &m.objects {
        if let Some(g) = &o.group {
            assert!(m.groups.iter().any(|x| &x.id == g), "{} dangles", o.id);
        }
    }
    for s in c.scenes.iter().flat_map(|s| s.slides.iter()) {
        let button = s.objects.iter().find(|o| o.name == "Next Scene").unwrap();
        let icon = s.objects.iter().find(|o| o.name == "Icon").unwrap();
        let group = button.group.as_deref().expect("grouped");
        assert_eq!(icon.group.as_deref(), Some(group), "{}", s.id);
        assert!(s.groups.iter().any(|g| g.id == group), "{}", s.id);
    }
    assert!(errors(&c).is_empty(), "{:#?}", errors(&c));
    let play = c.for_play();
    assert!(Player::new(&play).is_ok());
}
