//! Packages published from Articulate Storyline. Their player is not kept: the pictures, sound
//! and video under `story_content/` become media, and one slide says to import the original
//! `.story` project instead.

use craft_sniff::Family;
use serde_json::Value;

use crate::build::Ctx;
use crate::package::Package;
use crate::report::Note;
use crate::slides;

/// Most media files kept from one package.
const MAX_MEDIA: usize = 300;

/// Whether `pkg` was published from Storyline: an entry under `story_content/` and either a
/// script under `html5/lib/scripts/` or a `story.html` at the root.
pub(crate) fn is_storyline_output(pkg: &Package) -> bool {
    let mut content = false;
    let mut player = false;
    for name in pkg.paths() {
        let lower = name.to_ascii_lowercase();
        content |= lower.starts_with("story_content/");
        player |= lower == "story.html"
            || lower.starts_with("html5/lib/scripts/")
            || lower.contains("/html5/lib/scripts/");
        if content && player {
            return true;
        }
    }
    false
}

/// The one slide of a Storyline package. Pictures, sound and video under `story_content/`
/// (found by their bytes, at most 300) are kept as media; scripts, styles, HTML, fonts, JSON
/// and XML are not.
pub(crate) fn storyline_slides(cx: &mut Ctx<'_>, title: &str) -> Vec<Value> {
    let (mut pictures, mut audio, mut video, mut over) = (0usize, 0usize, 0usize, 0usize);
    let pkg = cx.pkg;
    for name in pkg.paths() {
        if !name.to_ascii_lowercase().starts_with("story_content/") {
            continue;
        }
        let Some(bytes) = pkg.get(name) else { continue };
        let Some(kind) = craft_sniff::identify(bytes) else {
            continue;
        };
        let family = kind.family();
        if !matches!(family, Family::Image | Family::Audio | Family::Video) {
            continue;
        }
        if pictures + audio + video >= MAX_MEDIA || cx.keep_media(name, bytes).is_none() {
            over += 1;
            continue;
        }
        match family {
            Family::Image => pictures += 1,
            Family::Audio => audio += 1,
            _ => video += 1,
        }
    }
    let kept = pictures + audio + video;
    let mut detail =
        format!("Storyline package: {kept} media files were kept; the player was not imported.");
    if over > 0 {
        detail.push_str(&format!(
            " {over} more were left out (at most {MAX_MEDIA} are kept)."
        ));
    }
    detail.push_str(" Import the original .story project to keep the course.");
    cx.notes.push(Note {
        slide: Some(cx.slides_made + 1),
        detail,
    });
    let message = format!(
        "This package was published from Storyline, and its player cannot be imported. \
         To keep this course, import the original .story project (File > Open accepts .story). \
         The media library now holds {pictures} pictures, {audio} audio files and {video} video files from the package."
    );
    vec![slides::message_slide(cx.size, title, &message)]
}

#[cfg(test)]
mod tests {
    use crate::import_scorm;
    use crate::tests::{assert_valid, manifest_with, zip};
    use coursecraft_course::ObjectKind;

    const MP4: &[u8] = b"\x00\x00\x00\x18ftypisom\x00\x00\x02\x00isomiso2";

    fn png() -> Vec<u8> {
        let mut v = b"\x89PNG\r\n\x1a\n".to_vec();
        v.extend_from_slice(&[0, 0, 0, 13]);
        v.extend_from_slice(b"IHDR");
        v.extend_from_slice(&[0u8; 32]);
        v
    }

