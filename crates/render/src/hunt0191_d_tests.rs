//! Break-it hunt M108 Area D: render/export parity checks.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::Arc;

use coursecraft_course::{Course, FontStyle};
use coursecraft_logic::{Input, Player};

use crate::font::{SystemFontData, SystemFontProvider};
use crate::offscreen::OffscreenRenderer;
use crate::{
    MediaFetch, MediaSource, RenderMode, RenderOptions, render_slide_rgba,
    render_slide_rgba_with_provider,
};

struct NoMedia;
impl MediaSource for NoMedia {
    fn get(&self, _src: &str) -> MediaFetch {
        MediaFetch::Missing
    }
}

/// An installed Liberation Sans face, not embedded in the course.
struct LiberationSans;
impl SystemFontProvider for LiberationSans {
    fn load_face(&self, family: &str, _style: FontStyle) -> Option<(FontStyle, SystemFontData)> {
        family.eq_ignore_ascii_case("liberation sans").then(|| {
            (
                FontStyle::Regular,
                SystemFontData {
                    bytes: Arc::from(
                        &include_bytes!("../../open-fonts/fonts/liberation-sans/regular.ttf")[..],
                    ),
                    face_index: 0,
                },
            )
        })
    }
    fn weights(&self, family: &str, italic: bool) -> Vec<u16> {
        if family.eq_ignore_ascii_case("liberation sans") && !italic {
            vec![400]
        } else {
            Vec::new()
        }
    }
}

/// MP4/PDF/Word export rasterise through `OffscreenRenderer::new()` /
/// `render_slide_rgba` with no installed-font provider, so a course using a font
/// installed on the author's machine is exported in Inter while the editor and
/// `render`/`snapshot-player` show the installed face. The 0.19.0 Go Noto → Noto
/// Sans alias has the same gap.
#[test]
#[ignore = "M108 Part B b6: break-it hunt finding D4"]
fn hunt0191_d_export_renderer_ignores_installed_font_while_render_uses_it() {
    let course = Course::from_json(
        r##"{
          "schema_version": 1, "id": "c", "title": "C",
          "slide_size": { "w": 640, "h": 360 },
          "scenes": [{ "id": "sc", "title": "S", "slides": [{
            "id": "s1", "title": "S1", "duration_ms": 1000, "background": "#FFFFFF",
            "objects": [{
              "id": "t1",
              "kind": { "type": "text", "text": "MWMWMW mmmm",
                "style": { "font": "Liberation Sans", "size": 48.0, "color": "#000000" } },
              "frame": { "x": 20.0, "y": 60.0, "w": 600.0, "h": 120.0 }
            }]
          }] }]
        }"##,
    )
    .expect("course");

    let provider: Arc<dyn SystemFontProvider> = Arc::new(LiberationSans);
    let editor = render_slide_rgba_with_provider(
        &course,
        "s1",
        &RenderOptions {
            width: 640,
            mode: RenderMode::Player,
            ..Default::default()
        },
        &NoMedia,
        Some(provider),
    )
    .expect("editor/render still");

    let mut player = Player::new(&course).expect("player");
    player.handle(&Input::Start);
    let mut renderer = OffscreenRenderer::new();
    let exported = renderer
        .render_player(&player, 640, &[], &NoMedia, Some(0.0))
        .expect("export still")
        .clone();

    assert_eq!(editor.width, exported.width);
    assert_eq!(editor.height, exported.height);
    assert!(
        editor.pixels == exported.pixels,
        "the export renderer draws the installed Liberation Sans face as Inter"
    );
}

/// A 2×10 SVG: the top fifth red, the rest blue.
struct BandSvg;
impl MediaSource for BandSvg {
    fn get(&self, src: &str) -> MediaFetch {
        if src == "bands.svg" {
            MediaFetch::Ready(Arc::from(
                &br##"<svg xmlns="http://www.w3.org/2000/svg" width="2" height="10"><rect width="2" height="2" fill="#FF0000"/><rect y="2" width="2" height="8" fill="#0000FF"/></svg>"##[..],
            ))
        } else {
            MediaFetch::Missing
        }
    }
}

