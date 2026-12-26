//! Course report actions in the Check course dialog: copy the report, or save
//! it as Markdown or JSON, to keep with the course or send to a reviewer.
//!
//! The report (`coursecraft_engine::course_report`) holds every publish check
//! and, when one is current, the Test course run from the Publish dialog.

use std::collections::HashMap;

use coursecraft_course::ObjectKind;
use coursecraft_engine::course_report::{
    CourseReport, ReportView, course_report_with_file_lengths,
};
use coursecraft_engine::pretend_lms::LmsTestStandard;

use crate::{Editor, EditorRequest, tl};

/// Collect known real file lengths for every audio or video clip with cuts,
/// using the editor's cached durations first and probing stored media bytes
/// when not yet cached (so the editor report agrees with CLI and MCP).
fn cut_file_lengths(editor: &Editor) -> HashMap<String, Option<u64>> {
    let mut lengths = HashMap::new();
    let course = &editor.session.course;
    let slides = course
        .slides()
        .chain(course.masters.iter())
        .chain(course.banks.iter().flat_map(|bank| bank.slides.iter()));
    for slide in slides {
        let objects = slide
            .objects
            .iter()
            .chain(slide.layers.iter().flat_map(|layer| layer.objects.iter()));
        for object in objects {
            let (src, is_video, cuts) = match &object.kind {
                ObjectKind::Audio { src, cuts, .. } => (src, false, cuts),
                ObjectKind::Video { src, cuts, .. } => (src, true, cuts),
                _ => continue,
            };
            if cuts.is_empty() || lengths.contains_key(src.as_str()) {
                continue;
            }
            let ms = crate::timeline::cuts::probed_file_ms(editor, is_video, src).or_else(|| {
                editor
                    .media_get(src)
                    .and_then(|bytes| coursecraft_publish::probe_media_ms(src, bytes, is_video))
            });
            lengths.insert(src.clone(), ms);
        }
    }
    lengths
}

/// The course report for the course as it is now, checked for the Publish
/// dialog's standard. Test course results are included only when they belong
/// to this revision and standard.
#[must_use]
pub fn current_course_report(editor: &Editor) -> CourseReport {
    let publish = &editor.ui.publish;
    let target = LmsTestStandard::from_publish_stem(publish.standard.file_stem());
    let fresh = publish.autopilot_revision == Some(editor.session.revision)
        && publish.autopilot_standard == Some(publish.standard);
    let test = publish.autopilot_report.as_ref().filter(|_| fresh);
    let lengths = cut_file_lengths(editor);
    let report = course_report_with_file_lengths(&editor.session.course, target, test, &lengths);
    match publish.autopilot_error.as_ref().filter(|_| fresh) {
        Some(reason) => report.with_test_error(reason.clone()),
        None => report,
    }
}

/// File name stem for a saved report: the course title, else "course".
fn report_stem(editor: &Editor) -> String {
    let title: String = editor
        .session
        .course
        .title
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect();
    let title = title.trim_matches('-');
    if title.is_empty() {
        "course-report".to_owned()
    } else {
        format!("{title}-report")
    }
}

