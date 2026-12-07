//! What a published-package read refuses to exceed. Anything past a limit is left out and gets
//! one note.

/// Largest `data.js` file, in bytes.
pub(crate) const MAX_DATA_BYTES: u64 = 64 * 1024 * 1024;
/// Largest single slide file, in bytes.
pub(crate) const MAX_SLIDE_BYTES: u64 = 32 * 1024 * 1024;
/// Largest `paths.js` file, in bytes.
pub(crate) const MAX_PATHS_BYTES: u64 = 64 * 1024 * 1024;

/// Most layers read from one slide, besides the base layer.
pub(crate) const MAX_LAYERS_PER_SLIDE: usize = 500;
/// Most objects read from one slide, nested groups included.
#[allow(dead_code)] // Used by the rebuild (later M78 tasks).
pub(crate) const MAX_OBJECTS_PER_SLIDE: usize = 4_000;
/// Deepest expansion of action groups inside action groups.
#[allow(dead_code)] // Used by the rebuild (later M78 tasks).
pub(crate) const MAX_ACTION_DEPTH: usize = 16;
/// Most triggers read from one slide.
#[allow(dead_code)] // Used by the rebuild (later M78 tasks).
pub(crate) const MAX_TRIGGERS_PER_SLIDE: usize = 2_000;
/// Most paths read from one shape.
#[allow(dead_code)] // Used by the rebuild (later M78 tasks).
pub(crate) const MAX_SHAPE_PATHS: usize = 200;
/// Most points kept in one path (the course limit).
#[allow(dead_code)] // Used by the rebuild (later M78 tasks).
pub(crate) const MAX_PATH_POINTS: usize = 2_000;

/// The byte caps [`super::read_with`] applies, so tests can use small ones.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Caps {
    pub(crate) data: u64,
    pub(crate) slide: u64,
    pub(crate) paths: u64,
}

impl Default for Caps {
    fn default() -> Self {
        Self {
            data: MAX_DATA_BYTES,
            slide: MAX_SLIDE_BYTES,
            paths: MAX_PATHS_BYTES,
        }
    }
}
