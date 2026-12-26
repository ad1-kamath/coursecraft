//! Insert › Text › Special Text ▾ › Hyperlink…: link the selected text to a web address or a slide.
//!
//! The window works on the text that was selected when it opened (the whole text when nothing
//! was) and changes it with one `text.set_link`, as Properties › Object › Text › Link… does.

use coursecraft_course::{Link, ObjectKind};
use serde_json::{Value as Json, json};

use crate::Editor;
use crate::text_format::{Scope, Target};

/// The Hyperlink window while it is open.
#[derive(Debug, Clone, PartialEq)]
pub struct LinkDialog {
    slide: String,
    object: String,
    cell: Option<(usize, usize)>,
    /// The characters to link; `None` for the whole text.
    range: Option<(usize, usize)>,
    /// The text that becomes the link, for the author to check.
    shown: String,
    to_slide: bool,
    url: String,
    target: String,
    focused: bool,
}

/// The one text the link goes on.
fn target(editor: &Editor) -> Result<Target, &'static str> {
    let mut targets = crate::text_format::targets(editor)?;
    if targets.len() > 1 {
        return Err("Select one text at a time");
    }
    let target = targets.pop().ok_or("Select some text first")?;
    let is_button = editor
        .session
        .course
        .slide(&target.slide)
        .and_then(|s| s.object(&target.object))
        .is_some_and(|(o, _)| matches!(o.kind, ObjectKind::Button { .. }));
    if is_button {
        return Err("Give a button a trigger that opens the link instead");
    }
    Ok(target)
}

/// Whether Hyperlink… can be used now.
pub fn available(editor: &Editor) -> Result<(), &'static str> {
    if editor.is_editing_custom_state() {
        return Err("Links belong to the object, not to one of its states");
    }
    let target = target(editor)?;
    match crate::text_format::read_target_text(editor, &target) {
        Some((plain, ..)) if !plain.trim().is_empty() => Ok(()),
        _ => Err("Type some text first"),
    }
}

/// Open the window for the selected text.
pub fn open(editor: &mut Editor) {
    if available(editor).is_err() {
        return;
    }
    let Ok(target) = target(editor) else {
        return;
    };
    let Some((plain, runs, _)) = crate::text_format::read_target_text(editor, &target) else {
        return;
    };
    let range = match target.scope {
        Scope::Range(a, b) => Some((a, b)),
        _ => None,
    };
    let (from, to) = range.unwrap_or((0, plain.chars().count()));
    // The link already on the text, if any.
    let mut at = 0;
    let mut current = None;
    for run in &runs {
        let end = at + run.text.chars().count();
        if at < to && end > from && run.link.is_some() {
            current = run.link.clone();
            break;
        }
        at = end;
    }
    let (to_slide, url, slide) = match current {
        Some(Link::Url { url }) => (false, url, String::new()),
        Some(Link::Slide { slide }) => (true, String::new(), slide),
        None => (false, String::new(), String::new()),
    };
    // The window acts on stored text: keep what is being typed.
    if editor.ui.inline_edit.is_some() {
        crate::canvas::commit_inline_edit(editor);
    }
    editor.ui.ribbon.link_dialog = Some(LinkDialog {
        slide: target.slide,
        object: target.object,
        cell: target.cell,
        range,
        shown: excerpt(&plain, from, to),
        to_slide,
        url,
        target: slide,
        focused: false,
    });
}

/// Characters `from..to` of `text` on one line, shortened.
fn excerpt(text: &str, from: usize, to: usize) -> String {
    const MAX: usize = 48;
    let picked: String = text
        .chars()
        .skip(from)
        .take(to.saturating_sub(from))
        .map(|c| if c == '\n' { ' ' } else { c })
        .collect();
    if picked.chars().count() > MAX {
        let mut short: String = picked.chars().take(MAX - 1).collect();
        short.push('…');
        short
    } else {
        picked
    }
}

/// `text.set_link` parameters for the dialog; `link` is `null` to remove it.
fn params(dialog: &LinkDialog, link: Json) -> Json {
    let mut params = json!({
        "slide": dialog.slide,
        "object": dialog.object,
        "link": link,
    });
    if let Some((start, end)) = dialog.range {
        params["start"] = json!(start);
        params["end"] = json!(end);
    }
    if let Some((row, column)) = dialog.cell {
        params["row"] = json!(row);
        params["column"] = json!(column);
    }
    params
}

