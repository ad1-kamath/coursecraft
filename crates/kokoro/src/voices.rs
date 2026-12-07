//! Voice packs: the table of voices CourseCraft offers and the reader for a
//! pack file. A pack is a safetensors file holding one `f32` tensor of style
//! vectors (one row of 256 numbers per input length). The file on disk is
//! treated as hostile: size, dtype and shape are checked before any use.

/// Width of one style vector.
pub const STYLE_DIM: usize = 256;

/// Largest pack file read (the real ones are 522,339 bytes).
pub const MAX_PACK_BYTES: usize = 4 * 1024 * 1024;

/// Most style rows accepted in a pack.
pub const MAX_STYLE_ROWS: usize = 4096;

/// One voice offered to the author.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VoiceInfo {
    /// The id, such as `af_heart`. Also the pack file name without `.safetensors`.
    pub id: String,
    /// The name shown in the list.
    pub label: String,
    /// The model card's overall grade for the voice, such as `A-`.
    pub grade: String,
}

/// The voices CourseCraft offers: `(id, label, grade)`. Grades come from the
/// model card's VOICES.md. Both the id and the file name are fixed here, so a
/// pack in the folder that is not on this list is never offered.
pub const OFFERED: &[(&str, &str, &str)] = &[
    ("af_heart", "Heart (US, female)", "A"),
    ("af_bella", "Bella (US, female)", "A-"),
    ("af_nicole", "Nicole (US, female)", "B-"),
    ("am_michael", "Michael (US, male)", "C+"),
    ("bf_emma", "Emma (UK, female)", "B-"),
    ("bm_george", "George (UK, male)", "C"),
];

/// Why a pack could not be used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackError(pub String);

/// The style vectors of one voice.
#[derive(Debug, Clone, PartialEq)]
pub struct VoicePack {
    rows: usize,
    data: Vec<f32>,
}

impl VoicePack {
    /// Read a pack from the bytes of a `.safetensors` file.
    ///
    /// # Errors
    /// Returns a [`PackError`] when the file is too big, is not safetensors,
    /// does not hold exactly one `f32` tensor, or has the wrong shape.
    pub fn parse(bytes: &[u8]) -> Result<Self, PackError> {
        if bytes.len() > MAX_PACK_BYTES {
            return Err(PackError("The voice file is too large.".to_string()));
        }
        let tensors = safetensors::SafeTensors::deserialize(bytes)
            .map_err(|_| PackError("The voice file is damaged.".to_string()))?;
        let mut all = tensors.iter();
        let (Some((_, view)), None) = (all.next(), all.next()) else {
            return Err(PackError(
                "The voice file has an unexpected layout.".to_string(),
            ));
        };
        if view.dtype() != safetensors::Dtype::F32 {
            return Err(PackError(
                "The voice file has an unexpected number type.".to_string(),
            ));
        }
        let shape = view.shape();
        let last = shape.last().copied().unwrap_or(0);
        let total: usize = shape.iter().product();
        let rows = if last == STYLE_DIM {
            total / STYLE_DIM
        } else {
            0
        };
        if rows == 0 || rows > MAX_STYLE_ROWS || view.data().len() != total.saturating_mul(4) {
            return Err(PackError(
                "The voice file has an unexpected shape.".to_string(),
            ));
        }
        let (words, _) = view.data().as_chunks::<4>();
        let data: Vec<f32> = words
            .iter()
            .map(|b| f32::from_le_bytes(*b))
            .map(|v| if v.is_finite() { v } else { 0.0 })
            .collect();
        Ok(Self { rows, data })
    }

    /// Number of style rows.
    #[must_use]
    pub fn rows(&self) -> usize {
        self.rows
    }

    /// The style vector for an input of `tokens` tokens (the model was
    /// trained to pick the row by length).
    #[must_use]
    pub fn style_for(&self, tokens: usize) -> &[f32] {
        let row = tokens.saturating_sub(1).min(self.rows.saturating_sub(1));
        let start = row * STYLE_DIM;
        self.data.get(start..start + STYLE_DIM).unwrap_or(&[])
    }
}

/// Build the bytes of a one-tensor safetensors file (used by tests here and
/// in the app crate).
#[must_use]
pub fn build_pack_bytes(shape: &[usize], dtype: &str, data: &[u8]) -> Vec<u8> {
    let header = format!(
        "{{\"style\":{{\"dtype\":\"{dtype}\",\"shape\":{shape:?},\"data_offsets\":[0,{}]}}}}",
        data.len()
    );
    let mut out = Vec::new();
    out.extend_from_slice(&(header.len() as u64).to_le_bytes());
    out.extend_from_slice(header.as_bytes());
    out.extend_from_slice(data);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn floats(n: usize) -> Vec<u8> {
        (0..n).flat_map(|i| (i as f32).to_le_bytes()).collect()
    }

    #[test]
    fn reads_a_good_pack_and_picks_rows_by_length() {
        let bytes = build_pack_bytes(&[3, 1, 256], "F32", &floats(3 * 256));
        let pack = VoicePack::parse(&bytes).expect("good pack");
        assert_eq!(pack.rows(), 3);
        assert_eq!(pack.style_for(1)[0], 0.0);
        assert_eq!(pack.style_for(2)[0], 256.0);
        assert_eq!(pack.style_for(999)[0], 512.0);
        assert_eq!(pack.style_for(0).len(), 256);
    }

    #[test]
    fn rejects_bad_packs() {
        assert!(VoicePack::parse(b"").is_err());
        assert!(VoicePack::parse(&[0xff; 64]).is_err());
        let wrong_type = build_pack_bytes(&[1, 1, 256], "F16", &vec![0; 512]);
        assert!(VoicePack::parse(&wrong_type).is_err());
        let wrong_width = build_pack_bytes(&[4, 100], "F32", &floats(400));
        assert!(VoicePack::parse(&wrong_width).is_err());
        let empty = build_pack_bytes(&[0, 256], "F32", &[]);
        assert!(VoicePack::parse(&empty).is_err());
        let huge = vec![0_u8; MAX_PACK_BYTES + 1];
        assert!(VoicePack::parse(&huge).is_err());
    }

    #[test]
    fn non_finite_numbers_become_zero() {
        let mut data = floats(256);
        data[..4].copy_from_slice(&f32::NAN.to_le_bytes());
        let pack = VoicePack::parse(&build_pack_bytes(&[1, 256], "F32", &data)).expect("pack");
        assert_eq!(pack.style_for(1)[0], 0.0);
    }

    #[test]
    fn offered_voices_are_unique_and_safe_file_names() {
        let mut ids: Vec<&str> = OFFERED.iter().map(|v| v.0).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), OFFERED.len());
        assert!(OFFERED
            .iter()
            .all(|v| v.0.chars().all(|c| c.is_ascii_lowercase() || c == '_')));
    }
}
