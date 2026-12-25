//! Course settings › General › Output quality: the preset combo, the package size estimate
//! and one row of codec knobs per media kind. Edits become `course.set_publish_settings
//! {output}`; the caller dispatches the value this section returns.

use crate::dialog::Form;
use coursecraft_codecs::{
    AudioCodec, Channels, MaxSide, OutputQuality, PictureCodec, Preset, VideoCodec, VideoQuality,
};

/// Why the video row is disabled in the web editor.
const VIDEO_NEEDS_NATIVE: &str = "Video re-encoding needs the desktop app or the CLI";

/// The package size estimate, recomputed only when the settings, the course or the media
/// list change.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct EstimateCache {
    /// Settings, media list generation and course revision the sizes were computed for.
    key: Option<(OutputQuality, u64, u64)>,
    /// Bytes before and after re-encoding.
    sizes: (u64, u64),
    /// How many times the estimate was computed (tests check it is not every frame).
    pub computed: u64,
}

impl EstimateCache {
    fn get(&self, q: OutputQuality, generation: u64, revision: u64) -> Option<(u64, u64)> {
        (self.key == Some((q, generation, revision))).then_some(self.sizes)
    }
}

/// One entry of a combo: its value, its label and an optional hover text.
struct Choice<T> {
    value: T,
    label: String,
    hover: Option<&'static str>,
}

fn choice<T>(value: T, label: impl Into<String>) -> Choice<T> {
    Choice {
        value,
        label: label.into(),
        hover: None,
    }
}

fn choice_hover<T>(value: T, label: impl Into<String>, hover: &'static str) -> Choice<T> {
    Choice {
        value,
        label: label.into(),
        hover: Some(hover),
    }
}

/// A combo of `choices`; returns the value picked this frame, if it differs from `current`.
/// `fallback` labels a current value that is not among the choices (set from the CLI).
fn combo<T: Copy + PartialEq>(
    ui: &mut egui::Ui,
    caption: &str,
    id: &str,
    current: T,
    choices: &[Choice<T>],
    fallback: impl FnOnce() -> String,
) -> Option<T> {
    let selected = choices.iter().find(|c| c.value == current);
    let text = selected.map_or_else(fallback, |c| c.label.clone());
    let mut picked = None;
    let combo_width = text_width(ui, &text) + 32.0;
    keep_together(
        ui,
        caption,
        combo_width.max(crate::widgets::COMBO_MIN_WIDTH),
    );
    let response = crate::widgets::styled_combo(ui, id, 80.0)
        .selected_text(text)
        .show_ui(ui, |ui| {
            for c in choices {
                let r = ui.selectable_label(c.value == current, c.label.as_str());
                let r = match c.hover {
                    Some(hover) => r.on_hover_text(crate::tl!(hover)),
                    None => r,
                };
                if r.clicked() && c.value != current {
                    picked = Some(c.value);
                }
            }
        });
    if let Some(hover) = selected.and_then(|c| c.hover) {
        response.response.on_hover_text(crate::tl!(hover));
    }
    picked
}

fn kbps_label(n: u32) -> String {
    craft_i18n::fmt(crate::tl!("{n} kbit/s"), &[("n", n.to_string().as_str())])
}

fn height_label(n: u32) -> String {
    craft_i18n::fmt(crate::tl!("{n}p"), &[("n", n.to_string().as_str())])
}

fn slide_times_label(n: u8) -> String {
    craft_i18n::fmt(crate::tl!("{n}× slide"), &[("n", n.to_string().as_str())])
}

fn sample_rate_label(hz: u32) -> String {
    let khz = f64::from(hz) / 1000.0;
    let text = if hz.is_multiple_of(1000) {
        format!("{khz:.0}")
    } else {
        format!("{khz:.1}")
    };
    craft_i18n::fmt(crate::tl!("{n} kHz"), &[("n", text.as_str())])
}

pub(crate) fn preset_label(p: Preset) -> &'static str {
    match p {
        Preset::Original => crate::tl!("Original"),
        Preset::High => crate::tl!("High"),
        Preset::Standard => crate::tl!("Standard"),
        Preset::Light => crate::tc!("theme", "Light"),
        Preset::Custom => crate::tl!("Custom"),
    }
}

