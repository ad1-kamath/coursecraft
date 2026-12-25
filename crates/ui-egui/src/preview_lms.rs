//! "LMS" test side panel for the in-editor Preview window.
//!
//! Displays live status, resume-data usage, reported question interactions,
//! strict-LMS rule violations, raw API/HTTP calls, and a Close-and-reopen
//! resume verification action backed by [`PretendLmsSession`].

use crate::i18n::translate_with;
use coursecraft_course::Course;
use coursecraft_engine::pretend_lms::{
    LmsStatusSnapshot, LmsTestStandard, LmsViolationView, RawLmsCall, ReportedInteraction,
    ResumeCheckResult,
};
use coursecraft_render::{Palette, palette};
use egui::{ProgressBar, RichText, ScrollArea, Ui};

const ALL_STANDARDS: [LmsTestStandard; 4] = [
    LmsTestStandard::Scorm12,
    LmsTestStandard::Scorm2004,
    LmsTestStandard::Cmi5,
    LmsTestStandard::Xapi,
];

/// User actions triggered inside the Preview LMS panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct LmsPanelOutput {
    /// New LMS/LRS standard chosen by the user, if changed this frame.
    pub change_standard: Option<LmsTestStandard>,
    /// Whether the user clicked **Close and reopen**.
    pub close_and_reopen: bool,
}

fn format_slide_location(course: &Course, location: &str) -> String {
    if location.trim().is_empty() {
        return tl!("Not set").to_owned();
    }
    match course.slide(location) {
        Some(slide) if !slide.title.trim().is_empty() => {
            format!("{} ({})", slide.title.trim(), location)
        }
        _ => location.to_owned(),
    }
}

fn format_with_commas(n: usize) -> String {
    let s = n.to_string();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (idx, ch) in s.chars().rev().enumerate() {
        if idx > 0 && idx % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out.chars().rev().collect()
}

fn show_lms_header_and_picker(ui: &mut Ui, current: LmsTestStandard) -> Option<LmsTestStandard> {
    let mut next_standard = None;
    ui.horizontal(|ui| {
        ui.label(RichText::new(tl!("LMS")).strong());
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let mut selected = current;
            egui::ComboBox::from_id_salt("preview_lms_standard")
                .selected_text(selected.label())
                .show_ui(ui, |ui| {
                    for std_opt in ALL_STANDARDS {
                        if ui
                            .selectable_value(&mut selected, std_opt, std_opt.label())
                            .clicked()
                            && selected != current
                        {
                            next_standard = Some(selected);
                        }
                    }
                });
        });
    });
    next_standard
}

fn show_lms_status_table(ui: &mut Ui, course: &Course, snapshot: &LmsStatusSnapshot, p: &Palette) {
    let score_text = match snapshot.score_percent {
        Some(pct) => format!("{pct}%"),
        None => tl!("Not scored yet").to_owned(),
    };
    let location_text = format_slide_location(course, &snapshot.location);

    egui::Grid::new("preview_lms_status_grid")
        .num_columns(2)
        .spacing([10.0, 4.0])
        .show(ui, |ui| {
            ui.label(
                RichText::new(tl!("Completion"))
                    .small()
                    .color(p.text_secondary),
            );
            ui.label(RichText::new(tl!(snapshot.completion.as_str())).small());
            ui.end_row();

            ui.label(RichText::new(tl!("Result")).small().color(p.text_secondary));
            ui.label(RichText::new(tl!(snapshot.outcome.as_str())).small());
            ui.end_row();

            ui.label(RichText::new(tl!("Score")).small().color(p.text_secondary));
            ui.label(RichText::new(score_text).small());
            ui.end_row();

            ui.label(
                RichText::new(tl!("Location"))
                    .small()
                    .color(p.text_secondary),
            );
            ui.label(RichText::new(location_text).small());
            ui.end_row();
        });
}

fn truncate_arg(arg: &str, max_chars: usize) -> String {
    let mut chars = arg.chars();
    let prefix: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{prefix}…")
    } else {
        prefix
    }
}

fn show_lms_suspend_bar(
    ui: &mut Ui,
    snapshot: &LmsStatusSnapshot,
    peak_suspend_len: usize,
    p: &Palette,
) {
    let limit = snapshot.suspend_limit.max(1);
    let displayed_len = if snapshot.suspend_overflow {
        snapshot.suspend_len.max(peak_suspend_len)
    } else {
        snapshot.suspend_len
    };
    let ratio = (displayed_len as f32 / limit as f32).clamp(0.0, 1.0);
    let near_limit = displayed_len.saturating_mul(100) > limit.saturating_mul(85);
    let fill = if snapshot.suspend_overflow {
        p.danger
    } else if near_limit {
        p.warning
    } else {
        p.accent
    };

    let len_str = format_with_commas(displayed_len);
    let limit_str = format_with_commas(snapshot.suspend_limit);
    let caption = if snapshot.standard == LmsTestStandard::Scorm12 {
        translate_with(
            "{len} of 4,096 chars (SCORM 1.2 limit)",
            &[("len", &len_str)],
        )
    } else {
        translate_with(
            "{len} of {limit} chars",
            &[("len", &len_str), ("limit", &limit_str)],
        )
    };

    ui.label(RichText::new(tl!("Resume data")).small().strong());
    ui.add(ProgressBar::new(ratio).fill(fill).desired_height(8.0));
    let caption_color = if snapshot.suspend_overflow {
        p.danger
    } else if near_limit {
        p.warning
    } else {
        p.text_secondary
    };
    ui.label(RichText::new(caption).small().color(caption_color));
    if snapshot.suspend_overflow {
        ui.label(
            RichText::new(tl!(
                "Resume data exceeds the limit and will not save cleanly."
            ))
            .small()
            .color(p.danger),
        );
    }
}

