//! M110 Part B review (R7) tests for stricter `.cctheme` pack files and ordinary drawing-program SVGs.

use coursecraft_course::{Course, PACK_FORMAT_VERSION, PackDescription, Severity};
use coursecraft_format::{ThemePack, check_theme_pack, read_theme_pack, write_theme_pack};
use serde_json::json;

fn pack_with_svg(svg_name: &str, svg: &[u8]) -> ThemePack {
    let course = Course::from_json(
        &json!({
            "schema_version": 1,
            "id": "svg-pack",
            "title": "SVG Pack",
            "scenes": [],
            "masters": [
                {
                    "id": "m1",
                    "title": "Master",
                    "objects": [
                        {
                            "id": "svg1",
                            "kind": { "type": "image", "src": svg_name, "alt": "Vector" },
                            "frame": { "x": 0, "y": 0, "w": 100, "h": 100 }
                        }
                    ]
                }
            ]
        })
        .to_string(),
    )
    .expect("course");
    ThemePack {
        description: PackDescription {
            format_version: PACK_FORMAT_VERSION,
            id: "pack-svg-r7".to_owned(),
            name: "SVG Pack".to_owned(),
            author: "Tester".to_owned(),
            description: String::new(),
            licence: "CC0".to_owned(),
            credits: Vec::new(),
            variants: Vec::new(),
            made_with: "0.20.0".to_owned(),
        },
        course,
        media: vec![(svg_name.to_owned(), svg.to_vec())],
    }
}

#[test]
fn m110_r7_ordinary_drawing_program_svgs_open_cleanly() {
    // Gradients, clip paths, embedded PNG data URI, stylesheet, fonts named in CSS,
    // plain SVG 1.1 DOCTYPE, and Illustrator/Figma-style names like `hero-image(1)`.
    let svg = br##"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE svg PUBLIC "-//W3C//DTD SVG 1.1//EN" "http://www.w3.org/Graphics/SVG/1.1/DTD/svg11.dtd">
<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" viewBox="0 0 200 100">
  <defs>
    <style>
      @font-face {
        font-family: 'CustomFace';
        src: local('CustomFace'), url('data:font/woff2;base64,d09GMgABAAAAAA==') format('woff2');
      }
      .panel { fill: url(#grad-bg); font-family: 'CustomFace', 'Inter', sans-serif; }
      .chip { clip-path: url("#clip-box"); transform: translate(4px, 2px); }
    </style>
    <linearGradient id="grad-bg" x1="0" y1="0" x2="1" y2="1">
      <stop offset="0%" stop-color="#1E3A5F"/>
      <stop offset="100%" stop-color="#3B82F6"/>
    </linearGradient>
    <clipPath id="clip-box">
      <rect width="180" height="80" rx="8"/>
    </clipPath>
  </defs>
  <g id="hero-image(1)" data-name="bg-image(dark)" aria-label="my_src(2)" class="chip">
    <rect class="panel" width="200" height="100"/>
    <image xlink:href="data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==" x="10" y="10" width="20" height="20"/>
    <use href="#badge"/>
    <text x="40" y="55" style="font-family: 'Lato', sans-serif; fill: #FFFFFF;">Hello</text>
  </g>
</svg>"##;

    let pack = pack_with_svg("art/diagram.svg", svg);
    let issues: Vec<_> = check_theme_pack(&pack)
        .into_iter()
        .filter(|i| i.severity == Severity::Error)
        .collect();
    assert!(
        issues.is_empty(),
        "ordinary drawing-program SVG must pass check_theme_pack: {issues:?}"
    );
    let bytes = write_theme_pack(&pack).expect("write_theme_pack");
    let back = read_theme_pack(&bytes).expect("read_theme_pack");
    assert_eq!(back.media.len(), 1);
}

#[test]
fn m110_r7_css_fetch_functions_still_refused_with_word_boundaries() {
    for (label, svg) in [
        (
            "css image()",
            r#"<svg xmlns="http://www.w3.org/2000/svg"><style>rect{fill:image("https://example.com/a.png")}</style><rect/></svg>"#,
        ),
        (
            "css image-set()",
            r#"<svg xmlns="http://www.w3.org/2000/svg"><style>rect{background-image:image-set(url("https://example.com/a.png") 1x)}</style><rect/></svg>"#,
        ),
        (
            "prefixed css image-set() with a quoted address",
            r#"<svg xmlns="http://www.w3.org/2000/svg"><style>rect{background-image:-webkit-image-set("https://example.com/a.png" 1x)}</style><rect/></svg>"#,
        ),
        (
            "prefixed css cross-fade() with a quoted address",
            r#"<svg xmlns="http://www.w3.org/2000/svg"><rect style='background-image:-webkit-cross-fade("https://example.com/a.png", "https://example.com/b.png", 50%)'/></svg>"#,
        ),
        (
            "css src()",
            r#"<svg xmlns="http://www.w3.org/2000/svg"><style>@font-face{font-family:x;src:src("https://example.com/f.woff2")}</style><rect/></svg>"#,
        ),
        (
            "css url()",
            r#"<svg xmlns="http://www.w3.org/2000/svg"><rect style="fill:url(https://example.com/p.svg#g)"/></svg>"#,
        ),
    ] {
        let pack = pack_with_svg("art/bad.svg", svg.as_bytes());
        let errors: Vec<_> = check_theme_pack(&pack)
            .into_iter()
            .filter(|i| i.severity == Severity::Error)
            .collect();
        assert!(
            !errors.is_empty(),
            "{label} must still be refused by check_theme_pack"
        );
    }
}
