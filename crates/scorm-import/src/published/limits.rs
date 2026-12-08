//! What a published-package read refuses to exceed. Anything past a limit is left out and gets
//! one note.

/// Largest `data.js` file, in bytes.
pub(crate) const MAX_DATA_BYTES: u64 = 64 * 1024 * 1024;
/// Largest single slide file, in bytes.
pub(crate) const MAX_SLIDE_BYTES: u64 = 32 * 1024 * 1024;
/// Largest `paths.js` file, in bytes.
pub(crate) const MAX_PATHS_BYTES: u64 = 64 * 1024 * 1024;
/// Most bytes of slide, vector picture and caption files decoded in one import, all together.
pub(crate) const MAX_DECODED_BYTES: u64 = 256 * 1024 * 1024;

/// Most trigger actions expanded in one import, over all slides.
pub(crate) const MAX_IMPORT_EXPANDED_ACTIONS: usize = 500_000;
/// Most trigger condition nodes read, built and copied in one import, over all slides.
pub(crate) const MAX_IMPORT_CONDITION_NODES: usize = 5_000_000;

/// Most layers read from one slide, besides the base layer.
pub(crate) const MAX_LAYERS_PER_SLIDE: usize = 500;
/// Most objects read from one slide, nested groups included.
pub(crate) const MAX_OBJECTS_PER_SLIDE: usize = 4_000;
/// Deepest expansion of action groups inside action groups.
pub(crate) const MAX_ACTION_DEPTH: usize = 16;
/// Most triggers read from one slide.
pub(crate) const MAX_TRIGGERS_PER_SLIDE: usize = 2_000;
/// Most paths read from one shape.
pub(crate) const MAX_SHAPE_PATHS: usize = 200;
/// Most points kept in one path (the course limit).
pub(crate) const MAX_PATH_POINTS: usize = 2_000;

/// The caps [`super::read_with`] applies, so tests can use small ones.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Caps {
    pub(crate) data: u64,
    pub(crate) slide: u64,
    pub(crate) paths: u64,
    /// Bytes of slide, picture and caption files decoded, all together.
    pub(crate) total: u64,
    /// Most slide records whose files are decoded.
    pub(crate) slides: usize,
}

impl Default for Caps {
    fn default() -> Self {
        Self {
            data: MAX_DATA_BYTES,
            slide: MAX_SLIDE_BYTES,
            paths: MAX_PATHS_BYTES,
            total: MAX_DECODED_BYTES,
            slides: crate::Limits::default().max_slides,
        }
    }
}

/// What is left of the import-wide trigger budgets.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Budgets {
    /// Trigger actions that may still be expanded.
    pub(crate) actions: usize,
    /// Condition nodes that may still be read, built or copied.
    pub(crate) cond_nodes: usize,
    /// Whether one of them ran out.
    pub(crate) spent: bool,
}

impl Default for Budgets {
    fn default() -> Self {
        Self {
            actions: MAX_IMPORT_EXPANDED_ACTIONS,
            cond_nodes: MAX_IMPORT_CONDITION_NODES,
            spent: false,
        }
    }
}

impl Budgets {
    /// The budgets one import starts with. Tests may lower them for their thread.
    pub(crate) fn start() -> Self {
        #[cfg(test)]
        if let Some(b) = TEST_BUDGETS.with(std::cell::Cell::get) {
            return b;
        }
        Self::default()
    }
}

#[cfg(test)]
thread_local! {
    /// Budgets [`Budgets::start`] gives on this test thread instead of the defaults.
    pub(crate) static TEST_BUDGETS: std::cell::Cell<Option<Budgets>> =
        const { std::cell::Cell::new(None) };
}
