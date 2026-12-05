//! Course report actions in the Check course dialog: copy the report, or save
//! it as Markdown or JSON, to keep with the course or send to a reviewer.
//!
//! The report (`coursecraft_engine::course_report`) holds every publish check
//! and, when one is current, the Test course run from the Publish dialog.

use coursecraft_engine::course_report::{CourseReport, ReportView, course_report};
use coursecraft_engine::pretend_lms::LmsTestStandard;

use crate::{Editor, EditorRequest, tl};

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
    let report = course_report(&editor.session.course, target, test);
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
    ui.horizontal_wrapped(|ui| {
        ui.label(egui::RichText::new(tl!("Course report")).strong());
        ui.checkbox(&mut editor.ui.course_report_by_slide, tl!("By slide"))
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
                Err(e) => editor.set_status(format!("Couldn't write the report: {e}")),
            }
        }
    });
    let publish = &editor.ui.publish;
    let fresh = publish.autopilot_revision == Some(editor.session.revision)
        && publish.autopilot_standard == Some(publish.standard)
        && (publish.autopilot_report.is_some() || publish.autopilot_error.is_some());
    let note = if fresh {
        tl!("Includes the latest Test course run.")
    } else {
        tl!("Run Publish › Test course to add its results.")
    };
    ui.label(coursecraft_render::small(note).color(ui.visuals().weak_text_color()));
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
}
