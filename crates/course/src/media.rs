//! Canonical read-only media reference traversal for a [`Course`], [`Slide`],
//! or [`Object`].
//!
//! All media-bearing model fields live in one place here so callers
//! (`course::media_references`, publishing, the editor, and the player) share a
//! single authoritative walk and never drift when new media fields are added.

use std::collections::BTreeSet;
use std::fmt::Write as _;

use crate::{
    Course, FillStyle, Layer, Object, ObjectKind, QuestionBank, ResourceTarget, Slide,
    StateExtraKind, WebSource,
};

/// Percent-encode a relative URL path per RFC 3986.
///
/// Keeps ASCII unreserved bytes (`A–Z`, `a–z`, `0–9`, `-`, `.`, `_`, `~`) and
/// `/` path separators unchanged, and encodes every other UTF-8 byte as
/// uppercase `%XX`.
#[must_use]
pub fn percent_encode_url_path(path: &str) -> String {
    let mut out = String::with_capacity(path.len());
    for &b in path.as_bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~' | b'/') {
            out.push(char::from(b));
        } else {
            let _ = write!(out, "%{b:02X}");
        }
    }
    out
}

/// Build a `media/...` URL from a relative media path, percent-encoding each
/// `/`-separated segment per RFC 3986.
#[must_use]
pub fn media_url(src: &str) -> String {
    format!("media/{}", percent_encode_url_path(src))
}

/// Which course containers [`visit_course_media`] traverses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaScope {
    /// Publishable containers only: course-level media, scenes, masters, and
    /// banks. Templates and the feedback layouts are authoring-only and excluded.
    Publishable,
    /// All containers, including authoring-only templates and feedback layouts.
    AllIncludingTemplates,
}

/// The model slot that references a media path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaRole {
    Image,
    PictureFill,
    StateImage,
    StateExtraImage,
    VideoPoster,
    Lottie,
    Audio,
    Video,
    Caption,
    WebFolder,
    Font,
    BackgroundAudio,
    PlayerLogo,
    PlayerCover,
    ResourceFile,
    CursorPicture,
    /// A picture drawn with a question answer.
    ChoicePicture,
}

impl MediaRole {
    /// Whether the web player prefetches this role as a still image texture.
    #[must_use]
    pub const fn is_player_image(self) -> bool {
        matches!(
            self,
            Self::Image
                | Self::PictureFill
                | Self::StateImage
                | Self::StateExtraImage
                | Self::VideoPoster
                | Self::CursorPicture
                | Self::ChoicePicture
        )
    }

    /// Whether the web player fetches this role through its in-memory LRU
    /// media cache (images plus Lottie JSON and caption tracks; excludes
    /// streamed audio/video sources and iframe web folders).
    #[must_use]
    pub const fn is_player_fetched(self) -> bool {
        self.is_player_image() || matches!(self, Self::Lottie | Self::Caption)
    }
}

/// Where a visited slide lives inside its course.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SlideContainer<'a> {
    /// A playable slide in a scene, with its 1-based play-order number.
    SceneSlide { number: usize },
    /// A slide master.
    Master,
    /// An authoring-only slide template.
    Template,
    /// The authoring-only feedback layouts slide.
    FeedbackLayouts,
    /// A question slide inside a question bank.
    Bank { bank: &'a QuestionBank },
    /// A slide or object visited standalone outside a course walk.
    Detached,
}

/// The owning model entity of a [`MediaRef`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum MediaOwner<'a> {
    Font {
        family: &'a str,
    },
    BackgroundAudio,
    PlayerLogo,
    PlayerCover,
    Resource {
        id: &'a str,
        title: &'a str,
    },
    /// Course-wide default shape picture fill (`editor.default_shape`).
    DefaultShape,
    /// A slide's (or master's) picture `background_fill`.
    SlideBackground {
        container: SlideContainer<'a>,
        slide: &'a Slide,
    },
    /// A slide's custom cursor picture.
    SlideCursor {
        container: SlideContainer<'a>,
        slide: &'a Slide,
    },
    /// The picture of one answer of a slide's question.
    ChoicePicture {
        container: SlideContainer<'a>,
        slide: &'a Slide,
        choice: &'a crate::Choice,
    },
    Object {
        container: SlideContainer<'a>,
        slide: Option<&'a Slide>,
        layer: Option<&'a Layer>,
        object: &'a Object,
        state_name: Option<&'a str>,
    },
}

