use super::*;

fn same(name: &str) -> Option<&'static str> {
    match find(name) {
        Match::Same(f) => Some(f.name),
        _ => None,
    }
}

fn stand_in(name: &str) -> Option<&'static str> {
    match find(name) {
        Match::StandIn(f) => Some(f.name),
        _ => None,
    }
}

#[test]
fn exact_family_matches_ignoring_case_and_spaces() {
    assert_eq!(same("source sans 3"), Some("Source Sans 3"));
    assert_eq!(same("SourceSans3"), Some("Source Sans 3"));
    assert_eq!(same("  LATO "), Some("Lato"));
    assert_eq!(same("Liberation_Sans"), Some("Liberation Sans"));
    assert_eq!(same("liberation-mono"), Some("Liberation Mono"));
}

#[test]
fn weight_word_falls_back_to_base_family() {
    assert_eq!(same("Lato Light"), Some("Lato"));
    assert_eq!(same("Montserrat ExtraBold"), Some("Montserrat"));
    assert_eq!(stand_in("Arial Black"), Some("Liberation Sans"));
    assert!(matches!(find("Open Sans SemiBold"), Match::None));
}

#[test]
fn stand_in_table() {
    assert_eq!(stand_in("Calibri"), Some("Carlito"));
    assert_eq!(stand_in("Century Gothic"), Some("Montserrat"));
    assert_eq!(stand_in("Arial"), Some("Liberation Sans"));
    assert_eq!(stand_in("helvetica neue"), Some("Liberation Sans"));
    assert_eq!(stand_in("Times New Roman"), Some("Liberation Serif"));
    assert_eq!(stand_in("Courier New"), Some("Liberation Mono"));
    assert_eq!(stand_in("Georgia"), Some("Gelasio"));
    assert_eq!(stand_in("Myriad Pro"), Some("Source Sans 3"));
    assert_eq!(stand_in("Source Sans Pro"), Some("Source Sans 3"));
    assert_eq!(stand_in("Palatino Linotype"), Some("Merriweather"));
    assert_eq!(stand_in("Arial Rounded MT Bold"), Some("Nunito"));
    assert_eq!(stand_in("Gill Sans"), Some("Lato"));
    // Open Sans is not shipped; its rows stand in with Source Sans 3.
    for name in [
        "Segoe UI",
        "Tahoma",
        "Verdana",
        "Trebuchet MS",
        "Articulate",
    ] {
        assert_eq!(stand_in(name), Some("Source Sans 3"), "{name}");
    }
}

#[test]
fn stand_ins_point_at_shipped_families() {
    for (name, slug) in table::STAND_INS {
        assert!(
            families().iter().any(|f| f.slug == *slug),
            "{name} -> {slug}"
        );
    }
}

#[test]
fn every_family_has_four_distinct_faces() {
    assert_eq!(families().len(), 12);
    for family in families() {
        assert_eq!(family.faces.len(), 4, "{}", family.name);
        for style in coursecraft_course::FontStyle::ALL {
            assert_eq!(
                family.faces.iter().filter(|f| f.style == *style).count(),
                1,
                "{} {style:?}",
                family.name
            );
        }
        for face in family.faces {
            assert!(in_folder(face.file, family.slug), "{}", face.file);
        }
    }
}

#[test]
fn inter_and_open_sans_are_never_matched() {
    for name in [
        "Inter",
        "inter",
        "Open Sans",
        "OpenSans",
        "open-sans",
        "Inter Bold",
    ] {
        assert!(matches!(find(name), Match::None), "{name}");
    }
}

#[test]
fn unknown_family_has_no_match() {
    for name in [
        "",
        "   ",
        "Comic Neue Thing",
        "Wingdings",
        &"x".repeat(100_000),
    ] {
        assert!(matches!(find(name), Match::None));
    }
}

#[cfg(feature = "bundled")]
#[test]
fn every_face_is_static_truetype_with_its_licence() {
    use skrifa::MetadataProvider as _;
    const { assert!(BYTES_AVAILABLE) };
    for family in families() {
        let licence = licence_text(family).unwrap_or_default();
        assert!(
            licence.contains("SIL OPEN FONT LICENSE Version 1.1"),
            "{}",
            family.name
        );
        for face in family.faces {
            let Some(bytes) = face_bytes(family, face) else {
                panic!("no bytes for {}", face.file);
            };
            assert!(
                bytes.starts_with(&[0, 1, 0, 0]) || bytes.starts_with(b"true"),
                "{} is not TrueType",
                face.file
            );
            let Ok(font) = skrifa::FontRef::new(bytes) else {
                panic!("{} does not parse", face.file);
            };
            assert!(font.axes().is_empty(), "{} is variable", face.file);
        }
    }
}