fn show_lms_interactions(ui: &mut Ui, interactions: &[ReportedInteraction], p: &Palette) {
    ui.label(RichText::new(tl!("Latest answers")).small().strong());
    if interactions.is_empty() {
        ui.label(
            RichText::new(tl!("No answers reported yet."))
                .small()
                .color(p.text_secondary),
        );
        return;
    }
    for item in interactions.iter().rev().take(5) {
        let line = format!("{} — {} ({})", item.id, item.response, item.result);
        ui.label(RichText::new(line).small());
    }
}

fn show_lms_violations(ui: &mut Ui, violations: &[LmsViolationView], p: &Palette) {
    ui.label(RichText::new(tl!("LMS rule problems")).small().strong());
    if violations.is_empty() {
        ui.label(
            RichText::new(tl!("No LMS rule problems."))
                .small()
                .color(p.text_secondary),
        );
        return;
    }
    for v in violations {
        let detail = match &v.error_code {
            Some(code) => format!("[{}] {}: {} ({code})", v.rule, v.element, v.message),
            None => format!("[{}] {}: {}", v.rule, v.element, v.message),
        };
        ui.label(RichText::new(detail).small().color(p.danger));
    }
}

fn show_lms_raw_calls(ui: &mut Ui, raw_calls: &[RawLmsCall], show_raw: &mut bool, p: &Palette) {
    let header = egui::CollapsingHeader::new(tl!("Raw calls"))
        .id_salt("preview_lms_raw_calls")
        .default_open(*show_raw);
    let response = header.show(ui, |ui| {
        if raw_calls.is_empty() {
            ui.label(
                RichText::new(tl!("No calls recorded yet."))
                    .small()
                    .color(p.text_secondary),
            );
            return;
        }
        for call in raw_calls.iter().rev().take(30) {
            let args: Vec<String> = call.args.iter().map(|a| truncate_arg(a, 120)).collect();
            let args = args.join(", ");
            let line = format!(
                "#{} {}({}) -> {} [{}]",
                call.index, call.method, args, call.result, call.error_code
            );
            ui.monospace(RichText::new(line).small());
        }
    });
    *show_raw = response.fully_open();
}

fn show_lms_resume_section(
    ui: &mut Ui,
    last_resume: Option<&ResumeCheckResult>,
    p: &Palette,
) -> bool {
    let clicked = ui.button(tl!("Close and reopen")).clicked();
    if let Some(check) = last_resume {
        if check.ok {
            ui.label(
                RichText::new(tl!(
                    "Resumed on the same slide with answers and variables restored."
                ))
                .small()
                .color(p.success),
            );
        } else {
            ui.label(RichText::new(&check.detail).small().color(p.danger));
        }
    }
    clicked
}

/// Render the "LMS" side panel inside the Preview window.
pub fn show_lms_panel(
    ui: &mut Ui,
    course: &Course,
    snapshot: &LmsStatusSnapshot,
    peak_suspend_len: usize,
    show_raw: &mut bool,
    last_resume: Option<&ResumeCheckResult>,
) -> LmsPanelOutput {
    let p = palette(ui.ctx());
    let mut output = LmsPanelOutput {
        change_standard: show_lms_header_and_picker(ui, snapshot.standard),
        ..Default::default()
    };
    ui.add_space(4.0);

    let scroll_h = ui.available_height().max(0.0);
    ScrollArea::vertical()
        .id_salt("preview_lms_scroll")
        .min_scrolled_height(0.0)
        .max_height(scroll_h)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            show_lms_status_table(ui, course, snapshot, &p);
            ui.add_space(6.0);
            show_lms_suspend_bar(ui, snapshot, peak_suspend_len, &p);
            ui.add_space(6.0);
            show_lms_interactions(ui, &snapshot.interactions, &p);
            ui.add_space(6.0);
            show_lms_violations(ui, &snapshot.violations, &p);
            ui.add_space(6.0);
            show_lms_raw_calls(ui, &snapshot.raw_calls, show_raw, &p);
            ui.add_space(8.0);
            output.close_and_reopen = show_lms_resume_section(ui, last_resume, &p);
        });

    output
}
