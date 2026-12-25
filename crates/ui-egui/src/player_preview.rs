//! The live preview of the player chrome drawn at the top of Properties ›
//! Course › Player features: the bar, the menu, resources, glossary and notes
//! drawers, captions and the start screen, as the published player shows them.

use coursecraft_course::{CaptionPosition, Course, PlayerLayout, SeekbarBehaviour};
use coursecraft_render::ChromePalette;
use egui::{CornerRadius, Stroke, StrokeKind};

/// Which drawer tab the live preview is currently inspecting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PreviewDrawerTab {
    #[default]
    Menu,
    Resources,
    Glossary,
    Notes,
}

impl PreviewDrawerTab {
    const ALL: [Self; 4] = [Self::Menu, Self::Resources, Self::Glossary, Self::Notes];

    fn label(self, course: &Course) -> String {
        let (key, fallback) = match self {
            Self::Menu => ("tabMenu", crate::tl!("Menu")),
            Self::Resources => ("tabResources", crate::tl!("Resources")),
            Self::Glossary => ("tabGlossary", crate::tl!("Glossary")),
            Self::Notes => ("tabTranscript", crate::tl!("Transcript")),
        };
        let s = course.chrome_string(key);
        if s.trim().is_empty() {
            fallback.to_owned()
        } else {
            s.to_owned()
        }
    }
}

/// What the live preview shows: its drawer tab and whether it shows the start screen.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PlayerPreviewState {
    pub preview_drawer: PreviewDrawerTab,
    pub preview_cover: bool,
}

/// The live preview, `preview_w` wide: a title row with the Start screen switch,
/// the drawer tabs, then the player as the learner sees it.
pub(crate) fn show_live_preview(
    ui: &mut egui::Ui,
    course: &Course,
    state: &mut PlayerPreviewState,
    preview_w: f32,
) {
    let p = coursecraft_render::palette(ui.ctx());
    ui.spacing_mut().item_spacing.y = 4.0;
    ui.horizontal(|ui| {
        ui.strong(crate::tl!("Live preview"));
        ui.add_space(8.0);
        crate::widgets::checkbox(ui, &mut state.preview_cover, crate::tl!("Start screen"));
    });

    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.x = 3.0;
        ui.spacing_mut().button_padding = egui::vec2(4.0, 2.0);
        ui.spacing_mut().interact_size.y = 24.0;
        ui.horizontal_wrapped(|ui| {
            for tab in PreviewDrawerTab::ALL {
                ui.selectable_value(&mut state.preview_drawer, tab, tab.label(course));
            }
        });
    });

    let chrome = ChromePalette::for_course(course);
    let bar_bg = coursecraft_render::parse_color(&course.theme.player.bar).unwrap_or(p.raised);
    let bar_fg = coursecraft_render::parse_color(&course.theme.player.bar_text).unwrap_or(p.text);
    let accent = coursecraft_render::parse_color(&course.theme.accent).unwrap_or(p.accent);
    let slide_bg =
        coursecraft_render::parse_color(&course.theme.background).unwrap_or(egui::Color32::WHITE);
    let slide_fg =
        coursecraft_render::parse_color(&course.theme.text).unwrap_or(egui::Color32::BLACK);

    egui::Frame::new()
        .fill(chrome.ground)
        .stroke(Stroke::new(1.0, p.border))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(egui::Margin::same(5))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            let inner_w = (preview_w - 12.0).max(180.0);
            ui.set_max_width(inner_w);
            let show_sidebar = course.player.layout == PlayerLayout::Sidebar
                && course.player.show_bar
                && course.player.show_menu
                && !state.preview_cover;

            ui.horizontal_top(|ui| {
                let sidebar_w = if show_sidebar { 104.0 } else { 0.0 };
                let sidebar_gap = if show_sidebar { 6.0 } else { 0.0 };
                if show_sidebar {
                    egui::Frame::new()
                        .fill(chrome.drawer_bg)
                        .corner_radius(CornerRadius::same(4))
                        .inner_margin(egui::Margin::same(4))
                        .show(ui, |ui| {
                            ui.vertical(|ui| {
                                ui.set_width(sidebar_w - 8.0);
                                ui.set_max_width(sidebar_w - 8.0);
                                ui.set_min_height(36.0);
                                show_preview_drawer_contents(
                                    ui,
                                    course,
                                    chrome,
                                    state.preview_drawer,
                                );
                            });
                        });
                    ui.add_space(sidebar_gap);
                }

                let stage_w = (inner_w - sidebar_w - sidebar_gap - 10.0).max(80.0);
                egui::Frame::new()
                    .fill(slide_bg)
                    .corner_radius(CornerRadius::same(4))
                    .inner_margin(egui::Margin::same(5))
                    .show(ui, |ui| {
                        ui.vertical(|ui| {
                            ui.set_width(stage_w);
                            ui.set_max_width(stage_w);
                            ui.set_min_height(36.0);
                            show_preview_stage(
                                ui,
                                course,
                                chrome,
                                accent,
                                slide_fg,
                                state,
                                !show_sidebar,
                            );
                        });
                    });
            });

            if course.player.show_bar {
                ui.add_space(3.0);
                show_preview_bar(ui, course, bar_bg, bar_fg, accent, inner_w);
            }
        });
}

