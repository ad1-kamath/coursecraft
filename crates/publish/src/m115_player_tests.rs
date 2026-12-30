//! A web player built from other sources stops the publish.

use std::sync::Arc;

use crate::{MIN_PLAYER_WASM, PackageFile, is_other_player};

fn player(marker: &str) -> [PackageFile; 1] {
    let mut bytes = b"\0asm".to_vec();
    bytes.extend_from_slice(marker.as_bytes());
    bytes.resize(MIN_PLAYER_WASM, 0);
    [PackageFile {
        path: "player_bg.wasm".to_owned(),
        bytes: Arc::from(bytes),
    }]
}

#[test]
fn a_player_from_other_sources_is_told_from_a_matching_one() {
    assert!(!is_other_player(&player(coursecraft_course::FORMAT_STAMP)));
    assert!(is_other_player(&player("coursecraft-format:0.0.1:0;")));
    assert!(is_other_player(&player("")));
}