/// Draw the window while it is open.
pub fn show(editor: &mut Editor, ctx: &egui::Context) {
    let Some(mut dialog) = editor.ui.ribbon.link_dialog.clone() else {
        return;
    };
    let slides: Vec<(String, String)> = editor
        .session
        .course
        .slides()
        .map(|s| (s.id.clone(), s.title.clone()))
        .collect();
    let mut open = true;
    let mut link: Option<Json> = None;
    let mut close = false;
    crate::dialog::Dialog::new(tl!("Hyperlink"), egui::Id::unique("ribbon_link_dialog"))
        .open(&mut open)
        .width(crate::dialog::DIALOG_SMALL)
        .show_with_footer(ctx, |frame| {
            let mut entered = false;
            frame.body(|ui| {
                ui.label(craft_i18n::fmt(
                    tl!("Text to link: {text}"),
                    &[("text", dialog.shown.as_str())],
                ));
                let form =
                    crate::dialog::Form::new(ui, &[tl!("Link to"), tl!("Address"), tl!("Slide")]);
                form.row(ui, tl!("Link to"), |ui, _| {
                    crate::widgets::radio_value(
                        ui,
                        &mut dialog.to_slide,
                        false,
                        tl!("Web address"),
                    );
                    crate::widgets::radio_value(ui, &mut dialog.to_slide, true, tl!("Slide"));
                });
                if dialog.to_slide {
                    let chosen = slides
                        .iter()
                        .find(|(id, _)| *id == dialog.target)
                        .map_or_else(|| tl!("Choose a slide…").to_owned(), |(_, t)| t.clone());
                    form.row(ui, tl!("Slide"), |ui, width| {
                        crate::widgets::styled_combo(ui, "ribbon_link_slide", width)
                            .selected_text(chosen)
                            .show_ui(ui, |ui| {
                                for (id, title) in &slides {
                                    ui.selectable_value(&mut dialog.target, id.clone(), title);
                                }
                            });
                    });
                } else {
                    form.row(ui, tl!("Address"), |ui, width| {
                        let field = crate::widgets::text_field(
                            ui,
                            egui::TextEdit::singleline(&mut dialog.url)
                                .hint_text("https://example.com")
                                .align(egui::Align2::LEFT_CENTER)
                                .desired_width(width),
                        );
                        if !dialog.focused {
                            field.request_focus();
                            dialog.focused = true;
                        }
                        entered =
                            field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    });
                }
            });
            let url = dialog.url.trim();
            let ready = if dialog.to_slide {
                slides.iter().any(|(id, _)| *id == dialog.target)
            } else {
                coursecraft_course::is_valid_link_url(url)
            };
            let reason = if dialog.to_slide {
                tl!("Choose a slide first")
            } else {
                tl!("The address must start with http://, https:// or mailto:")
            };
            let actions = crate::dialog::Actions::new()
                .cancel(tl!("Cancel"))
                .primary_enabled(tl!("Apply"), ready, reason);
            let (remove, clicked) =
                frame.actions_with(actions, |ui| ui.button(tl!("Remove link")).clicked());
            if ready && (entered || clicked == Some(crate::dialog::Action::Primary)) {
                link = Some(if dialog.to_slide {
                    json!({ "type": "slide", "slide": dialog.target })
                } else {
                    json!({ "type": "url", "url": url })
                });
            }
            if remove {
                link = Some(Json::Null);
            }
            close = clicked == Some(crate::dialog::Action::Cancel);
        });
    if let Some(link) = link {
        editor.run("text.set_link", params(&dialog, link));
        close = true;
    }
    editor.ui.ribbon.link_dialog = (open && !close).then_some(dialog);
}

#[cfg(test)]
mod tests {
    use super::excerpt;

    #[test]
    fn the_excerpt_is_one_short_line() {
        assert_eq!(excerpt("one two\nthree", 4, 9), "two t");
        let long = "x".repeat(80);
        assert_eq!(excerpt(&long, 0, 80).chars().count(), 48);
    }
}