    fn files<'a>(extra: &[(&'a str, &'a [u8])], m: &'a str) -> Vec<(&'a str, &'a [u8])> {
        let mut v: Vec<(&str, &[u8])> = vec![
            ("imsmanifest.xml", m.as_bytes()),
            (
                "story.html",
                b"<html><script src=\"html5/lib/scripts/bootstrapper.min.js\"></script></html>",
            ),
            ("html5/lib/scripts/bootstrapper.min.js", b"var a=1;"),
            ("story_content/user.js", b"var b=2;"),
            ("lms/scormdriver.js", b"var c=3;"),
        ];
        v.extend_from_slice(extra);
        v
    }

    #[test]
    fn storyline_package_keeps_media_and_says_to_import_the_story_file() {
        let m = manifest_with(
            r#"<item identifier="a" identifierref="r"><title>Storyline</title></item>"#,
            r#"<resource identifier="r" type="webcontent" href="story.html"/>"#,
        );
        let logo = png();
        let all = files(
            &[
                ("story_content/intro.mp4", MP4),
                ("story_content/logo.png", &logo),
            ],
            &m,
        );
        let imported = import_scorm(&zip(&all), "File").unwrap();
        let mut keys: Vec<&str> = imported.media.iter().map(|(k, _)| k.as_str()).collect();
        keys.sort_unstable();
        assert_eq!(keys, ["story_content/intro.mp4", "story_content/logo.png"]);
        assert_eq!(imported.course.slides().count(), 1);
        let slide = &imported.course.scenes[0].slides[0];
        assert!(
            slide
                .objects
                .iter()
                .all(|o| !matches!(o.kind, ObjectKind::Web { .. }))
        );
        assert!(slide.objects.iter().any(|o| matches!(
            &o.kind, ObjectKind::Text { text, .. } if text.contains(".story")
        )));
        let notes: Vec<_> = imported
            .report
            .notes
            .iter()
            .filter(|n| n.detail.contains(".story"))
            .collect();
        assert_eq!(notes.len(), 1, "{:?}", imported.report.notes);
        assert_valid(&imported.course);
    }

    #[test]
    fn later_items_of_a_storyline_package_add_nothing() {
        let m = manifest_with(
            r#"<item identifier="a" identifierref="r"><title>One</title></item>
               <item identifier="b" identifierref="r2"><title>Two</title></item>"#,
            r#"<resource identifier="r" type="webcontent" href="story.html"/>
               <resource identifier="r2" type="webcontent" href="two.html"/>"#,
        );
        let logo = png();
        let all = files(
            &[
                ("two.html", b"<p>two</p>"),
                ("story_content/logo.png", &logo),
            ],
            &m,
        );
        let imported = import_scorm(&zip(&all), "File").unwrap();
        assert_eq!(imported.course.slides().count(), 1);
        assert_eq!(
            imported
                .report
                .notes
                .iter()
                .filter(|n| n.detail.contains(".story"))
                .count(),
            1
        );
    }

    #[test]
    fn media_over_the_cap_is_counted_not_kept() {
        let m = manifest_with(
            r#"<item identifier="a" identifierref="r"><title>S</title></item>"#,
            r#"<resource identifier="r" type="webcontent" href="story.html"/>"#,
        );
        let pic = png();
        let names: Vec<String> = (0..302)
            .map(|i| format!("story_content/p{i}.png"))
            .collect();
        let extra: Vec<(&str, &[u8])> =
            names.iter().map(|n| (n.as_str(), pic.as_slice())).collect();
        let all = files(&extra, &m);
        let imported = import_scorm(&zip(&all), "File").unwrap();
        assert_eq!(imported.media.len(), 300);
        assert!(
            imported
                .report
                .notes
                .iter()
                .any(|n| n.detail.contains("2 more"))
        );
        assert_valid(&imported.course);
    }

    #[test]
    fn a_page_package_without_storyline_markers_is_not_storyline() {
        let m = manifest_with(
            r#"<item identifier="a" identifierref="r"><title>P</title></item>"#,
            r#"<resource identifier="r" type="webcontent" href="a.html"/>"#,
        );
        let logo = png();
        let all = [
            ("imsmanifest.xml", m.as_bytes()),
            ("a.html", b"<p>hi</p>"),
            ("story_content/logo.png", &logo[..]),
        ];
        let imported = import_scorm(&zip(&all), "File").unwrap();
        assert!(imported.media.is_empty());
        assert!(
            imported
                .report
                .notes
                .iter()
                .all(|n| !n.detail.contains(".story"))
        );
    }
}