#[cfg(not(feature = "bundled"))]
#[test]
fn without_bundled_no_bytes() {
    const { assert!(!BYTES_AVAILABLE) };
    for family in families() {
        assert!(licence_text(family).is_none());
        for face in family.faces {
            assert!(face_bytes(family, face).is_none());
        }
    }
}

#[test]
fn font_folder_match_is_exact() {
    assert!(in_folder("liberation-sans/bold.ttf", "liberation-sans"));
    assert!(!in_folder("liberation-sans/bold.ttf", "liberation"));
    assert!(!in_folder("liberation-sans/bold.ttf", "liberation-san"));
    assert!(!in_folder("lato", "lato"));
}

#[cfg(feature = "bundled")]
#[test]
fn face_of_another_family_gives_no_bytes() {
    let fams = families();
    let (Some(sans), Some(lato)) = (
        fams.iter().find(|f| f.slug == "liberation-sans"),
        fams.iter().find(|f| f.slug == "lato"),
    ) else {
        panic!("families missing");
    };
    assert!(face_bytes(lato, &sans.faces[0]).is_none());
    assert!(face_bytes(sans, &sans.faces[0]).is_some());
}

// ---- attach -------------------------------------------------------------------

const HELLO: &str = include_str!("../../../examples/hello-course/course.json");

/// The hello course, its theme font set to the first name and each further name used
/// by a text style, in order.
#[allow(clippy::unwrap_used)]
fn course_using(names: &[&str]) -> coursecraft_course::Course {
    let mut c = coursecraft_course::Course::from_json(HELLO).unwrap();
    c.theme.heading_font = None;
    c.theme.font = names.first().copied().unwrap_or("Inter").to_string();
    for (i, name) in names.iter().enumerate().skip(1) {
        c.text_styles.push(coursecraft_course::NamedTextStyle {
            id: format!("s{i}"),
            name: format!("Style {i}"),
            style: coursecraft_course::TextStyle {
                font: (*name).to_string(),
                ..coursecraft_course::TextStyle::default()
            },
            paragraphs: None,
        });
    }
    c
}

fn nothing_installed(_: &str) -> bool {
    false
}

#[cfg(feature = "bundled")]
#[test]
fn attach_adds_stand_in_under_the_author_name() {
    let mut course = course_using(&["Century Gothic"]);
    let mut media = Vec::new();
    let added = attach(&mut course, &mut media, &nothing_installed);
    assert_eq!(
        added.stand_ins,
        vec![StandIn {
            family: "Century Gothic".into(),
            open_family: "Montserrat",
        }]
    );
    assert!(added.same.is_empty() && added.without.is_empty() && added.no_room.is_empty());
    assert_eq!(course.fonts.len(), 4);
    for face in &course.fonts {
        assert_eq!(face.family, "Century Gothic");
        assert_eq!(face.weight, None);
        assert!(
            face.src.starts_with("fonts/century-gothic/"),
            "{}",
            face.src
        );
        assert!(media.iter().any(|(p, _)| *p == face.src), "{}", face.src);
    }
    assert_eq!(media.len(), 5);
    assert!(
        media
            .iter()
            .all(|(p, _)| p.starts_with("fonts/century-gothic/"))
    );
    let licence = media
        .iter()
        .find(|(p, _)| p == "fonts/century-gothic/OFL.txt")
        .map(|(_, b)| String::from_utf8_lossy(b).into_owned())
        .unwrap_or_default();
    assert!(licence.contains("SIL OPEN FONT LICENSE Version 1.1"));
    let errors: Vec<_> = course
        .validate()
        .into_iter()
        .filter(|i| i.severity == coursecraft_course::Severity::Error)
        .collect();
    assert!(errors.is_empty(), "{errors:?}");
    assert_eq!(
        added.summary_text(),
        "Fonts: Century Gothic stands in as Montserrat (open-licence fonts, added under the names the file uses)."
    );
}

