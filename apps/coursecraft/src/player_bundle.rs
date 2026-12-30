//! The compiled web player embedded in the desktop editor at build time.
//!
//! `build.rs` writes the list from `target/player-dist`. An empty list means
//! this build has no player, so the Publish dialog can explain what to run.

use coursecraft_publish::PackageFile;

include!(concat!(env!("OUT_DIR"), "/player_bundle.rs"));

/// Whether this build embeds a player.
#[must_use]
pub fn has_player() -> bool {
    !PLAYER_FILES.is_empty()
}

/// Player files embedded at compile time, or an empty list when this build has none.
#[must_use]
pub fn player_files() -> Vec<PackageFile> {
    PLAYER_FILES
        .iter()
        .map(|entry| PackageFile {
            path: entry.0.to_owned(),
            bytes: std::sync::Arc::from(entry.1),
        })
        .collect()
}

/// Bytes the player takes in a published package, packed as Publish packs it. Worked out
/// once, the first time it is asked for.
#[must_use]
pub fn packed_size() -> u64 {
    static SIZE: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
    *SIZE.get_or_init(|| {
        coursecraft_publish::zip_package(&player_files())
            .map_or(0, |zip| u64::try_from(zip.len()).unwrap_or(u64::MAX))
    })
}
