//! m101_t1b: 16 kHz mono decode for transcription.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::{Pcm, decode_mono_resampled, encode_pcm_wav};

fn stereo_wav_48k(secs: u32) -> Vec<u8> {
    let frames = 48_000usize * secs as usize;
    let mut samples = Vec::with_capacity(frames * 2);
    for i in 0..frames {
        let t = i as f32 / 48_000.0;
        let v = 0.5 * (2.0 * std::f32::consts::PI * 440.0 * t).sin();
        samples.push(v);
        samples.push(v);
    }
    encode_pcm_wav(&Pcm {
        sample_rate: 48_000,
        channels: 2,
        samples,
    })
    .expect("encode wav")
}

#[test]
fn m101_t1b_decode_mono_resampled_handles_stereo_48k_and_hostile_bytes() {
    let wav = stereo_wav_48k(1);
    let mono = decode_mono_resampled(&wav, Some("wav"), 16_000, 7200).expect("decode");
    // One second at 16 kHz: the resampler emits the input length scaled by 1/3.
    assert!(
        (15_900..=16_100).contains(&mono.len()),
        "expected about 16000 samples, got {}",
        mono.len()
    );
    assert!(mono.iter().all(|s| s.is_finite() && s.abs() <= 1.0));
    let peak = mono.iter().fold(0.0f32, |m, s| m.max(s.abs()));
    assert!(peak > 0.3, "tone should survive downmix, peak {peak}");

    // Garbage bytes are a clean error, never a panic.
    assert!(decode_mono_resampled(b"not audio at all", Some("wav"), 16_000, 7200).is_err());
    assert!(decode_mono_resampled(&[], None, 16_000, 7200).is_err());

    // Over the caller's duration limit (header-declared) is refused.
    let two_secs = stereo_wav_48k(2);
    assert!(decode_mono_resampled(&two_secs, Some("wav"), 16_000, 1).is_err());

    // A zero target rate is refused.
    assert!(decode_mono_resampled(&wav, Some("wav"), 0, 7200).is_err());

    // Extreme upsampling (> MAX_RATE_RATIO, e.g. 400 Hz -> 16 kHz = 40x) steps cleanly.
    let low_frames = 400usize;
    let low_samples: Vec<f32> = (0..low_frames)
        .map(|i| 0.5 * (2.0 * std::f32::consts::PI * 100.0 * i as f32 / 400.0).sin())
        .collect();
    let low_wav = encode_pcm_wav(&Pcm {
        sample_rate: 400,
        channels: 1,
        samples: low_samples,
    })
    .expect("encode 400 Hz wav");
    let upsampled = decode_mono_resampled(&low_wav, Some("wav"), 16_000, 7200)
        .expect("stepwise upsample 400 Hz -> 16 kHz");
    assert!(
        (15_900..=16_100).contains(&upsampled.len()),
        "expected about 16000 upsampled samples, got {}",
        upsampled.len()
    );
    assert!(upsampled.iter().all(|s| s.is_finite() && s.abs() <= 1.0));
}
