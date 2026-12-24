//! m109: a sound that starts late in its file keeps the silence before it, wherever it is
//! decoded, measured or encoded for publish.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::io::Cursor;

use craft_audio::aac;
use craft_media::isobmff::{
    Brand, Edit, Mp4Writer, SampleEntry, TrackConfig, WriteSample, WriterOptions,
};

use crate::settings::{AudioCodec, OutputQuality, Preset};
use crate::{
    AudioEditOp, decode_mono_resampled, decode_pcm, edit_audio_bytes, header_duration_ms,
    reencode_audio, reencode_audio_with_cuts,
};

const RATE: u32 = 48_000;

/// `secs` seconds of tone in an MP4 audio file, presented after `delay_ms` of nothing.
fn tone_m4a(secs: u32, delay_ms: u64, bitrate: u32) -> Vec<u8> {
    let mut enc =
        aac::Encoder::new(aac::EncoderConfig::cbr(RATE, 1, bitrate)).expect("aac encoder");
    let priming = i64::from(enc.priming_samples());
    let mut track = TrackConfig::new(SampleEntry::aac(enc.audio_specific_config(), 1, RATE), RATE);
    let mut edits = Vec::new();
    if delay_ms > 0 {
        edits.push(Edit {
            segment_duration: delay_ms,
            media_time: -1,
            media_rate: 0x10000,
        });
    }
    edits.push(Edit {
        segment_duration: u64::from(secs) * 1000,
        media_time: priming,
        media_rate: 0x10000,
    });
    track.edits = edits;
    let mut out = Cursor::new(Vec::new());
    let mut mux = Mp4Writer::new(&mut out, WriterOptions::new(Brand::Mp4)).expect("muxer");
    let id = mux.add_track(track).expect("track");
    let samples: Vec<f32> = (0..secs * RATE)
        .map(|k| {
            (std::f64::consts::TAU * 440.0 * f64::from(k) / f64::from(RATE)).sin() as f32 * 0.4
        })
        .collect();
    let mut units = enc.encode(&[samples.as_slice()]);
    units.extend(enc.flush());
    for unit in &units {
        mux.write_sample(
            id,
            WriteSample {
                data: unit,
                duration: 1024,
                composition_offset: 0,
                is_sync: true,
            },
        )
        .expect("sample");
    }
    mux.finish_faststart().expect("finish");
    out.into_inner()
}

/// Where the first clearly audible sample is, in milliseconds.
fn onset_ms(samples: &[f32], per_second: u64) -> u64 {
    let at = samples
        .iter()
        .position(|s| s.abs() > 0.1)
        .expect("audible sound");
    at as u64 * 1000 / per_second
}

fn near(actual: u64, wanted: u64) -> bool {
    actual.abs_diff(wanted) <= 60
}

#[test]
fn m109_late_sound_keeps_its_silence_when_decoded_and_measured() {
    let late = tone_m4a(3, 1000, 64_000);
    let pcm = decode_pcm(&late, Some("m4a")).expect("decode");
    let onset = onset_ms(&pcm.samples, u64::from(RATE));
    assert!(near(onset, 1000), "decoded sound starts at {onset} ms");
    let decoded_ms = pcm.samples.len() as u64 * 1000 / u64::from(RATE);
    assert!(near(decoded_ms, 4000), "decoded length {decoded_ms} ms");
    let header = header_duration_ms(&late, Some("m4a"))
        .expect("header")
        .expect("known length");
    assert!(
        near(header, decoded_ms),
        "header length {header} ms, decoded {decoded_ms} ms"
    );
    let mono = decode_mono_resampled(&late, Some("m4a"), 16_000, 60).expect("mono");
    let onset = onset_ms(&mono, 16_000);
    assert!(
        near(onset, 1000),
        "transcription sound starts at {onset} ms"
    );
    // The silence counts against the length limit too.
    assert!(decode_mono_resampled(&late, Some("m4a"), 16_000, 3).is_err());
    assert!(decode_mono_resampled(&late, Some("m4a"), 16_000, 1).is_err());
}

#[test]
fn m109_an_ordinary_sound_gains_no_silence() {
    let plain = tone_m4a(3, 0, 64_000);
    let pcm = decode_pcm(&plain, Some("m4a")).expect("decode");
    assert!(onset_ms(&pcm.samples, u64::from(RATE)) < 30);
    let header = header_duration_ms(&plain, Some("m4a"))
        .expect("header")
        .expect("known length");
    assert!(near(header, 3000), "header length {header} ms");
}

#[test]
fn m109_late_sound_is_cut_and_published_in_file_time() {
    let late = tone_m4a(3, 1000, 256_000);
    let mut settings = OutputQuality::preset(Preset::Standard).audio;
    settings.codec = AudioCodec::Aac;
    settings.bitrate_kbps = 32;
    // Removing [500, 1500) leaves 0.5 s of silence, then the tone.
    let cut = reencode_audio_with_cuts(
        &late,
        Some("m4a"),
        &settings,
        &[(0, Some(500)), (1500, None)],
        &|| false,
    )
    .expect("cut encode");
    let pcm = decode_pcm(&cut.bytes, Some(cut.ext)).expect("decode cut");
    let per_second = u64::from(pcm.sample_rate) * u64::from(pcm.channels);
    let onset = onset_ms(&pcm.samples, per_second);
    assert!(near(onset, 500), "cut sound starts at {onset} ms");

    let whole = reencode_audio(&late, Some("m4a"), &settings).expect("smaller encode");
    let pcm = decode_pcm(&whole.bytes, Some(whole.ext)).expect("decode whole");
    let per_second = u64::from(pcm.sample_rate) * u64::from(pcm.channels);
    let onset = onset_ms(&pcm.samples, per_second);
    assert!(near(onset, 1000), "published sound starts at {onset} ms");

    let edited = edit_audio_bytes(
        &late,
        Some("m4a"),
        &[AudioEditOp::CutRange {
            start_ms: 500,
            end_ms: 1000,
        }],
    )
    .expect("edit");
    let pcm = decode_pcm(&edited.bytes, Some(edited.ext)).expect("decode edited");
    let per_second = u64::from(pcm.sample_rate) * u64::from(pcm.channels);
    let onset = onset_ms(&pcm.samples, per_second);
    assert!(near(onset, 500), "edited sound starts at {onset} ms");
}

#[test]
fn m109_a_hostile_delay_is_bounded() {
    let hostile = tone_m4a(1, u64::from(u32::MAX), 64_000);
    // Refused by the caller's budget or held to it; never more than the limit.
    if let Ok(pcm) = crate::decode_pcm_limited(&hostile, Some("m4a"), 480_000) {
        assert!(pcm.samples.len() <= 480_000);
    }
    assert!(decode_mono_resampled(&hostile, Some("m4a"), 16_000, 60).is_err());
}