#[test]
fn attach_skips_installed_inter_open_sans_and_course_families() {
    let mut course = course_using(&[
        "Inter",
        "Open Sans",
        "Calibri",
        "Lato",
        "Open Sans SemiBold",
    ]);
    course.fonts.push(coursecraft_course::FontFace {
        family: "lato".into(),
        style: coursecraft_course::FontStyle::Regular,
        weight: None,
        src: "fonts/lato.ttf".into(),
        fallback: false,
    });
    let fonts_before = course.fonts.clone();
    let mut media = vec![("fonts/lato.ttf".to_string(), b"x".to_vec())];
    let added = attach(&mut course, &mut media, &|name: &str| name == "Calibri");
    assert!(added.is_empty(), "{added:?}");
    assert_eq!(added.summary_text(), "");
    assert_eq!(course.fonts, fonts_before);
    assert_eq!(media.len(), 1);
}

#[cfg(feature = "bundled")]
#[test]
fn attach_stops_when_the_course_is_full() {
    let names = [
        "Calibri",
        "Arial",
        "Times New Roman",
        "Courier New",
        "Georgia",
        "Century Gothic",
        "Myriad Pro",
        "Cambria",
        "Franklin Gothic",
        "Gill Sans",
        "Segoe UI",
    ];
    let mut course = course_using(&names);
    // Leave room for exactly 40 faces, whatever the course-wide limit is.
    let filler = coursecraft_course::MAX_FONT_FACES - 40;
    for i in 0..filler {
        course.fonts.push(coursecraft_course::FontFace {
            family: format!("Filler {i}"),
            style: coursecraft_course::FontStyle::Regular,
            weight: None,
            src: format!("fonts/filler/{i}.ttf"),
            fallback: false,
        });
    }
    let mut media = Vec::new();
    let added = attach(&mut course, &mut media, &nothing_installed);
    assert_eq!(course.fonts.len(), coursecraft_course::MAX_FONT_FACES);
    assert_eq!(added.stand_ins.len(), 10);
    assert_eq!(added.no_room, vec!["Segoe UI".to_string()]);
    assert_eq!(media.len(), 50);
    assert!(added.summary_text().contains(&format!(
        "No room for more fonts ({} faces): Segoe UI.",
        coursecraft_course::MAX_FONT_FACES
    )));
    let errors: Vec<_> = course
        .validate()
        .into_iter()
        .filter(|i| i.severity == coursecraft_course::Severity::Error)
        .collect();
    assert!(errors.is_empty(), "{errors:?}");
}

#[cfg(not(feature = "bundled"))]
#[test]
fn without_bundled_reports_not_in_this_build() {
    let mut course = course_using(&["Calibri", "Century Gothic", "Brush Script MT"]);
    let mut media = Vec::new();
    let added = attach(&mut course, &mut media, &nothing_installed);
    assert!(media.is_empty());
    assert!(course.fonts.is_empty());
    assert_eq!(
        added.not_in_this_build,
        vec![
            StandIn {
                family: "Calibri".into(),
                open_family: "Carlito",
            },
            StandIn {
                family: "Century Gothic".into(),
                open_family: "Montserrat",
            },
        ]
    );
    assert_eq!(added.without, vec!["Brush Script MT".to_string()]);
    assert_eq!(
        added.summary_text(),
        "No open font stands in for: Brush Script MT (shown as Inter).\n\
         The browser build has no open fonts: Calibri, Century Gothic are shown as Inter. \
         Import in the desktop app or the command line to add them."
    );
}

#[cfg(feature = "bundled")]
#[test]
fn weight_word_family_is_added_under_its_base_name() {
    let mut course = course_using(&["Lato Light", "Lato", "Arial Black"]);
    // A file already at the folder Lato would use: the faces go beside it, in a new one.
    let mut media = vec![("fonts/lato/notes.txt".to_string(), b"x".to_vec())];
    let added = attach(&mut course, &mut media, &nothing_installed);
    assert_eq!(added.same, vec!["Lato".to_string()]);
    assert_eq!(
        added.stand_ins,
        vec![StandIn {
            family: "Arial".into(),
            open_family: "Liberation Sans",
        }]
    );
    assert_eq!(course.fonts.len(), 8);
    assert!(
        course
            .fonts
            .iter()
            .filter(|f| f.family == "Lato")
            .all(|f| f.src.starts_with("fonts/lato-2/"))
    );
    assert!(media.iter().any(|(p, _)| p == "fonts/lato-2/OFL.txt"));
    assert!(media.iter().any(|(p, _)| p == "fonts/arial/OFL.txt"));
    assert!(
        added.summary_text().starts_with(
            "Open-licence fonts added: Lato.\nFonts: Arial stands in as Liberation Sans"
        )
    );
}
