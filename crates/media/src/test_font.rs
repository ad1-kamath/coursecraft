//! Minimal font metadata fixtures shared by the media and publish tests.

pub fn weighted_font(weight: u16, names: &[(u16, &str)]) -> Vec<u8> {
    const OS2_OFFSET: u32 = 44;
    const OS2_LEN: u32 = 78;
    let records: Vec<_> = names
        .iter()
        .map(|(id, name)| {
            (
                *id,
                name.encode_utf16()
                    .flat_map(u16::to_be_bytes)
                    .collect::<Vec<_>>(),
            )
        })
        .collect();
    let count = u16::try_from(records.len()).unwrap();
    let string_offset = 6 + 12 * count;
    let mut strings = Vec::new();
    let mut name_table = Vec::new();
    for value in [0, count, string_offset] {
        name_table.extend(value.to_be_bytes());
    }
    for (id, bytes) in records {
        for value in [
            3,
            1,
            0x0409,
            id,
            u16::try_from(bytes.len()).unwrap(),
            u16::try_from(strings.len()).unwrap(),
        ] {
            name_table.extend(value.to_be_bytes());
        }
        strings.extend(bytes);
    }
    name_table.extend(strings);

    let mut font = Vec::from([0, 1, 0, 0, 0, 2, 0, 0, 0, 0, 0, 0]);
    for (tag, offset, length) in [
        (b"OS/2", OS2_OFFSET, OS2_LEN),
        (
            b"name",
            OS2_OFFSET + OS2_LEN,
            u32::try_from(name_table.len()).unwrap(),
        ),
    ] {
        font.extend(tag);
        font.extend(0u32.to_be_bytes());
        font.extend(offset.to_be_bytes());
        font.extend(length.to_be_bytes());
    }
    for value in [0u16, 0, weight, 5] {
        font.extend(value.to_be_bytes());
    }
    font.resize((OS2_OFFSET + OS2_LEN) as usize, 0);
    font.extend(name_table);
    font
}

#[cfg(not(target_arch = "wasm32"))]
pub struct FontFixtureFolder(pub std::path::PathBuf);

#[cfg(not(target_arch = "wasm32"))]
impl FontFixtureFolder {
    pub fn new(manifest_dir: &str) -> Self {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let folder = std::path::Path::new(manifest_dir)
            .join(format!("m100-fonts-{}-{stamp}", std::process::id()));
        std::fs::create_dir(&folder).unwrap();
        Self(folder)
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl Drop for FontFixtureFolder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