fn show_preview_stage(
    ui: &mut egui::Ui,
    course: &Course,
    chrome: ChromePalette,
    accent: egui::Color32,
    slide_fg: egui::Color32,
    state: &PlayerPreviewState,
    show_classic_drawer: bool,
) {
    if state.preview_cover {
        let title = if course.title.trim().is_empty() {
            crate::tl!("Untitled course")
        } else {
            course.title.as_str()
        };
        ui.vertical_centered(|ui| {
            ui.add_space(28.0);
            ui.label(
                egui::RichText::new(title)
                    .color(slide_fg)
                    .size(coursecraft_render::SIZE_HEADING),
            );
            if let Some(cover) = course.player.cover.as_deref() {
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(cover)
                            .color(slide_fg)
                            .size(coursecraft_render::SIZE_SMALL),
                    )
                    .truncate(),
                );
            }
            ui.add_space(10.0);
            let play_fg = contrast_bw(accent);
            egui::Frame::new()
                .fill(accent)
                .corner_radius(CornerRadius::same(4))
                .inner_margin(egui::Margin::symmetric(14, 6))
                .show(ui, |ui| {
                    ui.label(
                        egui::RichText::new(course.chrome_string("startCourse"))
                            .color(play_fg)
                            .strong(),
                    );
                });
        });
        return;
    }

    if course.player.show_captions && course.player.caption_style.position == CaptionPosition::Top {
        show_preview_caption(ui, course);
        ui.add_space(3.0);
    }

    let first_slide = course
        .scenes
        .first()
        .and_then(|s| s.slides.first())
        .map(|s| {
            if s.title.trim().is_empty() {
                s.id.as_str()
            } else {
                s.title.as_str()
            }
        })
        .unwrap_or_else(|| crate::tl!("Slide 1"));
    ui.add(
        egui::Label::new(
            egui::RichText::new(first_slide)
                .color(slide_fg)
                .strong()
                .size(coursecraft_render::SIZE_BODY_STRONG),
        )
        .truncate(),
    );
    ui.add_space(3.0);

    if show_classic_drawer {
        egui::Frame::new()
            .fill(chrome.drawer_bg)
            .stroke(Stroke::new(1.0, chrome.drawer_tertiary))
            .corner_radius(CornerRadius::same(4))
            .inner_margin(egui::Margin::same(4))
            .show(ui, |ui| {
                show_preview_drawer_contents(ui, course, chrome, state.preview_drawer);
            });
    }

    if course.player.show_captions
        && course.player.caption_style.position == CaptionPosition::Bottom
    {
        ui.add_space(3.0);
        show_preview_caption(ui, course);
    }
}

fn show_preview_caption(ui: &mut egui::Ui, course: &Course) {
    let style = &course.player.caption_style;
    let base_bg =
        coursecraft_render::parse_color(&coursecraft_course::Color(style.background_color.clone()))
            .unwrap_or(egui::Color32::BLACK);
    let alpha = (f32::from(style.background_opacity.min(100)) * 2.55).round() as u8;
    let cap_bg =
        egui::Color32::from_rgba_unmultiplied(base_bg.r(), base_bg.g(), base_bg.b(), alpha);
    let cap_fg =
        coursecraft_render::parse_color(&coursecraft_course::Color(style.text_color.clone()))
            .unwrap_or(egui::Color32::WHITE);
    egui::Frame::new()
        .fill(cap_bg)
        .corner_radius(CornerRadius::same(3))
        .inner_margin(egui::Margin::symmetric(8, 3))
        .show(ui, |ui| {
            ui.add(
                egui::Label::new(
                    egui::RichText::new(crate::tl!("Sample closed caption text"))
                        .color(cap_fg)
                        .size(coursecraft_render::SIZE_SMALL),
                )
                .truncate(),
            );
        });
}