/// `stretch` must make a picture fill its frame ignoring its proportions. In a
/// designer frame `paint_framed_image` passes `cover = true` to
/// `paint_picture_contours` regardless of `crop`, so `stretch` has no effect:
/// the tall picture is centre-cropped to the frame opening and its red top band
/// is cut away instead of being squeezed into the opening.
#[test]
#[ignore = "M108 Part B b6: break-it hunt finding D5"]
fn hunt0191_d_stretched_picture_in_designer_frame_is_cover_cropped() {
    let course = Course::from_json(
        r##"{
          "schema_version": 1, "id": "c", "title": "C",
          "slide_size": { "w": 640, "h": 360 },
          "scenes": [{ "id": "sc", "title": "S", "slides": [{
            "id": "s1", "title": "S1", "duration_ms": 1000, "background": "#FFFFFF",
            "objects": [{
              "id": "img1", "stretch": true,
              "kind": { "type": "image", "src": "bands.svg", "alt": "bands",
                        "frame": { "kind": "instant_photo" } },
              "frame": { "x": 60.0, "y": 60.0, "w": 520.0, "h": 220.0 }
            }]
          }] }]
        }"##,
    )
    .expect("course");
    let img = render_slide_rgba(
        &course,
        "s1",
        &RenderOptions {
            width: 640,
            mode: RenderMode::Authoring,
            ..Default::default()
        },
        &BandSvg,
    )
    .expect("render");
    let red = img
        .pixels
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|p| p[0] > 200 && p[1] < 60 && p[2] < 60)
        .count();
    assert!(
        red > 200,
        "a stretched framed picture must show the whole source squeezed into the opening; \
         its red top band was cropped away (red pixels: {red})"
    );
}

/// A machine with Noto Sans installed and no Go Noto family. Canvas text in
/// `Go Noto Current` draws through the 0.19.0 alias with Noto Sans, but the
/// registered-family lookup the font picker previews rows with
/// (`slide_font_weighted_loaded`) has no alias and returns `None`, so the
/// picker previews the family in Inter (or as missing) while the canvas draws
/// Noto Sans.
#[test]
#[ignore = "M108 Part B b6: break-it hunt finding D8"]
fn hunt0191_d_font_picker_preview_misses_the_go_noto_alias() {
    struct NotoSansInstalled;
    impl SystemFontProvider for NotoSansInstalled {
        fn load_face(
            &self,
            family: &str,
            _style: FontStyle,
        ) -> Option<(FontStyle, SystemFontData)> {
            self.load_face_weighted(family, 400, false)
                .map(|(_, _, data)| (FontStyle::Regular, data))
        }
        fn load_face_weighted(
            &self,
            family: &str,
            weight: u16,
            _italic: bool,
        ) -> Option<(u16, bool, SystemFontData)> {
            if !family.eq_ignore_ascii_case("noto sans") {
                return None;
            }
            let w = if weight >= 600 { 700 } else { 400 };
            Some((
                w,
                false,
                SystemFontData {
                    bytes: Arc::from(
                        &include_bytes!("../../open-fonts/fonts/liberation-sans/regular.ttf")[..],
                    ),
                    face_index: 0,
                },
            ))
        }
        fn weights(&self, family: &str, italic: bool) -> Vec<u16> {
            if family.eq_ignore_ascii_case("noto sans") && !italic {
                vec![400, 700]
            } else {
                Vec::new()
            }
        }
    }
    let ctx = egui::Context::default();
    crate::font::install_fonts(&ctx);
    crate::font::set_system_font_provider(&ctx, Some(Arc::new(NotoSansInstalled)));
    let (canvas, _) =
        crate::font::slide_font_styled(&ctx, Some("Go Noto Current"), 400, false, 20.0);
    assert!(
        format!("{:?}", canvas.family).contains("noto sans"),
        "canvas uses the alias: {:?}",
        canvas.family
    );
    let picker =
        crate::font::slide_font_weighted_loaded(&ctx, Some("Go Noto Current"), 400, false, 20.0);
    assert!(
        picker.is_some(),
        "font picker preview has no face for Go Noto Current and falls back to Inter"
    );
}