/// `bytes` as KB, MB or GB with one decimal.
#[must_use]
pub fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    #[allow(clippy::cast_precision_loss)]
    let b = bytes as f64;
    if b >= GB {
        format!("{:.1} GB", b / GB)
    } else if b >= MB {
        format!("{:.1} MB", b / MB)
    } else {
        format!("{:.1} KB", b / KB)
    }
}

fn text_width(ui: &egui::Ui, text: &str) -> f32 {
    let font = egui::TextStyle::Body.resolve(ui.style());
    ui.painter()
        .layout_no_wrap(text.to_owned(), font, egui::Color32::WHITE)
        .size()
        .x
}

/// Draws `caption` for a control `control_width` wide, first starting a new line of the
/// wrapped row when the two would not fit together on this one.
fn keep_together(ui: &mut egui::Ui, caption: &str, control_width: f32) {
    if caption.is_empty() {
        return;
    }
    let spacing = ui.spacing().item_spacing.x;
    let needed = text_width(ui, caption) + spacing + control_width;
    if ui.available_size_before_wrap().x < needed {
        ui.end_row();
    }
    knob_label(ui, caption);
}

/// A knob's caption. It never wraps, so in a wrapped row its rect stays its own width.
fn knob_label(ui: &mut egui::Ui, text: &str) {
    // As tall as the controls, so the caption sits on their middle line.
    let size = egui::vec2(text_width(ui, text), coursecraft_render::CONTROL_COMPACT);
    ui.add_sized(
        size,
        egui::Label::new(text).wrap_mode(egui::TextWrapMode::Extend),
    );
}

/// A small secondary note in place of a kind's knobs.
fn original_note(ui: &mut egui::Ui) {
    ui.add(
        egui::Label::new(
            egui::RichText::new(crate::tl!("Original files"))
                .color(coursecraft_render::palette(ui.ctx()).text_secondary),
        )
        .wrap_mode(egui::TextWrapMode::Extend),
    )
    .on_hover_text(crate::tl!(
        "Publish copies these files as they are in the project."
    ));
}