/// A single media reference discovered by [`visit_course_media`],
/// [`visit_slide_media`], or [`visit_object_media`].
///
/// Populated slots with an empty `src` (`""`) are still emitted so callers
/// with strict path validation (such as publishing) can report them; callers
/// that ignore empty slots should filter `!r.src.is_empty()`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MediaRef<'a> {
    pub src: &'a str,
    pub role: MediaRole,
    pub owner: MediaOwner<'a>,
    /// Entry file name inside a web folder; present only when
    /// `role == MediaRole::WebFolder`.
    pub web_entry: Option<&'a str>,
}

/// Visit every media reference in `course` in canonical order:
/// `fonts`, `background_audio`, `player.logo`, `player.cover`, file `resources`, `scenes`
/// (play order, 1-based), `masters`, `templates` (only for
/// [`MediaScope::AllIncludingTemplates`]), and `banks`.
pub fn visit_course_media<'a>(
    course: &'a Course,
    scope: MediaScope,
    visit: &mut dyn FnMut(MediaRef<'a>),
) {
    for face in &course.fonts {
        visit(MediaRef {
            src: &face.src,
            role: MediaRole::Font,
            owner: MediaOwner::Font {
                family: &face.family,
            },
            web_entry: None,
        });
    }
    if let Some(audio) = &course.background_audio {
        visit(MediaRef {
            src: &audio.src,
            role: MediaRole::BackgroundAudio,
            owner: MediaOwner::BackgroundAudio,
            web_entry: None,
        });
    }
    if let Some(logo) = &course.player.logo {
        visit(MediaRef {
            src: logo,
            role: MediaRole::PlayerLogo,
            owner: MediaOwner::PlayerLogo,
            web_entry: None,
        });
    }
    if let Some(cover) = &course.player.cover {
        visit(MediaRef {
            src: cover,
            role: MediaRole::PlayerCover,
            owner: MediaOwner::PlayerCover,
            web_entry: None,
        });
    }
    for resource in &course.resources {
        if let ResourceTarget::File { src } = &resource.target {
            visit(MediaRef {
                src,
                role: MediaRole::ResourceFile,
                owner: MediaOwner::Resource {
                    id: &resource.id,
                    title: &resource.title,
                },
                web_entry: None,
            });
        }
    }
    if scope == MediaScope::AllIncludingTemplates
        && let Some(default_shape) = &course.editor.default_shape
        && let Some(FillStyle::Picture { src, .. }) = &default_shape.fill_style
    {
        visit(MediaRef {
            src,
            role: MediaRole::PictureFill,
            owner: MediaOwner::DefaultShape,
            web_entry: None,
        });
    }
    let mut number = 0usize;
    for scene in &course.scenes {
        for slide in &scene.slides {
            number = number.saturating_add(1);
            visit_slide_with_container(slide, SlideContainer::SceneSlide { number }, visit);
        }
    }
    for master in &course.masters {
        visit_slide_with_container(master, SlideContainer::Master, visit);
    }
    if scope == MediaScope::AllIncludingTemplates {
        for template in &course.templates {
            visit_slide_with_container(template, SlideContainer::Template, visit);
        }
        if let Some(layouts) = &course.feedback_layouts {
            visit_slide_with_container(layouts, SlideContainer::FeedbackLayouts, visit);
        }
    }
    for bank in &course.banks {
        for slide in &bank.slides {
            visit_slide_with_container(slide, SlideContainer::Bank { bank }, visit);
        }
    }
}