/// The "Course report" row: view choice and Copy / Save buttons.
pub fn show_report_actions(editor: &mut Editor, ui: &mut egui::Ui) {
    let publish = &editor.ui.publish;
    let fresh = publish.autopilot_revision == Some(editor.session.revision)
        && publish.autopilot_standard == Some(publish.standard)
        && (publish.autopilot_report.is_some() || publish.autopilot_error.is_some());
    let (note, detail) = if fresh {
        (
            tl!("With Test course results"),
            tl!("Includes the latest Test course run."),
        )
    } else {
        (
            tl!("Without Test course results"),
            tl!("Run Publish › Test course to add its results."),
        )
    };
    crate::i18n::column(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.label(egui::RichText::new(tl!("Course report")).strong());
            crate::widgets::checkbox(ui, &mut editor.ui.course_report_by_slide, tl!("By slide"))
                .on_hover_text(tl!("Group the report by slide instead of by issue"));
            let view = if editor.ui.course_report_by_slide {
                ReportView::BySlide
            } else {
                ReportView::ByIssue
            };
            if ui
                .button(tl!("Copy report"))
                .on_hover_text(tl!("Copy the report as Markdown"))
                .clicked()
            {
                let text = current_course_report(editor).to_markdown(view);
                ui.ctx().copy_text(text);
                editor.set_status(tl!("Course report copied"));
            }
            if ui.button(tl!("Save report…")).clicked() {
                let text = current_course_report(editor).to_markdown(view);
                editor.request(EditorRequest::SaveText {
                    text,
                    file_name: format!("{}.md", report_stem(editor)),
                });
            }
            if ui.button(tl!("Save JSON…")).clicked() {
                match serde_json::to_string_pretty(&current_course_report(editor)) {
                    Ok(text) => editor.request(EditorRequest::SaveText {
                        text,
                        file_name: format!("{}.json", report_stem(editor)),
                    }),
                    Err(e) => editor.set_status(crate::i18n::translate_with(
                        "Couldn't write the report: {error}",
                        &[("error", &e.to_string())],
                    )),
                }
            }
        });
        // Short, so the row fits beside the Close button; the tooltip says the rest.
        ui.add(
            egui::Label::new(coursecraft_render::small(note).color(ui.visuals().weak_text_color()))
                .wrap(),
        )
        .on_hover_text(detail);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn editor() -> Editor {
        let json = include_str!("../../../examples/hello-course/course.json");
        let course = coursecraft_course::Course::from_json(json).expect("hello-course");
        Editor::new(course)
    }

    #[test]
    fn report_has_no_test_course_until_one_ran_for_this_revision() {
        use coursecraft_engine::autopilot::{AutopilotOptions, prove_course};
        use coursecraft_engine::course_report::TestCourseRun;

        let mut editor = editor();
        assert_eq!(
            current_course_report(&editor).test_course,
            TestCourseRun::NotRun
        );

        let run = prove_course(&editor.session.course, AutopilotOptions::default())
            .expect("prove hello-course");
        editor.ui.publish.autopilot_report = Some(run);
        editor.ui.publish.autopilot_revision = Some(editor.session.revision);
        editor.ui.publish.autopilot_standard = Some(editor.ui.publish.standard);
        assert!(matches!(
            current_course_report(&editor).test_course,
            TestCourseRun::Ran { .. }
        ));

        editor.ui.publish.autopilot_revision = Some(editor.session.revision.wrapping_add(1));
        assert_eq!(
            current_course_report(&editor).test_course,
            TestCourseRun::NotRun
        );
    }

    #[test]
    fn saved_report_is_named_after_the_course() {
        let mut editor = editor();
        editor.session.course.title = "Safety: basics / 2".to_owned();
        assert_eq!(report_stem(&editor), "Safety--basics---2-report");
        editor.session.course.title = "  ".to_owned();
        assert_eq!(report_stem(&editor), "course-report");
    }

    #[test]
    fn current_course_report_probes_cut_audio_file_length() {
        // 2-second 44.1 kHz stereo 16-bit WAV header + silence.
        let rate: u32 = 44_100;
        let data_bytes = (rate * 2 * 4) as usize;
        let mut wav = Vec::with_capacity(44 + data_bytes);
        wav.extend_from_slice(b"RIFF");
        wav.extend_from_slice(&(36 + data_bytes as u32).to_le_bytes());
        wav.extend_from_slice(b"WAVEfmt ");
        wav.extend_from_slice(&16u32.to_le_bytes());
        wav.extend_from_slice(&1u16.to_le_bytes());
        wav.extend_from_slice(&2u16.to_le_bytes());
        wav.extend_from_slice(&rate.to_le_bytes());
        wav.extend_from_slice(&(rate * 4).to_le_bytes());
        wav.extend_from_slice(&4u16.to_le_bytes());
        wav.extend_from_slice(&16u16.to_le_bytes());
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&(data_bytes as u32).to_le_bytes());
        wav.resize(44 + data_bytes, 0);

        let json = r#"{"schema_version":1,"id":"cut-audio","title":"Cut Audio","scenes":[{"id":"sc1","title":"Scene 1","slides":[{"id":"s1","title":"Slide 1","duration_ms":10000,"objects":[{"id":"a1","kind":{"type":"audio","src":"voice.wav","cuts":[{"start_ms":500,"end_ms":1000}]},"frame":{"x":10,"y":10,"w":48,"h":48}}]}]}]}"#;
        let course = coursecraft_course::Course::from_json(json).expect("valid course");
        let mut editor = Editor::new(course);
        editor
            .media
            .push("voice.wav".to_owned(), std::sync::Arc::from(wav));

        let report = current_course_report(&editor);
        assert_eq!(report.media_cuts.len(), 1);
        assert_eq!(report.media_cuts[0].file_length_ms, Some(2000));
        assert_eq!(report.media_cuts[0].clip_length_ms, Some(1500));
    }
}
