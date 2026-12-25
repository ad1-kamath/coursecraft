//! The fonts a course's text uses, for embedding at publish and for open-font
//! stand-ins on import.

use crate::{
    Course, Object, ObjectKind, Question, QuestionKind, StateExtraKind, TextRun, TextStyle,
};

/// Every non-Inter (and non-Open Sans) `(family, weight, italic)` face used by text in
/// `course` (excluding authoring-only templates and feedback layouts, which
/// are not published).
#[must_use]
pub fn used_font_weights(course: &Course) -> Vec<(String, u16, bool)> {
    // "Open Sans" is the old default drawn with Inter, unless the course holds Open Sans
    // faces of its own: then it is the real font and gets embedded like any other.
    let mut out = Used {
        faces: Vec::new(),
        theme: &course.theme,
        real_open_sans: course
            .fonts
            .iter()
            .any(|face| face.family.trim().eq_ignore_ascii_case("Open Sans")),
    };
    push_used_face(
        &mut out,
        &course.theme.font,
        course.theme.font_weight.unwrap_or(400),
        false,
    );
    if let Some(weight) = course.theme.heading_font_weight {
        push_used_face(&mut out, course.theme.heading_font_or_body(), weight, false);
    } else if let Some(heading) = &course.theme.heading_font {
        push_used_face(&mut out, heading, 400, false);
    }
    if let Some(font) = &course.player.caption_style.font {
        push_used_face(&mut out, font, 400, false);
    }
    for ts in &course.text_styles {
        collect_runs_faces(&mut out, &ts.style, &[]);
    }
    for slide in course.slides() {
        if let Some(q) = &slide.question {
            collect_question_faces(&mut out, q);
        }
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
        for layer in &master.layers {
            for obj in &layer.objects {
                collect_object_faces(&mut out, obj);
            }
        }
    }
    for bank in &course.banks {
        for slide in &bank.slides {
            if let Some(q) = &slide.question {
                collect_question_faces(&mut out, q);
            }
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

/// Every font family (trimmed, lower-case) referenced anywhere in `course`: theme, player
/// captions, named text styles, scenes, banks, masters (and layers), templates, feedback
/// layouts, questions, text, runs, states, and state extras.
#[must_use]
pub fn all_used_font_families(course: &Course) -> std::collections::HashSet<String> {
    let mut out = Used {
        faces: Vec::new(),
        theme: &course.theme,
        real_open_sans: true,
    };
    let mut families = std::collections::HashSet::new();
    let mut add = |name: &str| {
        let trimmed = name.trim();
        if !trimmed.is_empty() {
            families.insert(trimmed.to_lowercase());
        }
    };
    add(&course.theme.font);
    if let Some(heading) = &course.theme.heading_font {
        add(heading);
    }
    if let Some(font) = &course.player.caption_style.font {
        add(font);
    }
    for ts in &course.text_styles {
        collect_runs_faces(&mut out, &ts.style, &[]);
    }
    for slide in course
        .slides()
        .chain(course.banks.iter().flat_map(|b| &b.slides))
        .chain(&course.masters)
        .chain(&course.templates)
        .chain(course.feedback_layouts.as_ref())
    {
        if let Some(q) = &slide.question {
            collect_question_faces(&mut out, q);
            if q.answer_style.is_none() {
                add(&course.theme.font);
            }
        }
        for obj in slide
            .objects
            .iter()
            .chain(slide.layers.iter().flat_map(|l| &l.objects))
        {
            collect_object_faces(&mut out, obj);
        }
    }
    for (family, _, _) in out.faces {
        add(&family);
    }
    families
}

/// The faces found so far, and whether "Open Sans" names the real font in this course.
struct Used<'a> {
    faces: Vec<UsedFace>,
    theme: &'a crate::Theme,
    real_open_sans: bool,
}

fn collect_question_faces(out: &mut Used<'_>, q: &Question) {
    for (style, heading) in [(&q.prompt_style, true), (&q.answer_style, false)] {
        if let Some(s) = style {
            let (family, weight) =
                crate::question_layout::question_face(s, Some(out.theme), heading);
            push_used_face(out, family.unwrap_or_default(), weight, s.italic);
        }
    }
    if q.prompt_style.is_none()
        && !crate::question_layout::has_own_prompt(q)
        && (q.kind != QuestionKind::Freeform || !q.prompt.is_empty())
    {
        push_used_face(
            out,
            out.theme.heading_font_or_body(),
            out.theme.heading_font_weight.unwrap_or(700),
            false,
        );
    }
}

fn is_bundled_font(name: &str, real_open_sans: bool) -> bool {
    let trimmed = name.trim();
    trimmed.is_empty()
        || trimmed.eq_ignore_ascii_case("Inter")
        || (!real_open_sans && trimmed.eq_ignore_ascii_case("Open Sans"))
}

/// A face text uses: family, weight `100..=900`, italic.
type UsedFace = (String, u16, bool);

fn push_used_face(out: &mut Used<'_>, family: &str, weight: u16, italic: bool) {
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

fn push_text_face(out: &mut Used<'_>, style: &TextStyle, run: Option<&TextRun>) {
    let explicit_family = run.and_then(|r| r.font.as_deref());
    let legacy_body = explicit_family.is_none()
        && !out.real_open_sans
        && style.font.trim().eq_ignore_ascii_case("Open Sans");
    let family = explicit_family.unwrap_or(&style.font);
    let bold = run.and_then(|r| r.bold).unwrap_or(style.bold);
    let italic = run.and_then(|r| r.italic).unwrap_or(style.italic);
    let weight = run.map_or(style.weight, |r| crate::run_weight(style, r));
    let inherited = if !bold && style.weight.is_none() && weight.is_none() {
        if legacy_body {
            out.theme.font_weight
        } else {
            out.theme.effective_font_weight(family)
        }
    } else {
        None
    };
    let family = if legacy_body && out.theme.font_weight.is_some() {
        &out.theme.font
    } else {
        family
    };
    push_used_face(
        out,
        family,
        crate::effective_weight(bold, weight.or(inherited)),
        italic,
    );
}

fn collect_runs_faces(out: &mut Used<'_>, style: &TextStyle, runs: &[TextRun]) {
    push_text_face(out, style, None);
    for run in runs {
        push_text_face(out, style, Some(run));
    }
}

fn collect_object_faces(out: &mut Used<'_>, obj: &Object) {
    match &obj.kind {
        ObjectKind::Text { style, runs, .. } => collect_runs_faces(out, style, runs),
        ObjectKind::Shape {
            text: Some(text), ..
        } => collect_runs_faces(out, &text.style, &text.runs),
        ObjectKind::Path { path } => {
            if let Some(text) = &path.text {
                collect_runs_faces(out, &text.style, &text.runs);
            }
        }
        ObjectKind::Table { rows, .. } => {
            for row in rows {
                for cell in &row.cells {
                    collect_runs_faces(out, &cell.style, &cell.runs);
                }
            }
        }
        ObjectKind::Marker { runs, .. } => {
            collect_runs_faces(out, &TextStyle::default(), runs);
        }
        ObjectKind::Timer { style, .. } => {
            collect_runs_faces(out, style, &[]);
        }
        ObjectKind::Button {
            style: Some(style), ..
        } => {
            collect_runs_faces(out, style, &[]);
        }
        _ => {}
    }
    let base_style = match &obj.kind {
        ObjectKind::Text { style, .. } => Some(style),
        ObjectKind::Shape { text: Some(t), .. } => Some(&t.style),
        ObjectKind::Path { path } => path.text.as_ref().map(|t| &t.style),
        ObjectKind::Button { style, .. } => style.as_ref(),
        ObjectKind::Timer { style, .. } => Some(style),
        _ => None,
    };
    for state in &obj.states {
        match (&state.text_style, &state.runs) {
            (Some(ts), Some(runs)) => collect_runs_faces(out, ts, runs),
            (Some(ts), None) => {
                collect_runs_faces(out, ts, &[]);
            }
            (None, Some(runs)) => {
                if let Some(bs) = base_style {
                    collect_runs_faces(out, bs, runs);
                } else {
                    collect_runs_faces(out, &TextStyle::default(), runs);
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
                StateExtraKind::Path { path } => {
                    if let Some(text) = &path.text {
                        collect_runs_faces(out, &text.style, &text.runs);
                    }
                }
                StateExtraKind::Shape { text: None, .. } | StateExtraKind::Image { .. } => {}
            }
        }
    }
}