/// The media a save must keep: `(files, web_prefixes)`.
///
/// `files` holds every referenced single file key (the raw `src`, non-blank, not a
/// remote `http://` or `https://` URL). `web_prefixes` holds one `web/<name>/`
/// prefix (with its trailing `/`) for each referenced web folder, in first-seen
/// order without repeats. Every master, template, bank, state and resource is
/// included.
#[must_use]
pub fn referenced_media_keys(course: &Course) -> (BTreeSet<String>, Vec<String>) {
    let mut files = BTreeSet::new();
    let mut prefixes: Vec<String> = Vec::new();
    visit_course_media(course, MediaScope::AllIncludingTemplates, &mut |r| {
        // Keys are the raw `src`, as drawing, publish and the editor use them;
        // `trim` only decides whether a slot is empty.
        let src = r.src;
        let blank = src.trim().is_empty();
        if r.role == MediaRole::WebFolder {
            let prefix = format!("{}/", src.trim_end_matches('/'));
            if !blank && !prefixes.contains(&prefix) {
                prefixes.push(prefix);
            }
            return;
        }
        if blank || src.starts_with("http://") || src.starts_with("https://") {
            return;
        }
        files.insert(src.to_owned());
    });
    (files, prefixes)
}

/// The licence keys a save keeps with the course fonts: `fonts/<dir>/OFL.txt` for each
/// font whose `src` is `fonts/<dir>/<file>` (open-licence faces added on import keep
/// their licence beside them). Nothing references a licence, and it is optional: a
/// caller keeps it only when the media hold it, and never reports it missing.
#[must_use]
pub fn font_licence_keys(course: &Course) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for font in &course.fonts {
        let mut parts = font.src.split('/');
        if let (Some("fonts"), Some(dir), Some(file), None) =
            (parts.next(), parts.next(), parts.next(), parts.next())
            && !dir.trim().is_empty()
            && !file.is_empty()
            && dir != "."
            && dir != ".."
        {
            out.insert(format!("fonts/{dir}/OFL.txt"));
        }
    }
    out
}

/// Optional transcript sidecar keys for every audio/video reference:
/// `<src>.transcript.json` when [`crate::transcript_sidecar_src`] accepts `src`.
/// Callers keep a sidecar only when the media hold it and never report it missing.
#[must_use]
pub fn transcript_sidecar_keys(course: &Course) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    visit_course_media(course, MediaScope::AllIncludingTemplates, &mut |r| {
        if matches!(r.role, MediaRole::Audio | MediaRole::Video)
            && let Some(key) = crate::transcript_sidecar_src(r.src)
        {
            out.insert(key);
        }
    });
    out
}

/// Visit every media reference on a single `slide` (its picture background, base
/// objects, then each layer's objects) with [`SlideContainer::Detached`] and `slide: Some(slide)`.
pub fn visit_slide_media<'a>(slide: &'a Slide, visit: &mut dyn FnMut(MediaRef<'a>)) {
    visit_slide_with_container(slide, SlideContainer::Detached, visit);
}

/// Visit every media reference on a single `object` (its kind, states, and
/// state extras) with [`SlideContainer::Detached`] and `slide: None`.
pub fn visit_object_media<'a>(object: &'a Object, visit: &mut dyn FnMut(MediaRef<'a>)) {
    visit_object_with_owner(object, SlideContainer::Detached, None, None, visit);
}

fn visit_slide_with_container<'a>(
    slide: &'a Slide,
    container: SlideContainer<'a>,
    visit: &mut dyn FnMut(MediaRef<'a>),
) {
    if let Some(src) = slide
        .background_fill
        .as_ref()
        .and_then(crate::FillStyle::picture_src)
    {
        visit(MediaRef {
            src,
            role: MediaRole::PictureFill,
            owner: MediaOwner::SlideBackground { container, slide },
            web_entry: None,
        });
    }
    if let Some(src) = slide
        .cursor
        .as_ref()
        .and_then(crate::SlideCursor::picture_src)
    {
        visit(MediaRef {
            src,
            role: MediaRole::CursorPicture,
            owner: MediaOwner::SlideCursor { container, slide },
            web_entry: None,
        });
    }
    if let Some(question) = &slide.question {
        for choice in &question.choices {
            if let Some(picture) = &choice.picture {
                visit(MediaRef {
                    src: &picture.src,
                    role: MediaRole::ChoicePicture,
                    owner: MediaOwner::ChoicePicture {
                        container,
                        slide,
                        choice,
                    },
                    web_entry: None,
                });
            }
        }
    }
    for object in &slide.objects {
        visit_object_with_owner(object, container, Some(slide), None, visit);
    }
    for layer in &slide.layers {
        for object in &layer.objects {
            visit_object_with_owner(object, container, Some(slide), Some(layer), visit);
        }
    }
}