fn show_preview_drawer_contents(
    ui: &mut egui::Ui,
    course: &Course,
    chrome: ChromePalette,
    tab: PreviewDrawerTab,
) {
    ui.label(
        egui::RichText::new(tab.label(course))
            .color(chrome.drawer_text)
            .strong()
            .size(coursecraft_render::SIZE_SMALL),
    );
    ui.add_space(3.0);
    match tab {
        PreviewDrawerTab::Menu => {
            let mut shown = 0usize;
            for scene in &course.scenes {
                for slide in &scene.slides {
                    if slide.hide_from_menu {
                        continue;
                    }
                    let title = if slide.title.trim().is_empty() {
                        slide.id.as_str()
                    } else {
                        slide.title.as_str()
                    };
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(format!("• {title}"))
                                .color(chrome.drawer_secondary)
                                .size(coursecraft_render::SIZE_SMALL),
                        )
                        .truncate(),
                    );
                    shown += 1;
                    if shown >= 3 {
                        return;
                    }
                }
            }
            if shown == 0 {
                ui.label(
                    egui::RichText::new(crate::tl!("No visible slides"))
                        .color(chrome.drawer_tertiary)
                        .size(coursecraft_render::SIZE_SMALL),
                );
            }
        }
        PreviewDrawerTab::Resources => {
            if course.resources.is_empty() {
                ui.label(
                    egui::RichText::new(crate::tl!("No resources"))
                        .color(chrome.drawer_tertiary)
                        .size(coursecraft_render::SIZE_SMALL),
                );
            } else {
                for res in course.resources.iter().take(4) {
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(format!("• {}", res.title))
                                .color(chrome.drawer_secondary)
                                .size(coursecraft_render::SIZE_SMALL),
                        )
                        .truncate(),
                    );
                }
            }
        }
        PreviewDrawerTab::Glossary => {
            if course.glossary.is_empty() {
                ui.label(
                    egui::RichText::new(crate::tl!("No glossary terms"))
                        .color(chrome.drawer_tertiary)
                        .size(coursecraft_render::SIZE_SMALL),
                );
            } else {
                for entry in course.glossary.iter().take(4) {
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(format!("• {}", entry.term))
                                .color(chrome.drawer_secondary)
                                .size(coursecraft_render::SIZE_SMALL),
                        )
                        .truncate(),
                    );
                }
            }
        }
        PreviewDrawerTab::Notes => {
            let notes = course
                .scenes
                .first()
                .and_then(|s| s.slides.first())
                .map(|s| s.notes.trim())
                .filter(|n| !n.is_empty())
                .unwrap_or_else(|| course.chrome_string("transcriptEmpty"));
            let snippet = preview_notes_snippet(notes, 100);
            ui.add(
                egui::Label::new(
                    egui::RichText::new(snippet)
                        .color(chrome.drawer_secondary)
                        .size(coursecraft_render::SIZE_SMALL),
                )
                .truncate(),
            );
        }
    }
}

fn preview_notes_snippet(notes: &str, max_chars: usize) -> String {
    let mut out = String::new();
    let mut count = 0usize;
    let mut truncated = false;
    for word in notes.split_whitespace() {
        if count > 0 {
            if count >= max_chars {
                truncated = true;
                break;
            }
            out.push(' ');
            count = count.saturating_add(1);
        }
        for ch in word.chars() {
            if count >= max_chars {
                truncated = true;
                break;
            }
            out.push(ch);
            count = count.saturating_add(1);
        }
        if truncated {
            break;
        }
    }
    if truncated {
        out.push('…');
    }
    out
}