/// Draws the section. Returns the new settings when the author changed one this frame.
pub(crate) fn output_quality_section(
    ui: &mut egui::Ui,
    form: &Form,
    editor: &mut crate::Editor,
    consume_scroll: bool,
) -> Option<OutputQuality> {
    let state = &mut editor.ui.course_settings;
    let mut q = state.output;
    let mut changed = false;
    let mut commit = false;
    let mut preset_picked = false;

    let heading_resp = ui.heading(crate::tl!("Output quality"));
    // Only the Course settings dialog consumes the scroll request: the
    // Properties panel draws this section earlier in the frame and must
    // leave the flag for the dialog behind it.
    if consume_scroll && state.scroll_to_output {
        state.scroll_to_output = false;
        heading_resp.scroll_to_me(Some(egui::Align::TOP));
    }

    // Preset and estimate.
    form.row(ui, crate::tl!("Preset"), |ui, _| {
        let choices: Vec<Choice<Preset>> = Preset::NAMED
            .into_iter()
            .chain([Preset::Custom])
            .map(|p| choice(p, preset_label(p)))
            .collect();
        if let Some(p) = combo(ui, "", "output_preset", q.preset, &choices, || {
            preset_label(q.preset).to_owned()
        }) {
            q = if p == Preset::Custom {
                OutputQuality {
                    preset: Preset::Custom,
                    ..q
                }
            } else {
                OutputQuality::preset(p)
            };
            preset_picked = true;
            commit = true;
        }
    });
    let generation = editor.media.generation();
    let revision = editor.session.revision;
    let saved = state.output;
    let sizes = match state.estimate.get(saved, generation, revision) {
        Some(sizes) => sizes,
        None => {
            let media = &editor.media;
            let lookup = |src: &str| media.get(src).cloned();
            let sizes =
                coursecraft_publish::estimate_package(&editor.session.course, &lookup, &saved);
            state.estimate.key = Some((saved, generation, revision));
            state.estimate.sizes = sizes;
            state.estimate.computed = state.estimate.computed.wrapping_add(1);
            sizes
        }
    };
    form.row(ui, "", |ui, _| {
        let (before, after) = sizes;
        let text = if after < before {
            craft_i18n::fmt(
                crate::tl!("Package size: {before} → about {after}"),
                &[
                    ("before", format_bytes(before).as_str()),
                    ("after", format_bytes(after).as_str()),
                ],
            )
        } else {
            craft_i18n::fmt(
                crate::tl!("Package size: {size}"),
                &[("size", format_bytes(before).as_str())],
            )
        };
        ui.label(
            egui::RichText::new(text)
                .color(coursecraft_render::palette(ui.ctx()).text_secondary)
                .size(coursecraft_render::SIZE_SMALL),
        )
        .on_hover_text(crate::tl!(
            "A file is kept as it is when re-encoding would not make it smaller. Resources are never re-encoded."
        ));
    });

    // Pictures.
    form.row(ui, crate::tl!("Pictures"), |ui, rem_w| {
        ui.horizontal_wrapped(|ui| {
            let codecs = [
                choice(PictureCodec::Original, crate::tl!("Original")),
                choice_hover(
                    PictureCodec::Jpeg,
                    crate::tl!("JPEG"),
                    "Pictures with transparency never become JPEG",
                ),
                choice_hover(
                    PictureCodec::Webp,
                    crate::tl!("WebP"),
                    "WebP keeps transparency",
                ),
                choice(PictureCodec::Png, crate::tl!("PNG")),
            ];
            if let Some(c) = combo(
                ui,
                crate::tc!("noun", "Format"),
                "output_picture_codec",
                q.pictures.codec,
                &codecs,
                String::new,
            ) {
                q.pictures.codec = c;
                commit = true;
            }
            if q.pictures.codec == PictureCodec::Original {
                original_note(ui);
                return;
            }
            if q.pictures.codec != PictureCodec::Png {
                let slider_width = (rem_w * 0.3).max(80.0);
                keep_together(ui, crate::tl!("Quality"), slider_width + 60.0);
                let response = ui.add_sized(
                    [slider_width, coursecraft_render::CONTROL_COMPACT],
                    egui::Slider::new(
                        &mut q.pictures.quality,
                        coursecraft_course::MIN_IMAGE_QUALITY..=100,
                    )
                    .suffix("%"),
                );
                if response.changed() {
                    changed = true;
                }
                if response.drag_stopped() || response.lost_focus() {
                    commit = true;
                }
            }
            let sides = [
                choice(MaxSide::Original, crate::tl!("Original")),
                choice(MaxSide::SlideTimes(1), slide_times_label(1)),
                choice(MaxSide::SlideTimes(2), slide_times_label(2)),
                choice(MaxSide::SlideTimes(3), slide_times_label(3)),
            ];
            let side = q.pictures.max_side;
            if let Some(s) = combo(
                ui,
                crate::tl!("Longest side"),
                "output_picture_side",
                side,
                &sides,
                || match side {
                    MaxSide::SlideTimes(n) => slide_times_label(n),
                    MaxSide::Original => crate::tl!("Original").to_owned(),
                },
            ) {
                q.pictures.max_side = s;
                commit = true;
            }
        });
    });

    // Video.
    form.row(ui, crate::tl!("Video"), |ui, _| {
        let enabled = !cfg!(target_arch = "wasm32");
        ui.add_enabled_ui(enabled, |ui| {
            ui.horizontal_wrapped(|ui| {
                let codecs = [
                    choice(VideoCodec::Original, crate::tl!("Original")),
                    choice(VideoCodec::H264, crate::tl!("H.264 (MP4)")),
                    choice(VideoCodec::Vp9, crate::tl!("VP9 (WebM)")),
                    choice_hover(
                        VideoCodec::Av1,
                        crate::tl!("AV1 (MP4)"),
                        "AV1 files are small but slow to encode",
                    ),
                ];
                if let Some(c) = combo(
                    ui,
                    crate::tl!("Codec"),
                    "output_video_codec",
                    q.video.codec,
                    &codecs,
                    String::new,
                ) {
                    q.video.codec = c;
                    commit = true;
                }
                if q.video.codec == VideoCodec::Original {
                    original_note(ui);
                    return;
                }
                let qualities = [
                    choice(VideoQuality::Low, crate::tl!("Low")),
                    choice(VideoQuality::Medium, crate::tl!("Medium")),
                    choice(VideoQuality::High, crate::tl!("High")),
                ];
                if let Some(v) = combo(
                    ui,
                    crate::tl!("Quality"),
                    "output_video_quality",
                    q.video.quality,
                    &qualities,
                    String::new,
                ) {
                    q.video.quality = v;
                    commit = true;
                }
                let heights = [
                    choice(None, crate::tl!("Original")),
                    choice(Some(1080), height_label(1080)),
                    choice(Some(720), height_label(720)),
                    choice(Some(540), height_label(540)),
                    choice(Some(360), height_label(360)),
                ];
                let height = q.video.max_height;
                if let Some(h) = combo(
                    ui,
                    crate::tl!("Max resolution"),
                    "output_video_height",
                    height,
                    &heights,
                    || height.map_or_else(|| crate::tl!("Original").to_owned(), height_label),
                ) {
                    q.video.max_height = h;
                    commit = true;
                }
            });
        })
        .response
        .on_disabled_hover_text(crate::tl!(VIDEO_NEEDS_NATIVE));
    });

    // Audio.
    form.row(ui, crate::tl!("Audio"), |ui, _| {
        ui.horizontal_wrapped(|ui| {
            let codecs = [
                choice(AudioCodec::Original, crate::tl!("Original")),
                choice(AudioCodec::Aac, crate::tl!("AAC (M4A)")),
                choice(AudioCodec::Mp3, crate::tl!("MP3")),
                choice_hover(
                    AudioCodec::Opus,
                    crate::tl!("Opus (Ogg)"),
                    "Older Safari versions may not play Opus",
                ),
            ];
            if let Some(c) = combo(
                ui,
                crate::tl!("Codec"),
                "output_audio_codec",
                q.audio.codec,
                &codecs,
                String::new,
            ) {
                q.audio.codec = c;
                commit = true;
            }
            if q.audio.codec == AudioCodec::Original {
                original_note(ui);
                return;
            }
            let rates: Vec<Choice<u32>> = [32, 48, 64, 96, 128, 160, 192, 256]
                .into_iter()
                .map(|n| choice(n, kbps_label(n)))
                .collect();
            let rate = q.audio.bitrate_kbps;
            if let Some(n) = combo(
                ui,
                crate::tl!("Bitrate"),
                "output_audio_bitrate",
                rate,
                &rates,
                || kbps_label(rate),
            ) {
                q.audio.bitrate_kbps = n;
                commit = true;
            }
            let channels = [
                choice(Channels::Keep, crate::tl!("Keep")),
                choice_hover(
                    Channels::MonoWhenVoice,
                    crate::tl!("Mono when voice"),
                    "Sounds whose channels carry the same signal become mono",
                ),
                choice(Channels::Mono, crate::tl!("Mono")),
            ];
            if let Some(c) = combo(
                ui,
                crate::tl!("Channels"),
                "output_audio_channels",
                q.audio.channels,
                &channels,
                String::new,
            ) {
                q.audio.channels = c;
                commit = true;
            }
            let sample_rates = [
                choice(None, crate::tl!("Original")),
                choice(Some(48_000), sample_rate_label(48_000)),
                choice(Some(44_100), sample_rate_label(44_100)),
                choice(Some(32_000), sample_rate_label(32_000)),
                choice(Some(24_000), sample_rate_label(24_000)),
            ];
            let sr = q.audio.sample_rate;
            if let Some(s) = combo(
                ui,
                crate::tl!("Sample rate"),
                "output_audio_rate",
                sr,
                &sample_rates,
                || sr.map_or_else(|| crate::tl!("Original").to_owned(), sample_rate_label),
            ) {
                q.audio.sample_rate = s;
                commit = true;
            }
        });
    });

    let state = &mut editor.ui.course_settings;
    if changed || commit {
        // A preset pick keeps its preset; any other edit names the preset it now matches.
        if !preset_picked {
            q.preset = q.matched_preset();
        }
        state.output = q;
    }
    commit.then_some(q)
}