fn visit_object_with_owner<'a>(
    object: &'a Object,
    container: SlideContainer<'a>,
    slide: Option<&'a Slide>,
    layer: Option<&'a Layer>,
    visit: &mut dyn FnMut(MediaRef<'a>),
) {
    // A master placeholder never draws or plays, whatever its underlying
    // kind carries: it contributes no media to package, prefetch or list.
    if object.is_placeholder() {
        return;
    }
    let base_owner = MediaOwner::Object {
        container,
        slide,
        layer,
        object,
        state_name: None,
    };
    match &object.kind {
        ObjectKind::Image { src, .. } => {
            visit(MediaRef {
                src,
                role: MediaRole::Image,
                owner: base_owner,
                web_entry: None,
            });
        }
        ObjectKind::Lottie { src, .. } => {
            visit(MediaRef {
                src,
                role: MediaRole::Lottie,
                owner: base_owner,
                web_entry: None,
            });
        }
        ObjectKind::Audio { src, captions, .. } => {
            visit(MediaRef {
                src,
                role: MediaRole::Audio,
                owner: base_owner,
                web_entry: None,
            });
            if let Some(captions) = captions {
                visit(MediaRef {
                    src: captions,
                    role: MediaRole::Caption,
                    owner: base_owner,
                    web_entry: None,
                });
            }
        }
        ObjectKind::Video {
            src,
            captions,
            poster,
            ..
        } => {
            visit(MediaRef {
                src,
                role: MediaRole::Video,
                owner: base_owner,
                web_entry: None,
            });
            if let Some(captions) = captions {
                visit(MediaRef {
                    src: captions,
                    role: MediaRole::Caption,
                    owner: base_owner,
                    web_entry: None,
                });
            }
            if let Some(poster) = poster {
                visit(MediaRef {
                    src: poster,
                    role: MediaRole::VideoPoster,
                    owner: base_owner,
                    web_entry: None,
                });
            }
        }
        ObjectKind::Shape { fill_style, .. } | ObjectKind::Button { fill_style, .. } => {
            if let Some(src) = fill_style.as_ref().and_then(FillStyle::picture_src) {
                visit(MediaRef {
                    src,
                    role: MediaRole::PictureFill,
                    owner: base_owner,
                    web_entry: None,
                });
            }
        }
        ObjectKind::Path { path } => {
            if let Some(src) = path.fill_style.as_ref().and_then(FillStyle::picture_src) {
                visit(MediaRef {
                    src,
                    role: MediaRole::PictureFill,
                    owner: base_owner,
                    web_entry: None,
                });
            }
        }
        ObjectKind::Web {
            source: WebSource::Folder { path, entry },
            ..
        } => {
            visit(MediaRef {
                src: path,
                role: MediaRole::WebFolder,
                owner: base_owner,
                web_entry: Some(entry),
            });
        }
        _ => {}
    }

    for state in &object.states {
        let state_owner = MediaOwner::Object {
            container,
            slide,
            layer,
            object,
            state_name: Some(state.name.as_str()),
        };
        if let Some(src) = &state.src {
            // Whitespace around a state image is ignored, as the renderer does.
            visit(MediaRef {
                src: src.trim(),
                role: MediaRole::StateImage,
                owner: state_owner,
                web_entry: None,
            });
        }
        if let Some(src) = state.fill_style.as_ref().and_then(FillStyle::picture_src) {
            visit(MediaRef {
                src,
                role: MediaRole::PictureFill,
                owner: state_owner,
                web_entry: None,
            });
        }
        for extra in &state.extras {
            let extra_src = match &extra.kind {
                StateExtraKind::Image { src, .. } => Some(src.as_str()),
                StateExtraKind::Shape { fill_style, .. } => {
                    fill_style.as_ref().and_then(FillStyle::picture_src)
                }
                StateExtraKind::Path { path } => {
                    path.fill_style.as_ref().and_then(FillStyle::picture_src)
                }
                StateExtraKind::Text { .. } => None,
            };
            if let Some(src) = extra_src {
                visit(MediaRef {
                    src,
                    role: MediaRole::StateExtraImage,
                    owner: state_owner,
                    web_entry: None,
                });
            }
        }
    }
}