fn show_preview_bar(
    ui: &mut egui::Ui,
    course: &Course,
    bar_bg: egui::Color32,
    bar_fg: egui::Color32,
    accent: egui::Color32,
    max_w: f32,
) {
    egui::Frame::new()
        .fill(bar_bg)
        .corner_radius(CornerRadius::same(4))
        .inner_margin(egui::Margin::symmetric(8, 3))
        .show(ui, |ui| {
            ui.spacing_mut().interact_size.y = 14.0;
            ui.spacing_mut().item_spacing.y = 1.0;
            ui.set_width((max_w - 16.0).max(80.0));
            ui.set_max_width((max_w - 16.0).max(80.0));
            if course.player.logo.is_some() || course.player.show_title {
                ui.horizontal(|ui| {
                    if course.player.logo.is_some() {
                        ui.label(
                            egui::RichText::new(crate::tl!("[Logo]"))
                                .color(bar_fg)
                                .size(coursecraft_render::SIZE_SMALL),
                        );
                    }
                    if course.player.show_title {
                        let title = if course.title.trim().is_empty() {
                            crate::tl!("Course")
                        } else {
                            course.title.as_str()
                        };
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(title)
                                    .color(bar_fg)
                                    .strong()
                                    .size(coursecraft_render::SIZE_SMALL),
                            )
                            .truncate(),
                        );
                    }
                });
            }
            ui.horizontal(|ui| {
                if course.player.show_menu && course.player.layout == PlayerLayout::Classic {
                    ui.label(
                        egui::RichText::new(course.chrome_string("tabMenu"))
                            .color(bar_fg)
                            .size(coursecraft_render::SIZE_SMALL),
                    );
                }
                if course.player.show_seekbar {
                    let (bar_rect, _) =
                        ui.allocate_exact_size(egui::vec2(38.0, 6.0), egui::Sense::hover());
                    let painter = ui.painter();
                    painter.rect_filled(
                        bar_rect,
                        CornerRadius::same(3),
                        bar_fg.gamma_multiply(0.25),
                    );
                    let fill_rect = egui::Rect::from_min_size(
                        bar_rect.min,
                        egui::vec2(bar_rect.width() * 0.45, bar_rect.height()),
                    );
                    painter.rect_filled(fill_rect, CornerRadius::same(3), accent);
                    if course.player.seekbar != SeekbarBehaviour::Free {
                        painter.rect_stroke(
                            bar_rect,
                            CornerRadius::same(3),
                            Stroke::new(1.0, bar_fg.gamma_multiply(0.6)),
                            StrokeKind::Outside,
                        );
                    }
                }
                if course.player.show_speed {
                    ui.label(
                        egui::RichText::new(crate::tl!("1x"))
                            .color(bar_fg)
                            .size(coursecraft_render::SIZE_SMALL),
                    );
                }
                if course.player.show_volume {
                    ui.label(
                        egui::RichText::new(crate::tl!("Vol"))
                            .color(bar_fg)
                            .size(coursecraft_render::SIZE_SMALL),
                    );
                }
                if course.player.show_captions {
                    ui.label(
                        egui::RichText::new(crate::tl!("CC"))
                            .color(bar_fg)
                            .size(coursecraft_render::SIZE_SMALL),
                    );
                }
                if course.player.show_fullscreen {
                    ui.label(
                        egui::RichText::new(crate::tl!("FS"))
                            .color(bar_fg)
                            .size(coursecraft_render::SIZE_SMALL),
                    );
                }
            });
            if course.player.show_submit {
                ui.label(
                    egui::RichText::new(course.chrome_string("submit"))
                        .color(bar_fg)
                        .strong()
                        .size(coursecraft_render::SIZE_SMALL),
                );
            }
            if course.player.show_nav {
                ui.horizontal(|ui| {
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(course.chrome_string("previousSlide"))
                                .color(bar_fg)
                                .size(coursecraft_render::SIZE_SMALL),
                        )
                        .truncate(),
                    );
                    ui.label(
                        egui::RichText::new("·")
                            .color(bar_fg)
                            .size(coursecraft_render::SIZE_SMALL),
                    );
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(course.chrome_string("nextSlide"))
                                .color(bar_fg)
                                .size(coursecraft_render::SIZE_SMALL),
                        )
                        .truncate(),
                    );
                });
            }
        });
}

fn contrast_bw(color: egui::Color32) -> egui::Color32 {
    if (u32::from(color.r()) * 299 + u32::from(color.g()) * 587 + u32::from(color.b()) * 114)
        > 150_000
    {
        egui::Color32::BLACK
    } else {
        egui::Color32::WHITE
    }
}
