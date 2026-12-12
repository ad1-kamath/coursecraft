//! The fonts a course's text uses, for embedding at publish and for open-font
//! stand-ins on import.

use crate::{Course, Object, ObjectKind, StateExtraKind, TextRun, TextStyle};

/// Every non-Inter (and non-Open Sans) `(family, weight, italic)` face used by text in
/// `course` (excluding authoring-only templates and feedback layouts, which
/// are not published).
#[must_use]
pub fn used_font_weights(course: &Course) -> Vec<(String, u16, bool)> {
    // "Open Sans" is the old default drawn with Inter, unless the course holds Open Sans
    // faces of its own: then it is the real font and gets embedded like any other.
    let mut out = Used {
        faces: Vec::new(),
        real_open_sans: course
            .fonts
            .iter()
            .any(|face| face.family.trim().eq_ignore_ascii_case("Open Sans")),
    };
    push_used_face(&mut out, &course.theme.font, 400, false);
    if let Some(heading) = &course.theme.heading_font {
        push_used_face(&mut out, heading, 400, false);
    }
    if let Some(font) = &course.player.caption_style.font {
        push_used_face(&mut out, font, 400, false);
    }
    for ts in &course.text_styles {
        push_used_face(
            &mut out,
            &ts.style.font,
            style_weight(&ts.style),
            ts.style.italic,
        );
    }
    for slide in course.slides() {
        for obj in &slide.objects {
            collect_object_faces(&mut out, obj);
        }
        for layer in &slide.layers {
            for obj in &layer.objects {
                collect_object_faces(&mut out, obj);
            }
        }
    }
    for master in &course.masters {
        for obj in &master.objects {
            collect_object_faces(&mut out, obj);
        }
    }
    for bank in &course.banks {
        for slide in &bank.slides {
            for obj in &slide.objects {
                collect_object_faces(&mut out, obj);
            }
            for layer in &slide.layers {
                for obj in &layer.objects {
                    collect_object_faces(&mut out, obj);
                }
            }
        }
    }
    out.faces
}

/// The faces found so far, and whether "Open Sans" names the real font in this course.
struct Used {
    faces: Vec<UsedFace>,
    real_open_sans: bool,
}

fn is_bundled_font(name: &str, real_open_sans: bool) -> bool {
    let trimmed = name.trim();
    trimmed.is_empty()
        || trimmed.eq_ignore_ascii_case("Inter")
        || (!real_open_sans && trimmed.eq_ignore_ascii_case("Open Sans"))
}

/// A face text uses: family, weight `100..=900`, italic.
type UsedFace = (String, u16, bool);

fn push_used_face(out: &mut Used, family: &str, weight: u16, italic: bool) {
    let trimmed = family.trim();
    if is_bundled_font(trimmed, out.real_open_sans) {
        return;
    }
    if !out
        .faces
        .iter()
        .any(|(f, w, i)| f.eq_ignore_ascii_case(trimmed) && *w == weight && *i == italic)
    {
        out.faces.push((trimmed.to_owned(), weight, italic));
    }
}

fn style_weight(style: &TextStyle) -> u16 {
    crate::effective_weight(style.bold, style.weight)
}

fn collect_runs_faces(out: &mut Used, style: &TextStyle, runs: &[TextRun]) {
    push_used_face(out, &style.font, style_weight(style), style.italic);
    for run in runs {
        let fam = run.font.as_deref().unwrap_or(&style.font);
        let bold = run.bold.unwrap_or(style.bold);
        let weight = crate::effective_weight(bold, crate::run_weight(style, run));
        let italic = run.italic.unwrap_or(style.italic);
        push_used_face(out, fam, weight, italic);
    }
}

fn collect_object_faces(out: &mut Used, obj: &Object) {
    match &obj.kind {
        ObjectKind::Text { style, runs, .. } => collect_runs_faces(out, style, runs),
        ObjectKind::Shape {
            text: Some(text), ..
        } => collect_runs_faces(out, &text.style, &text.runs),
        ObjectKind::Table { rows, .. } => {
            for row in rows {
                for cell in &row.cells {
                    collect_runs_faces(out, &cell.style, &cell.runs);
                }
            }
        }
        ObjectKind::Marker { runs, .. } => {
            for run in runs {
                if let Some(font) = &run.font {
                    let weight = crate::effective_weight(run.bold.unwrap_or(false), run.weight);
                    push_used_face(out, font, weight, run.italic.unwrap_or(false));
                }
            }
        }
        ObjectKind::Timer { style, .. } => {
            push_used_face(out, &style.font, style_weight(style), style.italic);
        }
        ObjectKind::Button {
            style: Some(style), ..
        } => {
            push_used_face(out, &style.font, style_weight(style), style.italic);
        }
        _ => {}
    }
    let base_style = match &obj.kind {
        ObjectKind::Text { style, .. } => Some(style),
        ObjectKind::Shape { text: Some(t), .. } => Some(&t.style),
        _ => None,
    };
    for state in &obj.states {
        match (&state.text_style, &state.runs) {
            (Some(ts), Some(runs)) => collect_runs_faces(out, ts, runs),
            (Some(ts), None) => {
                push_used_face(out, &ts.font, style_weight(ts), ts.italic);
            }
            (None, Some(runs)) => {
                if let Some(bs) = base_style {
                    collect_runs_faces(out, bs, runs);
                } else {
                    for run in runs {
                        if let Some(font) = &run.font {
                            let weight =
                                crate::effective_weight(run.bold.unwrap_or(false), run.weight);
                            push_used_face(out, font, weight, run.italic.unwrap_or(false));
                        }
                    }
                }
            }
            (None, None) => {}
        }
        for extra in &state.extras {
            match &extra.kind {
                StateExtraKind::Text { style, runs, .. } => {
                    collect_runs_faces(out, style, runs);
                }
                StateExtraKind::Shape {
                    text: Some(text), ..
                } => {
                    collect_runs_faces(out, &text.style, &text.runs);
                }
                StateExtraKind::Shape { text: None, .. }
                | StateExtraKind::Image { .. }
                | StateExtraKind::Path { .. } => {}
            }
        }
    }
}
