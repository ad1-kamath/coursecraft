//! CourseCraft control channel (L6).
//!
//! A local JSON-RPC 2.0 protocol that lets scripts and agents drive a running
//! editor (or a headless engine session) through the same engine commands as
//! the UI. Loopback only, token-authenticated. Desktop only: not built for wasm.

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable
)]

mod client;
mod dispatch;
mod host;
mod server;
mod stack;
mod theme_packs;

#[cfg(test)]
mod bughunt_m25_host;
#[cfg(test)]
mod m110_s10_tests;
#[cfg(test)]
mod m69_s2_tests;
#[cfg(test)]
mod tests;

pub use client::{ClientError, ControlClient};
pub use coursecraft_render::MediaSource;
pub use dispatch::{check_write_path, dispatch, encode_base64};
pub use host::{
    CommandInfo, ControlHost, HeadlessHost, HostError, Selection, SessionInfo, default_write_roots,
    resolve_selection, scoped_write_roots,
};
pub use server::{
    ConfigLocation, ControlServer, PORTABLE_DATA_DIR, PORTABLE_MARKER, ServerError, Waker,
    config_dir_from_env, config_location, default_config_dir, is_portable_exe, read_line_capped,
    resolve_config_location,
};
pub use stack::{COMMAND_STACK_BYTES, StackRunError, run_on_command_stack};
pub use theme_packs::{
    PackFiles, PackWords, SavedPack, expand_params, is_theme_command, read_pack, save_pack,
    used_files, wanted_media,
};
