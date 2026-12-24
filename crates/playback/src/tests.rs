use std::sync::Arc;

use crate::{
    CaptionLook, MediaBackend, MediaKind, NullBackend, caption_box_css, caption_container_css,
    tiny_wav_bytes,
};

#[test]
fn m100_s16d_replay_discards_only_its_own_queued_reports() {
    let mut backend = NullBackend::new();
    for id in ["v", "w"] {
        backend.mark_ended(id);
        backend.mark_failed(id, crate::MediaFailure::LoadFailed);
    }
    backend.play(
        "v",
        "v.wav",
        crate::MediaKind::Audio,
        std::sync::Arc::from([]),
    );
    assert_eq!(backend.take_ended(), ["w"]);
    assert_eq!(
        backend.take_failures(),
        [("w".into(), crate::MediaFailure::LoadFailed)]
    );
}

#[test]
fn null_backend_state_machine() {
    let mut backend = NullBackend::new();
    let bytes: Arc<[u8]> = tiny_wav_bytes().into();

    // 1. Initial state
    assert!(!backend.is_playing("obj1"));
    assert!(!backend.is_paused("obj1"));

    // 2. Play starting from 0
    backend.play("obj1", "sound.wav", MediaKind::Audio, Arc::clone(&bytes));
    assert!(backend.is_playing("obj1"));
    assert!(!backend.is_paused("obj1"));
    assert_eq!(&backend.recorded_calls()[..], &["play:obj1:sound.wav"]);

    // 3. Pause
    backend.pause("obj1");
    assert!(!backend.is_playing("obj1"));
    assert!(backend.is_paused("obj1"));
    assert_eq!(
        &backend.recorded_calls()[..],
        &["play:obj1:sound.wav", "pause:obj1"]
    );

    // 4. Play resumes
    backend.play("obj1", "sound.wav", MediaKind::Audio, Arc::clone(&bytes));
    assert!(backend.is_playing("obj1"));
    assert!(!backend.is_paused("obj1"));
    assert_eq!(
        &backend.recorded_calls()[..],
        &["play:obj1:sound.wav", "pause:obj1", "resume:obj1:sound.wav"]
    );

    // 5. Stop resets
    backend.stop("obj1");
    assert!(!backend.is_playing("obj1"));
    assert!(!backend.is_paused("obj1"));
    assert_eq!(
        &backend.recorded_calls()[..],
        &[
            "play:obj1:sound.wav",
            "pause:obj1",
            "resume:obj1:sound.wav",
            "stop:obj1"
        ]
    );

    // 6. Unknown object pause/stop are no-ops on state
    backend.pause("unknown");
    backend.stop("unknown");
    assert!(!backend.is_playing("unknown"));
    assert!(!backend.is_paused("unknown"));

    // 7. Stop all
    backend.play("obj2", "music.wav", MediaKind::Audio, Arc::clone(&bytes));
    backend.play("obj3", "video.mp4", MediaKind::Video, Arc::clone(&bytes));
    assert!(backend.is_playing("obj2"));
    assert!(backend.is_playing("obj3"));
    backend.stop_all();
    assert!(!backend.is_playing("obj2"));
    assert!(!backend.is_playing("obj3"));

    // 8. Ended reporting
    backend.mark_ended("obj2");
    backend.mark_ended("obj3");
    let ended = backend.take_ended();
    assert_eq!(ended, vec!["obj2", "obj3"]);
    assert!(backend.take_ended().is_empty());

    // 9. Layout video
    backend.layout_video("v1", Some([10.0, 20.0, 640.0, 360.0]));
    backend.layout_video("v1", None);
}

#[test]
fn null_backend_seek_and_volume() {
    let mut backend = NullBackend::new();
    let bytes: Arc<[u8]> = tiny_wav_bytes().into();
    assert_eq!(backend.volume(), 1.0);

    backend.play("a1", "sound.wav", MediaKind::Audio, Arc::clone(&bytes));
    backend.seek("a1", 1250);
    assert_eq!(backend.position_ms("a1"), Some(1250));
    assert!(
        backend
            .recorded_calls()
            .contains(&"seek:a1:1250".to_owned())
    );

    // A seek is recorded even for media that has not started yet.
    backend.seek("later", 900);
    assert!(
        backend
            .recorded_calls()
            .contains(&"seek:later:900".to_owned())
    );
    assert_eq!(backend.position_ms("later"), None);

    backend.set_volume(0.5);
    assert_eq!(backend.volume(), 0.5);
    backend.set_volume(f32::NAN);
    assert_eq!(backend.volume(), 0.0);
    backend.set_volume(2.0);
    assert_eq!(backend.volume(), 1.0);
    backend.set_volume(-1.0);
    assert_eq!(backend.volume(), 0.0);
    backend.set_volume(f32::INFINITY);
    assert_eq!(backend.volume(), 1.0);
}

#[test]
fn null_backend_records_object_volume() {
    let mut backend = NullBackend::new();
    assert_eq!(backend.object_volume("a1"), None);
    backend.set_object_volume("a1", 0.5);
    assert_eq!(backend.object_volume("a1"), Some(0.5));
    assert!(
        backend
            .recorded_calls()
            .contains(&"set_object_volume:a1:0.5".to_owned())
    );
    backend.set_object_volume("a1", f32::NAN);
    assert_eq!(backend.object_volume("a1"), Some(0.0));
    backend.set_object_volume("a2", 3.0);
    assert_eq!(backend.object_volume("a2"), Some(1.0));
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn rodio_object_volume_keeps_the_product_after_set_volume() {
    let mut backend = crate::RodioBackend::new_without_device();
    backend.set_object_volume("a1", 0.5);
    backend.set_volume(0.5);
    assert!((backend.effective_volume("a1") - 0.25).abs() < 0.001);
    // An object without its own volume uses the player volume.
    assert!((backend.effective_volume("a2") - 0.5).abs() < 0.001);
    // The object volume survives a later player change.
    backend.set_volume(1.0);
    assert!((backend.effective_volume("a1") - 0.5).abs() < 0.001);
    // NaN silences the object, as it does the player.
    backend.set_object_volume("a1", f32::NAN);
    assert_eq!(backend.effective_volume("a1"), 0.0);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn rodio_backend_no_device_reports_ended() {
    let mut backend = crate::RodioBackend::new_without_device();
    let bytes: Arc<[u8]> = tiny_wav_bytes().into();

    // Video reports ended on desktop. The file now opens on the worker
    // thread (never the UI thread), so poll until the failed open is
    // reported instead of expecting it synchronously.
    backend.play("v1", "movie.mp4", MediaKind::Video, Arc::clone(&bytes));
    let mut ended = Vec::new();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
    while ended.is_empty() && std::time::Instant::now() < deadline {
        ended = backend.take_ended();
        if ended.is_empty() {
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
    }
    assert_eq!(ended, vec!["v1"]);

    // Audio without device reports ended immediately so triggers don't hang
    backend.play("a1", "sound.wav", MediaKind::Audio, Arc::clone(&bytes));
    assert_eq!(backend.take_ended(), vec!["a1"]);

    // Pause, stop, seek, volume and stop_all are safe no-ops
    backend.pause("a1");
    backend.stop("a1");
    backend.seek("a1", 500);
    backend.seek("missing", u64::MAX);
    backend.set_volume(0.25);
    backend.set_volume(f32::NAN);
    backend.stop_all();
    assert!(backend.take_ended().is_empty());
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn tiny_wav_decodes_successfully() {
    let bytes = tiny_wav_bytes();
    assert!(
        crate::sound::decode_sound("tiny.wav", &bytes).is_some(),
        "tiny_wav_bytes must be a valid WAV format"
    );
}

#[cfg(not(target_arch = "wasm32"))]
mod sound_tests {
    use std::sync::Arc;

    use coursecraft_codecs::Pcm;

    use crate::sound::{PcmSource, SoundCache, SoundKey, pcm_offset_for_ms};
    use crate::{MediaBackend, MediaKind};

    /// One second of stereo at 1 kHz whose samples count up, so a sample's
    /// value says where it came from.
    fn counting_pcm() -> Arc<Pcm> {
        Arc::new(Pcm {
            sample_rate: 1_000,
            channels: 2,
            samples: (0..2_000u16).map(f32::from).collect(),
        })
    }

    #[test]
    fn sound_seek_back_replays_from_start() {
        let pcm = counting_pcm();
        // Played half way, then seeked back to 0 (Play again, scrub left).
        let mut played = PcmSource::starting_at(Arc::clone(&pcm), 500);
        assert_eq!(played.position(), 1_000);
        let _ = played.nth(99);
        let mut again = PcmSource::starting_at(Arc::clone(&pcm), 0);
        assert_eq!(again.position(), 0);
        assert_eq!(again.next(), Some(0.0));
        assert_eq!(again.next(), Some(1.0));
        assert_eq!(pcm_offset_for_ms(1_000, 2, 2_000, 0), 0);
    }

    #[test]
    fn sound_seek_forward_skips_samples() {
        let pcm = counting_pcm();
        // 250 ms at 1 kHz stereo skips 250 frames: 500 interleaved samples.
        let mut source = PcmSource::starting_at(Arc::clone(&pcm), 250);
        assert_eq!(source.position(), 500);
        assert_eq!(source.next(), Some(500.0));
        // Always on a frame boundary, so channels never swap.
        assert_eq!(pcm_offset_for_ms(44_100, 2, 1_000_000, 1) % 2, 0);
        assert_eq!(pcm_offset_for_ms(44_100, 2, 1_000_000, 1), 88);
        // A seek past the end plays nothing, so the sound ends.
        let mut past = PcmSource::starting_at(Arc::clone(&pcm), 5_000);
        assert_eq!(past.next(), None);
        assert_eq!(pcm_offset_for_ms(1_000, 2, 2_001, u64::MAX), 2_000);
        // Hostile shapes never panic.
        assert_eq!(pcm_offset_for_ms(u32::MAX, 0, 7, u64::MAX), 7);
        assert_eq!(pcm_offset_for_ms(48_000, 8, 0, 1_000), 0);
    }

    #[test]
    fn undecodable_sound_reports_ended() {
        let garbage: Arc<[u8]> = Arc::from(&b"not a sound at all, just some bytes"[..]);
        assert!(crate::sound::decode_sound("bad.mp3", &garbage).is_none());
        assert!(crate::sound::decode_sound("empty.wav", &[]).is_none());

        // With a device the decode fails on its thread and the sound ends;
        // without one the sound ends at once. Either way it ends, once.
        let mut backend = crate::RodioBackend::new();
        backend.play("a1", "bad.mp3", MediaKind::Audio, Arc::clone(&garbage));
        let mut ended = Vec::new();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
        while ended.is_empty() && std::time::Instant::now() < deadline {
            ended = backend.take_ended();
            if ended.is_empty() {
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
        }
        assert_eq!(ended, vec!["a1"]);
        assert!(backend.take_ended().is_empty());
        assert_eq!(backend.position_ms("a1"), None);
    }

    /// An 8-bit mono WAV at 8 kHz of `samples` silent samples.
    fn wav8_of_samples(samples: u32) -> Vec<u8> {
        let rate: u32 = 8_000;
        let mut b = Vec::with_capacity(44 + samples as usize);
        b.extend_from_slice(b"RIFF");
        b.extend_from_slice(&36u32.saturating_add(samples).to_le_bytes());
        b.extend_from_slice(b"WAVEfmt ");
        b.extend_from_slice(&16u32.to_le_bytes());
        b.extend_from_slice(&1u16.to_le_bytes());
        b.extend_from_slice(&1u16.to_le_bytes());
        b.extend_from_slice(&rate.to_le_bytes());
        b.extend_from_slice(&rate.to_le_bytes());
        b.extend_from_slice(&1u16.to_le_bytes());
        b.extend_from_slice(&8u16.to_le_bytes());
        b.extend_from_slice(b"data");
        b.extend_from_slice(&samples.to_le_bytes());
        b.resize(b.len() + samples as usize, 0x80);
        b
    }

    /// One sample more than a single sound may decode to.
    fn oversized_wav() -> Vec<u8> {
        let samples = u32::try_from(crate::sound::MAX_SOUND_SAMPLES + 1).unwrap_or(u32::MAX);
        wav8_of_samples(samples)
    }

    #[test]
    fn duration_probe_does_not_decode() {
        let ten = super::wav_of_ms(10_000);
        assert_eq!(
            crate::media_duration_ms(MediaKind::Audio, "ten.wav", &ten),
            Some(10_000)
        );
        // A sound too long to decode at all still has its length read from
        // the header: the probe never decodes it.
        let big = oversized_wav();
        assert!(crate::sound::decode_sound("big.wav", &big).is_none());
        let expected = (crate::sound::MAX_SOUND_SAMPLES + 1) * 1000 / 8_000;
        let started = std::time::Instant::now();
        assert_eq!(
            crate::media_duration_ms(MediaKind::Audio, "big.wav", &big),
            Some(expected)
        );
        // Hang guard only (measured near-instant here): the header value
        // above is what proves the probe never decodes.
        assert!(
            started.elapsed() < std::time::Duration::from_secs(10),
            "the header read took {:?}",
            started.elapsed()
        );
    }

    #[test]
    fn oversized_sound_is_refused() {
        // One second of 8 kHz mono is 8 000 samples: over a 7 999 budget.
        let bytes = super::wav_of_ms(1_000);
        assert!(crate::sound::decode_sound_limited("one.wav", &bytes, 8_000).is_some());
        assert!(crate::sound::decode_sound_limited("one.wav", &bytes, 7_999).is_none());
        // A header declaring more than the sound budget is refused before
        // decoding, and the played sound reports ended.
        let big = oversized_wav();
        assert!(crate::sound::decode_sound("big.wav", &big).is_none());
        let mut backend = crate::RodioBackend::new();
        backend.play("big", "big.wav", MediaKind::Audio, Arc::from(big));
        let mut ended = Vec::new();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
        while ended.is_empty() && std::time::Instant::now() < deadline {
            ended = backend.take_ended();
            if ended.is_empty() {
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
        }
        assert_eq!(ended, vec!["big"]);
    }

    #[test]
    fn audio_analysis_runs_off_thread_from_one_decode() {
        let bytes: Arc<[u8]> = Arc::from(super::wav_of_ms(2_000));
        let rx = crate::spawn_audio_analysis("two.wav", bytes, crate::MAX_WAVEFORM_PEAKS);
        let analysis = rx
            .recv_timeout(std::time::Duration::from_secs(30))
            .expect("analysis result");
        assert_eq!(analysis.duration_ms, Some(2_000));
        let peaks = analysis.peaks.expect("peaks");
        assert!(!peaks.is_empty() && peaks.len() <= crate::MAX_WAVEFORM_PEAKS);
        let bad = crate::spawn_audio_analysis("bad.mp3", Arc::from(&b"junk"[..]), 10)
            .recv_timeout(std::time::Duration::from_secs(30))
            .expect("analysis result");
        assert_eq!(bad, crate::AudioAnalysis::default());
    }

    #[test]
    fn sound_cache_is_bounded() {
        let mut cache = SoundCache::default();
        for i in 0..20 {
            let name = format!("s{i}.wav");
            cache.insert(SoundKey::new(&name, name.as_bytes()), counting_pcm());
        }
        assert!(cache.len() <= 8, "cache kept {} sounds", cache.len());
        let last = SoundKey::new("s19.wav", b"s19.wav");
        assert!(cache.get(&last).is_some(), "the newest sound stays cached");
        let first = SoundKey::new("s0.wav", b"s0.wav");
        assert!(cache.get(&first).is_none(), "the oldest sound was dropped");
        // A file replaced under the same name is a different sound.
        assert_ne!(
            SoundKey::new("a.wav", b"one"),
            SoundKey::new("a.wav", b"two")
        );
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod record_tests {
    use crate::record::{Recording, ToI16, downmix_to_mono, encode_wav, input_devices, peak_level};

    fn le_u16(bytes: &[u8], at: usize) -> u16 {
        let mut out = [0u8; 2];
        if let Some(src) = bytes.get(at..at + 2) {
            out.copy_from_slice(src);
        }
        u16::from_le_bytes(out)
    }

    fn le_u32(bytes: &[u8], at: usize) -> u32 {
        let mut out = [0u8; 4];
        if let Some(src) = bytes.get(at..at + 4) {
            out.copy_from_slice(src);
        }
        u32::from_le_bytes(out)
    }

    #[test]
    fn encode_wav_writes_a_playable_mono_header() {
        // One second of 440 Hz at 44.1 kHz, mono.
        let samples: Vec<i16> = (0..44_100)
            .map(|i| {
                let phase = std::f64::consts::TAU * 440.0 * f64::from(i) / 44_100.0;
                (phase.sin() * 20_000.0) as i16
            })
            .collect();
        let recording = Recording {
            sample_rate: 44_100,
            channels: 1,
            samples,
            truncated: false,
        };
        let bytes = encode_wav(&recording);
        let data_len = 44_100u32 * 2;

        assert_eq!(bytes.get(0..4), Some(&b"RIFF"[..]));
        assert_eq!(le_u32(&bytes, 4), 36 + data_len);
        assert_eq!(bytes.get(8..12), Some(&b"WAVE"[..]));
        assert_eq!(bytes.get(12..16), Some(&b"fmt "[..]));
        assert_eq!(le_u32(&bytes, 16), 16, "fmt chunk size");
        assert_eq!(le_u16(&bytes, 20), 1, "PCM");
        assert_eq!(le_u16(&bytes, 22), 1, "mono");
        assert_eq!(le_u32(&bytes, 24), 44_100, "sample rate");
        assert_eq!(le_u32(&bytes, 28), 44_100 * 2, "byte rate");
        assert_eq!(le_u16(&bytes, 32), 2, "block align");
        assert_eq!(le_u16(&bytes, 34), 16, "bits per sample");
        assert_eq!(bytes.get(36..40), Some(&b"data"[..]));
        assert_eq!(le_u32(&bytes, 40), data_len, "data size");
        assert_eq!(bytes.len(), 44 + data_len as usize);

        // The decoder reads the same signal back to the same sample count.
        let decoded = coursecraft_codecs::decode_pcm(&bytes, Some("wav"))
            .expect("valid WAV")
            .samples
            .len();
        assert!(
            decoded.abs_diff(44_100) <= 1,
            "round trip kept {decoded} of 44100 samples"
        );
    }

    #[test]
    fn peak_envelope_of_synthetic_sine_has_expected_length_and_range() {
        let samples: Vec<i16> = (0..44_100)
            .map(|i| {
                let phase = std::f64::consts::TAU * 440.0 * f64::from(i) / 44_100.0;
                (phase.sin() * 32_000.0) as i16
            })
            .collect();
        let bytes = encode_wav(&Recording {
            sample_rate: 44_100,
            channels: 1,
            samples,
            truncated: false,
        });
        let peaks = crate::audio_peak_envelope("sine.wav", &bytes, crate::MAX_WAVEFORM_PEAKS)
            .expect("synthetic sine WAV should produce a peak envelope");
        assert!(
            !peaks.is_empty() && peaks.len() <= crate::MAX_WAVEFORM_PEAKS,
            "expected 1..={} peaks, got {}",
            crate::MAX_WAVEFORM_PEAKS,
            peaks.len()
        );
        assert!(
            peaks.len() >= 1900,
            "1s 44.1kHz clip should fill ~2000 peaks, got {}",
            peaks.len()
        );
        for &p in &peaks {
            assert!((0.0..=1.0).contains(&p), "peak {p} out of 0.0..=1.0 range");
        }
        let max_peak = peaks.iter().copied().fold(0.0_f32, f32::max);
        assert!(
            max_peak > 0.9,
            "expected max peak near ~0.98 for amplitude 32000/32768, got {max_peak}"
        );
    }

    #[test]
    fn downmix_to_mono_averages_each_frame() {
        let recording = Recording {
            sample_rate: 48_000,
            channels: 2,
            samples: vec![100, 300, -100, -300, 1_000, 0],
            truncated: true,
        };
        let mono = downmix_to_mono(&recording);
        assert_eq!(mono.sample_rate, 48_000);
        assert_eq!(mono.channels, 1);
        assert_eq!(mono.samples, vec![200, -200, 500]);
        assert!(mono.truncated, "the cap flag survives the downmix");
    }

    #[test]
    fn peak_level_decays_and_clamps() {
        assert_eq!(peak_level(&[], 0.0), 0.0);
        assert_eq!(peak_level(&[], f32::NAN), 0.0);
        assert_eq!(peak_level(&[i16::MIN], 0.0), 1.0);
        let loud = peak_level(&[] as &[i16], 1.0);
        assert!(loud < 1.0 && loud > 0.0, "previous peak decays to {loud}");
        assert!(peak_level(&[0; 64], 5.0) <= 1.0);
        assert!(peak_level(&[i16::MAX], f32::INFINITY) <= 1.0);
        assert!(
            peak_level(&[i16::MAX], 0.0) > 0.99,
            "a full-scale sample reads as a full meter"
        );
    }

    #[test]
    fn sample_converters_handle_the_extremes() {
        assert_eq!(0.0_f32.to_i16(), 0);
        assert_eq!(0.5_f32.to_i16(), 16_384);
        assert_eq!(1.0_f32.to_i16(), i16::MAX);
        assert_eq!((-1.0_f32).to_i16(), i16::MIN);
        assert_eq!(2.0_f32.to_i16(), i16::MAX);
        assert_eq!((-2.0_f32).to_i16(), i16::MIN);
        assert_eq!(f32::NAN.to_i16(), 0);
        assert_eq!(f32::INFINITY.to_i16(), 0);

        assert_eq!(0u16.to_i16(), i16::MIN);
        assert_eq!(32_767u16.to_i16(), -1);
        assert_eq!(32_768u16.to_i16(), 0);
        assert_eq!(u16::MAX.to_i16(), i16::MAX);

        assert_eq!(i16::MIN.to_i16(), i16::MIN);
        assert_eq!(0i16.to_i16(), 0);
        assert_eq!(i16::MAX.to_i16(), i16::MAX);
    }

    #[test]
    fn input_devices_does_not_panic() {
        // CI may have no microphone: an empty list is fine.
        let devices = input_devices();
        let _ = devices.len();
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod worker_tests {
    use std::sync::Arc;

    use crate::{
        AudioPcm, VideoClock, VideoDecoder, VideoFrame, WorkerCmd, WorkerState, pcm_to_f32,
        run_video_worker,
    };

    /// Simulated clock: `sleep_ms` advances time instantly and every
    /// published frame is recorded as (clock, pts).
    struct FakeClock {
        now: Arc<std::sync::Mutex<u64>>,
        published: Arc<std::sync::Mutex<Vec<(u64, u64)>>>,
    }

    impl VideoClock for FakeClock {
        fn now_ms(&self) -> u64 {
            self.now.lock().map(|n| *n).unwrap_or(0)
        }
        fn sleep_ms(&self, ms: u64) {
            if let Ok(mut n) = self.now.lock() {
                *n = n.saturating_add(ms);
            }
        }
        fn on_publish(&self, pts_ms: u64) {
            if let Ok(mut p) = self.published.lock() {
                let now = self.now.lock().map(|n| *n).unwrap_or(0);
                p.push((now, pts_ms));
            }
        }
    }

    fn fake_clock() -> FakeClock {
        FakeClock {
            now: Arc::new(std::sync::Mutex::new(0)),
            published: Arc::new(std::sync::Mutex::new(Vec::new())),
        }
    }

    struct FakeDecoder {
        frames: Vec<u64>,
        index: usize,
        duration_ms: u64,
        seeks: Vec<u64>,
        audio: Option<AudioPcm>,
        /// Simulated decode cost: each `next_frame` advances this clock.
        clock_now: Option<Arc<std::sync::Mutex<u64>>>,
        decode_cost_ms: u64,
        /// Index of the frame whose decode hiccups by `hiccup_ms`.
        hiccup_index: Option<usize>,
        hiccup_ms: u64,
    }

    impl VideoDecoder for FakeDecoder {
        fn duration_ms(&self) -> u64 {
            self.duration_ms
        }
        fn seek(&mut self, ms: u64) -> Result<(), String> {
            self.seeks.push(ms);
            self.index = self
                .frames
                .iter()
                .position(|pts| *pts >= ms)
                .unwrap_or(self.frames.len());
            Ok(())
        }
        fn next_frame(&mut self) -> Result<Option<VideoFrame>, String> {
            let Some(pts) = self.frames.get(self.index).copied() else {
                return Ok(None);
            };
            let this_index = self.index;
            self.index += 1;
            if let Some(clock_now) = &self.clock_now {
                let mut cost = self.decode_cost_ms;
                if Some(this_index) == self.hiccup_index {
                    cost = cost.saturating_add(self.hiccup_ms);
                }
                if let Ok(mut now) = clock_now.lock() {
                    *now = now.saturating_add(cost);
                }
            }
            Ok(Some(VideoFrame {
                pts_ms: pts,
                width: 16,
                height: 16,
                rgba: vec![0; 16 * 16 * 4],
            }))
        }
        fn has_audio(&self) -> bool {
            self.audio.is_some()
        }
        fn decode_audio(&mut self) -> Option<AudioPcm> {
            self.audio.clone()
        }
    }

    fn spawn(
        frames: &[u64],
        duration_ms: u64,
    ) -> (
        std::sync::mpsc::Sender<WorkerCmd>,
        Arc<std::sync::Mutex<WorkerState>>,
        std::thread::JoinHandle<()>,
    ) {
        spawn_with_audio(frames, duration_ms, None)
    }

    fn spawn_with_audio(
        frames: &[u64],
        duration_ms: u64,
        audio: Option<AudioPcm>,
    ) -> (
        std::sync::mpsc::Sender<WorkerCmd>,
        Arc<std::sync::Mutex<WorkerState>>,
        std::thread::JoinHandle<()>,
    ) {
        let decoder = FakeDecoder {
            frames: frames.to_vec(),
            index: 0,
            duration_ms,
            seeks: Vec::new(),
            audio,
            clock_now: None,
            decode_cost_ms: 0,
            hiccup_index: None,
            hiccup_ms: 0,
        };
        let (tx, rx) = std::sync::mpsc::channel::<WorkerCmd>();
        let shared = Arc::new(std::sync::Mutex::new(WorkerState::default()));
        let shared_thread = Arc::clone(&shared);
        let handle = std::thread::spawn(move || {
            run_video_worker(decoder, rx, shared_thread, crate::SystemClock::new());
        });
        (tx, shared, handle)
    }

    #[test]
    fn worker_play_publishes_and_ends() {
        let (tx, shared, handle) = spawn(&[0, 100, 200, 300], 300);
        tx.send(WorkerCmd::Play).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(250));
        {
            let state = shared.lock().unwrap();
            assert!(state.decoding, "worker is decoding while playing");
            // Frames are published at ~30fps pacing in real code, but the
            // fake decode publishes instantly; position advances past start.
            assert!(
                state.frame.as_ref().is_some_and(|f| f.pts_ms >= 100),
                "frame published, got {:?}",
                state.frame.as_ref().map(|f| f.pts_ms)
            );
        }
        tx.send(WorkerCmd::Stop).unwrap();
        handle.join().unwrap();
    }

    #[test]
    fn worker_pause_halts_position() {
        let (tx, shared, handle) = spawn(&[0, 500, 1000, 1500, 2000], 2000);
        tx.send(WorkerCmd::Play).unwrap();
        tx.send(WorkerCmd::Pause).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(120));
        let state = shared.lock().unwrap();
        assert!(!state.playing, "worker paused");
        tx.send(WorkerCmd::Stop).unwrap();
        drop(state);
        handle.join().unwrap();
    }

    #[test]
    fn worker_seek_while_paused_publishes_one_frame() {
        let frames: Vec<u64> = (0..5000).step_by(100).collect();
        let (tx, shared, handle) = spawn(&frames, 5000);
        // Paused scrub: seeking must publish the requested frame without
        // resuming playback, so the timeline canvas never goes blank.
        tx.send(WorkerCmd::Seek(1500)).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(200));
        {
            let state = shared.lock().unwrap();
            assert!(!state.playing, "worker stays paused");
            let pts = state.frame.as_ref().map(|frame| frame.pts_ms);
            assert_eq!(pts, Some(1500), "one frame published for the seek");
            assert_eq!(state.position_ms, Some(1500), "position follows the seek");
            assert!(!state.ended, "a paused seek never ends the stream");
        }
        tx.send(WorkerCmd::Stop).unwrap();
        handle.join().unwrap();
    }

    #[test]
    fn worker_paused_seek_to_the_end_shows_the_last_frame() {
        // Seeking to exactly the duration lands past the last frame; the
        // worker clamps to the last frame and stops retrying (end of
        // stream), keeping that frame instead of spinning forever.
        let frames: Vec<u64> = (0..5000).step_by(100).collect();
        let (tx, shared, handle) = spawn(&frames, 5000);
        tx.send(WorkerCmd::Seek(5000)).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(300));
        {
            let state = shared.lock().unwrap();
            assert!(!state.playing, "worker stays paused");
            assert!(!state.ended, "a paused seek never ends the stream");
            let pts = state.frame.as_ref().map(|frame| frame.pts_ms);
            assert_eq!(pts, Some(4900), "last frame shown for seek to end");
        }
        tx.send(WorkerCmd::Stop).unwrap();
        handle.join().unwrap();
    }

    #[test]
    fn worker_seek_while_playing_keeps_newest() {
        let frames: Vec<u64> = (0..3000).step_by(100).collect();
        let (tx, shared, handle) = spawn(&frames, 3000);
        tx.send(WorkerCmd::Play).unwrap();
        // Two seeks in quick succession: only the newest survives (worker
        // drains and coalesces), so the position ends near 2500, not 500.
        tx.send(WorkerCmd::Seek(500)).unwrap();
        tx.send(WorkerCmd::Seek(2500)).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(300));
        {
            let state = shared.lock().unwrap();
            let pos = state.position_ms.unwrap_or(0);
            assert!(pos >= 2400, "newest seek wins (pos={pos}, want near 2500+)");
        }
        tx.send(WorkerCmd::Stop).unwrap();
        handle.join().unwrap();
    }

    #[test]
    fn worker_reports_end_and_stop_clears() {
        let (tx, shared, handle) = spawn(&[0, 100], 100);
        tx.send(WorkerCmd::Play).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(250));
        {
            let state = shared.lock().unwrap();
            assert!(state.ended, "worker reports end of stream");
        }
        tx.send(WorkerCmd::Stop).unwrap();
        handle.join().unwrap();
        let state = shared.lock().unwrap();
        assert!(state.frame.is_none(), "stop clears the frame");
        assert_eq!(state.position_ms, None, "stop clears position");
        assert!(state.audio.is_none(), "stop clears audio");
    }

    #[test]
    fn worker_playing_seek_at_or_past_duration_ends_without_publishing_trailing_frame() {
        let frames: Vec<u64> = (0..10_000).step_by(100).collect();
        let (tx, shared, handle) = spawn(&frames, 10_000);
        tx.send(WorkerCmd::Play).unwrap();
        // Wait for at least one early frame to publish, then seek straight to duration.
        std::thread::sleep(std::time::Duration::from_millis(80));
        tx.send(WorkerCmd::Seek(10_000)).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(120));
        {
            let state = shared.lock().unwrap();
            assert!(state.ended, "seeking past duration while playing must end");
            assert!(!state.playing, "worker stops playing on EOF seek");
            assert_eq!(state.position_ms, Some(10_000));
            if let Some(frame) = &state.frame {
                assert!(
                    frame.pts_ms < 8_000,
                    "must not publish a trailing frame near duration, got {} ms",
                    frame.pts_ms
                );
            }
        }
        tx.send(WorkerCmd::Stop).unwrap();
        handle.join().unwrap();
    }

    #[test]
    fn worker_pcm_goes_to_audio_path() {
        // A fake decoder whose track decodes to PCM: the worker must publish
        // that PCM on the shared state so the backend can play it through a
        // rodio SamplesBuffer as the master clock.
        let pcm = AudioPcm {
            sample_rate: 48000,
            channels: 2,
            samples: vec![16384, -16384, 8192, -8192],
        };
        let (tx, shared, handle) = spawn_with_audio(&[0, 100, 200, 300], 300, Some(pcm.clone()));
        // Audio is decoded on the worker at startup, before any Play.
        std::thread::sleep(std::time::Duration::from_millis(120));
        {
            let state = shared.lock().unwrap();
            let published = state.audio.as_ref().expect("PCM published by worker");
            assert_eq!(published.sample_rate, 48000);
            assert_eq!(published.channels, 2);
            assert_eq!(published.samples, pcm.samples);
        }
        // The PCM also converts to a SamplesBuffer source whose duration
        // matches the sample count (48000 Hz stereo, 4 samples = 1 frame).
        let f32_samples = pcm_to_f32(&pcm.samples);
        assert_eq!(f32_samples.len(), 4);
        assert_eq!(f32_samples[0], 0.5);
        assert_eq!(f32_samples[1], -0.5);
        let buffer = rodio::buffer::SamplesBuffer::new(2, 48000, f32_samples);
        use rodio::Source;
        let duration = buffer.total_duration().unwrap();
        assert_eq!(duration.as_millis(), 0, "2 frames at 48 kHz is < 1 ms");
        // Frames still publish alongside audio.
        tx.send(WorkerCmd::Play).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(200));
        {
            let state = shared.lock().unwrap();
            assert!(
                state.frame.as_ref().is_some_and(|f| f.pts_ms >= 100),
                "frames publish with audio"
            );
            assert!(state.audio.is_some(), "audio stays published");
        }
        tx.send(WorkerCmd::Stop).unwrap();
        handle.join().unwrap();
    }

    #[test]
    fn worker_paces_24fps_frames_to_the_fake_clock() {
        // 24 fps over 30 simulated seconds: every frame published at
        // clock T has pts within one frame (42 ms) of T, and the stream
        // ends (the fake clock never waits in real time).
        let frames: Vec<u64> = (0..720).map(|i| (i as u64) * 1000 / 24).collect();
        let clock = fake_clock();
        let clock_now = Arc::clone(&clock.now);
        let published = Arc::clone(&clock.published);
        let decoder = FakeDecoder {
            frames,
            index: 0,
            duration_ms: 30_000,
            seeks: Vec::new(),
            audio: None,
            clock_now: None,
            decode_cost_ms: 0,
            hiccup_index: None,
            hiccup_ms: 0,
        };
        let (tx, rx) = std::sync::mpsc::channel::<WorkerCmd>();
        let shared = Arc::new(std::sync::Mutex::new(WorkerState::default()));
        let shared_thread = Arc::clone(&shared);
        let handle = std::thread::spawn(move || {
            run_video_worker(decoder, rx, shared_thread, clock);
        });
        tx.send(WorkerCmd::Play).unwrap();
        // Wait for the stream to end (simulated 30 s runs in milliseconds).
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        loop {
            let ended = shared.lock().map(|s| s.ended).unwrap_or(false);
            if ended || std::time::Instant::now() >= deadline {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        tx.send(WorkerCmd::Stop).unwrap();
        handle.join().unwrap();
        let _ = clock_now;
        let log = published.lock().unwrap();
        assert!(
            log.len() > 600,
            "most of 720 frames publish, got {}",
            log.len()
        );
        for (clock_ms, pts_ms) in log.iter() {
            assert!(
                pts_ms.abs_diff(*clock_ms) <= 42,
                "frame pts {pts_ms} published at clock {clock_ms} (more than one frame off)"
            );
        }
        assert!(
            log.last().is_some_and(|(c, _)| *c >= 29_900),
            "clock reached the end of 30 simulated seconds"
        );
    }

    #[test]
    fn worker_drops_frames_that_are_more_than_one_frame_late() {
        // A decode hiccup makes several frames late; they are dropped
        // (not published) so playback catches up to the clock.
        let frames: Vec<u64> = (0..240).map(|i| (i as u64) * 1000 / 24).collect();
        let clock = fake_clock();
        let clock_now = Arc::clone(&clock.now);
        let published = Arc::clone(&clock.published);
        let decoder = FakeDecoder {
            frames,
            index: 0,
            duration_ms: 10_000,
            seeks: Vec::new(),
            audio: None,
            clock_now: Some(Arc::clone(&clock_now)),
            decode_cost_ms: 10,
            hiccup_index: Some(20),
            hiccup_ms: 500,
        };
        let (tx, rx) = std::sync::mpsc::channel::<WorkerCmd>();
        let shared = Arc::new(std::sync::Mutex::new(WorkerState::default()));
        let shared_thread = Arc::clone(&shared);
        let handle = std::thread::spawn(move || {
            run_video_worker(decoder, rx, shared_thread, clock);
        });
        tx.send(WorkerCmd::Play).unwrap();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        loop {
            let ended = shared.lock().map(|s| s.ended).unwrap_or(false);
            if ended || std::time::Instant::now() >= deadline {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        tx.send(WorkerCmd::Stop).unwrap();
        handle.join().unwrap();
        let log = published.lock().unwrap();
        // The 500 ms hiccup at frame 20 must drop frames (240 decoded,
        // clearly fewer published) while published frames stay on time.
        assert!(
            log.len() < 230,
            "late frames were dropped ({} of 240 published)",
            log.len()
        );
        for (clock_ms, pts_ms) in log.iter() {
            assert!(
                pts_ms.abs_diff(*clock_ms) <= 42,
                "after catch-up, frame pts {pts_ms} at clock {clock_ms}"
            );
        }
    }

    /// Run a worker over `frames` decoded at `cost_ms` each on the fake clock,
    /// after Play (and Pause straight after when `pause`), until it ends, or
    /// shows its paused picture, or 10 s pass; returns the published log and
    /// whether a picture was on show when it stopped.
    fn run_slow_worker(frames: Vec<u64>, cost_ms: u64, pause: bool) -> (Vec<(u64, u64)>, bool) {
        let clock = fake_clock();
        let clock_now = Arc::clone(&clock.now);
        let published = Arc::clone(&clock.published);
        let decoder = FakeDecoder {
            frames,
            index: 0,
            duration_ms: 10_000,
            seeks: Vec::new(),
            audio: None,
            clock_now: Some(clock_now),
            decode_cost_ms: cost_ms,
            hiccup_index: None,
            hiccup_ms: 0,
        };
        let (tx, rx) = std::sync::mpsc::channel::<WorkerCmd>();
        let shared = Arc::new(std::sync::Mutex::new(WorkerState::default()));
        let shared_thread = Arc::clone(&shared);
        let handle = std::thread::spawn(move || {
            run_video_worker(decoder, rx, shared_thread, clock);
        });
        tx.send(WorkerCmd::Play).unwrap();
        if pause {
            tx.send(WorkerCmd::Pause).unwrap();
        }
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        let mut framed;
        loop {
            let ended;
            (ended, framed) = shared
                .lock()
                .map(|s| (s.ended, s.frame.is_some()))
                .unwrap_or((false, false));
            if ended || (pause && framed) || std::time::Instant::now() >= deadline {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        tx.send(WorkerCmd::Stop).unwrap();
        handle.join().unwrap();
        (published.lock().unwrap().clone(), framed)
    }

    #[test]
    fn a_decoder_slower_than_real_time_still_shows_its_frames() {
        // 24 fps, but each frame takes 100 ms to decode: every frame is late.
        let frames: Vec<u64> = (0..48).map(|i| (i as u64) * 1000 / 24).collect();
        let (log, _) = run_slow_worker(frames, 100, false);
        assert!(log.len() >= 40, "{} of 48 frames shown", log.len());
    }

    #[test]
    fn pausing_before_the_first_frame_still_shows_one() {
        let frames: Vec<u64> = (0..48).map(|i| (i as u64) * 1000 / 24).collect();
        let (log, framed) = run_slow_worker(frames, 0, true);
        assert!(framed, "the paused video shows a picture");
        assert!(log.is_empty(), "nothing played: {log:?}");
    }

    #[test]
    fn worker_recovers_when_short_sound_ends_before_video() {
        // 8 s of video, sound only 3 s: the master position freezes at
        // 3000 ms while the sink is finished. The backend (fixed with
        // `take_ended`/`position_ms`) then publishes `None`, and the worker
        // must fall back to its own clock (the anchor already tracks real
        // time) so frames reach the end and `ended` is set.
        let frames: Vec<u64> = (0..8000).step_by(100).collect();
        let (tx, shared, handle) = spawn(&frames, 8000);
        // Simulate the finished sound's frozen master before playback.
        if let Ok(mut state) = shared.lock() {
            state.audio_position_ms = Some(3000);
        }
        tx.send(WorkerCmd::Play).unwrap();
        // The master holds at 3000 ms: frames publish up to it, then stop.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        loop {
            let pos = shared.lock().map(|s| s.position_ms).unwrap_or(None);
            if pos == Some(3000) || std::time::Instant::now() >= deadline {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        {
            let state = shared.lock().unwrap();
            assert_eq!(state.position_ms, Some(3000), "master stops at 3000");
            assert_eq!(
                state.frame.as_ref().map(|f| f.pts_ms),
                Some(3000),
                "picture freezes at 3000 while the sound has ended"
            );
            assert!(!state.ended, "video has not ended");
        }
        // The backend now clears the finished sink (`None`): the worker's
        // own clock takes over from the anchor.
        if let Ok(mut state) = shared.lock() {
            state.audio_position_ms = None;
        }
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
        loop {
            let ended = shared.lock().map(|s| s.ended).unwrap_or(false);
            if ended || std::time::Instant::now() >= deadline {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        {
            let state = shared.lock().unwrap();
            assert!(state.ended, "frames reach the end after the master clears");
            assert_eq!(state.position_ms, Some(8000), "position reaches the end");
            let pts = state.frame.as_ref().map(|f| f.pts_ms).unwrap_or(0);
            assert!(
                pts >= 7900,
                "last published frame is near the end (pts={pts})"
            );
        }
        tx.send(WorkerCmd::Stop).unwrap();
        handle.join().unwrap();
    }

    #[test]
    fn worker_without_audio_uses_own_clock() {
        // Without audio the worker's own clock drives frames: positions come
        // from frame pts, not from an audio sink.
        let (tx, shared, handle) = spawn(&[0, 100, 200, 300], 300);
        tx.send(WorkerCmd::Play).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(250));
        {
            let state = shared.lock().unwrap();
            assert!(state.audio.is_none(), "no audio track");
            let pos = state.position_ms.unwrap_or(0);
            assert!(pos >= 100, "worker clock advances position (pos={pos})");
            let frame_pts = state.frame.as_ref().map(|f| f.pts_ms).unwrap_or(0);
            assert_eq!(pos, frame_pts.min(300), "position follows frames");
        }
        tx.send(WorkerCmd::Stop).unwrap();
        handle.join().unwrap();
    }

    #[test]
    fn m52_b12_video_decoder_allows_not_send_impl() {
        struct NotSendDecoder {
            inner: FakeDecoder,
            _not_send: std::marker::PhantomData<*const ()>,
        }
        impl VideoDecoder for NotSendDecoder {
            fn duration_ms(&self) -> u64 {
                self.inner.duration_ms()
            }
            fn seek(&mut self, ms: u64) -> Result<(), String> {
                self.inner.seek(ms)
            }
            fn next_frame(&mut self) -> Result<Option<VideoFrame>, String> {
                self.inner.next_frame()
            }
        }

        let (tx, rx) = std::sync::mpsc::channel();
        let shared = Arc::new(std::sync::Mutex::new(WorkerState::default()));
        let shared_worker = Arc::clone(&shared);
        let handle = std::thread::spawn(move || {
            let decoder = NotSendDecoder {
                inner: FakeDecoder {
                    frames: vec![0, 100, 200],
                    index: 0,
                    duration_ms: 300,
                    seeks: Vec::new(),
                    audio: None,
                    clock_now: None,
                    decode_cost_ms: 0,
                    hiccup_index: None,
                    hiccup_ms: 0,
                },
                _not_send: std::marker::PhantomData,
            };
            run_video_worker(decoder, rx, shared_worker, fake_clock());
        });
        tx.send(WorkerCmd::Play).unwrap();
        for _ in 0..50 {
            if shared.lock().unwrap().ended {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(shared.lock().unwrap().ended);
        tx.send(WorkerCmd::Stop).unwrap();
        handle.join().unwrap();
    }

    #[test]
    fn the_worker_decodes_no_wider_than_the_painter_shows_the_video() {
        struct WidthDecoder {
            inner: FakeDecoder,
            widths: Arc<std::sync::Mutex<Vec<u32>>>,
        }
        impl VideoDecoder for WidthDecoder {
            fn duration_ms(&self) -> u64 {
                self.inner.duration_ms()
            }
            fn seek(&mut self, ms: u64) -> Result<(), String> {
                self.inner.seek(ms)
            }
            fn next_frame(&mut self) -> Result<Option<VideoFrame>, String> {
                self.inner.next_frame()
            }
            fn set_max_width(&mut self, max_width: u32) {
                self.widths.lock().unwrap().push(max_width);
            }
        }

        let widths = Arc::new(std::sync::Mutex::new(Vec::new()));
        let (tx, rx) = std::sync::mpsc::channel();
        let shared = Arc::new(std::sync::Mutex::new(WorkerState {
            max_width: crate::video_decode_width(601.5),
            ..WorkerState::default()
        }));
        let shared_worker = Arc::clone(&shared);
        let widths_worker = Arc::clone(&widths);
        let handle = std::thread::spawn(move || {
            let decoder = WidthDecoder {
                inner: FakeDecoder {
                    frames: vec![0, 100, 200],
                    index: 0,
                    duration_ms: 300,
                    seeks: Vec::new(),
                    audio: None,
                    clock_now: None,
                    decode_cost_ms: 0,
                    hiccup_index: None,
                    hiccup_ms: 0,
                },
                widths: widths_worker,
            };
            run_video_worker(decoder, rx, shared_worker, fake_clock());
        });
        tx.send(WorkerCmd::Play).unwrap();
        for _ in 0..50 {
            if shared.lock().unwrap().ended {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        tx.send(WorkerCmd::Stop).unwrap();
        handle.join().unwrap();
        // 601.5 px rounds up to the next 320 px step, applied once.
        assert_eq!(*widths.lock().unwrap(), vec![640]);
    }

    #[test]
    fn the_decode_width_rounds_up_to_a_step_and_refuses_nonsense() {
        assert_eq!(crate::video_decode_width(1.0), Some(320));
        assert_eq!(crate::video_decode_width(320.0), Some(320));
        assert_eq!(crate::video_decode_width(1351.0), Some(1600));
        assert_eq!(crate::video_decode_width(1e9), Some(8320));
        assert_eq!(crate::video_decode_width(0.0), None);
        assert_eq!(crate::video_decode_width(f32::NAN), None);
        assert_eq!(crate::video_decode_width(-5.0), None);
    }
}

/// 16-bit mono PCM WAV, 8 kHz, `ms` long, a quiet square wave.
#[cfg(not(target_arch = "wasm32"))]
fn wav_of_ms(ms: u32) -> Vec<u8> {
    let rate: u32 = 8000;
    let samples = rate.saturating_mul(ms) / 1000;
    let data_len = samples.saturating_mul(2);
    let mut b = Vec::new();
    b.extend_from_slice(b"RIFF");
    b.extend_from_slice(&36u32.saturating_add(data_len).to_le_bytes());
    b.extend_from_slice(b"WAVEfmt ");
    b.extend_from_slice(&16u32.to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes());
    b.extend_from_slice(&rate.to_le_bytes());
    b.extend_from_slice(&(rate * 2).to_le_bytes());
    b.extend_from_slice(&2u16.to_le_bytes());
    b.extend_from_slice(&16u16.to_le_bytes());
    b.extend_from_slice(b"data");
    b.extend_from_slice(&data_len.to_le_bytes());
    for i in 0..samples {
        let v: i16 = if (i / 20) % 2 == 0 { 2000 } else { -2000 };
        b.extend_from_slice(&v.to_le_bytes());
    }
    b
}

/// Play again from the start (and scrubbing left) seeks the sound
/// backwards. A forward-only decoder ignored that, so a second Play of a
/// sound longer than the slide jumped straight to the end. The decoded PCM
/// now plays again from any offset.
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn audio_decoder_seeks_backwards() {
    let bytes: Arc<[u8]> = Arc::from(wav_of_ms(1000).into_boxed_slice());
    let Some(pcm) = crate::sound::decode_sound("media/Tone.WAV", &bytes) else {
        panic!("the WAV decodes");
    };
    let mut first = crate::sound::PcmSource::starting_at(Arc::clone(&pcm), 0);
    let total = first.by_ref().take(4000).count();
    assert_eq!(total, 4000, "half a second read");
    let remaining = crate::sound::PcmSource::starting_at(pcm, 0).count();
    assert!(
        remaining > 7500,
        "after seeking back the whole second plays again, got {remaining} samples"
    );
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn audio_length_is_read_from_the_file() {
    let ms = crate::media_duration_ms(MediaKind::Audio, "tone.wav", &wav_of_ms(2500));
    assert!(ms.is_some_and(|ms| (2450..=2550).contains(&ms)), "{ms:?}");
    assert_eq!(
        crate::media_duration_ms(MediaKind::Audio, "x.mp3", b"not audio"),
        None
    );
}

#[test]
fn mime_type_ignores_the_case_of_the_extension() {
    use crate::mime_for_src;
    assert_eq!(mime_for_src("media/clip.mp4"), "video/mp4");
    assert_eq!(mime_for_src("media/CLIP.MP4"), "video/mp4");
    assert_eq!(mime_for_src("AUDIO.MP3"), "audio/mpeg");
    assert_eq!(mime_for_src("a.WebM"), "video/webm");
    assert_eq!(mime_for_src("a.OGG"), "audio/ogg");
    assert_eq!(mime_for_src("a.M4a"), "audio/mp4");
    assert_eq!(mime_for_src("a.Wav"), "audio/wav");
    // Unknown types get no claimed type, so the browser sniffs the bytes.
    assert_eq!(mime_for_src("a.txt"), "");
}

#[test]
fn m105_b3_mime_for_src_ignores_query_hash_and_trailing_spaces() {
    use crate::mime_for_src;
    assert_eq!(mime_for_src("tone.wav?draft"), "audio/wav");
    assert_eq!(mime_for_src("clip.mp4#1"), "video/mp4");
    assert_eq!(mime_for_src("CLIP.MP4?x=1"), "video/mp4");
    assert_eq!(mime_for_src("sound.wav "), "audio/wav");
    assert_eq!(mime_for_src("sound.mystery"), "");
}

#[test]
fn m50_s3_null_backend_preserves_position_while_paused() {
    let mut backend = NullBackend::new();
    let bytes: std::sync::Arc<[u8]> = std::sync::Arc::from([]);
    backend.play("aud1", "media/a.mp3", MediaKind::Audio, bytes.clone());
    backend.set_position_ms("aud1", 1250);
    assert_eq!(backend.position_ms("aud1"), Some(1250));
    backend.pause("aud1");
    assert_eq!(backend.position_ms("aud1"), Some(1250));
    backend.play("aud1", "media/a.mp3", MediaKind::Audio, bytes);
    assert_eq!(backend.position_ms("aud1"), Some(1250));
    backend.stop("aud1");
    assert_eq!(backend.position_ms("aud1"), None);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn m53_b23_media_clock_tracks_rate_changes_pauses_and_seeks() {
    use std::time::{Duration, Instant};

    let t0 = Instant::now();
    // 2.0x speed: 500ms wall-clock -> 1000ms media.
    let mut clock = crate::MediaClock::new(t0, 0, 2.0, true);
    let t1 = t0 + Duration::from_millis(500);
    assert_eq!(clock.position_ms(t1), 1000);

    // Mid-play rate change to 0.5x at t1: 1000ms wall-clock later -> +500ms media = 1500ms.
    clock.set_rate(t1, 0.5);
    let t2 = t1 + Duration::from_millis(1000);
    assert_eq!(clock.position_ms(t2), 1500);

    // Pause at t2, advance wall-clock by 2000ms -> position stays 1500ms.
    clock.pause(t2);
    let t3 = t2 + Duration::from_millis(2000);
    assert_eq!(clock.position_ms(t3), 1500);

    // Resume at 1.5x at t3, advance 400ms -> +600ms media = 2100ms.
    clock.resume(t3, 1.5);
    let t4 = t3 + Duration::from_millis(400);
    assert_eq!(clock.position_ms(t4), 2100);

    // Seek while playing to 5000ms at t4, advance 200ms at 1.5x -> 5300ms.
    clock.seek(t4, 5000, true);
    let t5 = t4 + Duration::from_millis(200);
    assert_eq!(clock.position_ms(t5), 5300);

    // Calling resume while already playing folds elapsed time instead of rescaling retroactively.
    clock.resume(t5, 0.5);
    assert_eq!(clock.position_ms(t5 + Duration::from_millis(400)), 5500);

    // Seek while paused holds exact target.
    clock.seek(t4, 3000, false);
    assert_eq!(clock.position_ms(t4 + Duration::from_millis(1000)), 3000);

    // Rate-adjusted rodio seek durations (including hostile values).
    assert_eq!(
        crate::rodio_seek_duration(2000, 2.0),
        Duration::from_secs(1)
    );
    assert_eq!(
        crate::rodio_seek_duration(2000, 0.5),
        Duration::from_secs(4)
    );
    assert!(crate::rodio_seek_duration(u64::MAX, 0.5) > Duration::ZERO);
    assert!(crate::rodio_seek_duration(1000, f32::NAN) > Duration::ZERO);
    assert_eq!(
        crate::rodio_seek_duration(1000, f32::INFINITY),
        Duration::ZERO
    );
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn m53_b53_write_video_bytes_is_atomic_and_reuses_cached_file() {
    let payload: Vec<u8> = (0..4096).map(|i| (i % 251) as u8).collect();
    let expected_dir =
        std::env::temp_dir().join(format!("coursecraft-video-{}", std::process::id()));

    let handles: Vec<_> = (0..6)
        .map(|_| {
            let bytes = payload.clone();
            std::thread::spawn(move || crate::write_video_bytes(&bytes))
        })
        .collect();

    let mut paths = Vec::new();
    for handle in handles {
        let path = handle.join().expect("worker thread").expect("cached path");
        paths.push(path);
    }

    let first = &paths[0];
    assert_eq!(first.parent(), Some(expected_dir.as_path()));
    for path in &paths {
        assert_eq!(path, first);
    }
    assert_eq!(std::fs::read(first).expect("read cached"), payload);

    #[cfg(unix)]
    let inode_before = {
        use std::os::unix::fs::MetadataExt as _;
        let dir_mode = std::fs::metadata(&expected_dir)
            .expect("dir metadata")
            .mode();
        assert_eq!(dir_mode & 0o077, 0, "cache dir should be owner-only");
        let file_meta = std::fs::metadata(first).expect("file metadata");
        assert_eq!(
            file_meta.mode() & 0o077,
            0,
            "cached file should be owner-only"
        );
        file_meta.ino()
    };

    // Calling again reuses the existing cached file without replacing it.
    assert_eq!(crate::write_video_bytes(&payload).as_ref(), Some(first));
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt as _;
        let inode_after = std::fs::metadata(first).expect("file metadata").ino();
        assert_eq!(inode_after, inode_before, "cached file should be reused");
    }

    // No leftover .tmp files for this payload in the cache directory.
    let stem = first
        .file_stem()
        .and_then(|s| s.to_str())
        .expect("cached file stem");
    let tmp_prefix = format!("{stem}.");
    let leftover_tmp = std::fs::read_dir(&expected_dir)
        .expect("read cache dir")
        .filter_map(Result::ok)
        .any(|entry| {
            entry
                .file_name()
                .to_str()
                .is_some_and(|name| name.starts_with(&tmp_prefix) && name.ends_with(".tmp"))
        });
    assert!(!leftover_tmp, "leftover .tmp file in cache directory");

    let _ = std::fs::remove_file(first);
}

#[test]
fn reuse_only_same_src_not_ended() {
    assert!(crate::reuse_track("a.mp3", "a.mp3", false));
    assert!(!crate::reuse_track("a.mp3", "b.mp3", false));
    assert!(!crate::reuse_track("a.mp3", "a.mp3", true));
}

#[test]
fn m90_t2_reuse_track_rejects_load_failed_track() {
    assert!(crate::reuse_track_for_state("a.mp3", "a.mp3", false, false));
    assert!(!crate::reuse_track_for_state("a.mp3", "a.mp3", false, true));
    assert!(!crate::reuse_track_for_state("a.mp3", "a.mp3", true, false));
    assert!(!crate::reuse_track_for_state("a.mp3", "a.mp3", true, true));
    assert!(!crate::reuse_track_for_state(
        "a.mp3", "b.mp3", false, false
    ));
}

#[test]
fn m90b_1_caption_container_uses_centred_80_percent_area_without_background() {
    let look = CaptionLook {
        font_px: 42.0,
        margin_px: 20.0,
        ..CaptionLook::default()
    };
    let rect = [100.0, 50.0, 800.0, 450.0];
    let get = |css: &[(&'static str, String)], key: &str| {
        css.iter()
            .find(|(name, _)| *name == key)
            .map(|(_, value)| value.clone())
    };
    let css = caption_container_css(&look, rect);
    assert_eq!(get(&css, "left").as_deref(), Some("180px"));
    assert_eq!(get(&css, "width").as_deref(), Some("640px"));
    assert_eq!(get(&css, "top").as_deref(), Some("480px"));
    assert_eq!(get(&css, "transform").as_deref(), Some("translateY(-100%)"));
    assert_eq!(get(&css, "text-align").as_deref(), Some("center"));
    assert_eq!(get(&css, "background"), None);
    assert_eq!(get(&css, "padding"), None);
    assert_eq!(get(&css, "border-radius"), None);

    let top = caption_container_css(&CaptionLook { top: true, ..look }, rect);
    assert_eq!(get(&top, "top").as_deref(), Some("70px"));
    assert_eq!(get(&top, "transform").as_deref(), Some("none"));
}

#[test]
fn m90b_1_caption_box_hugs_text_and_matches_preview_metrics() {
    let look = CaptionLook {
        font_px: 42.0,
        padding_px: 10.0,
        radius_px: 6.0,
        text: [240, 241, 242],
        background: [12, 34, 56],
        background_alpha: 0.78,
        ..CaptionLook::default()
    };
    let get = |css: &[(&'static str, String)], key: &str| {
        css.iter()
            .find(|(name, _)| *name == key)
            .map(|(_, value)| value.clone())
    };
    let css = caption_box_css(&look);
    assert_eq!(get(&css, "display").as_deref(), Some("inline-block"));
    assert_eq!(get(&css, "max-width").as_deref(), Some("100%"));
    assert_eq!(get(&css, "box-sizing").as_deref(), Some("border-box"));
    assert_eq!(get(&css, "white-space").as_deref(), Some("pre-wrap"));
    assert_eq!(get(&css, "overflow-wrap").as_deref(), Some("break-word"));
    assert_eq!(get(&css, "font-size").as_deref(), Some("42px"));
    assert_eq!(get(&css, "padding").as_deref(), Some("10px"));
    assert_eq!(get(&css, "border-radius").as_deref(), Some("6px"));
    assert_eq!(get(&css, "color").as_deref(), Some("rgb(240, 241, 242)"));
    assert_eq!(
        get(&css, "background").as_deref(),
        Some("rgba(12, 34, 56, 0.780)")
    );

    let transparent = caption_box_css(&CaptionLook {
        background_alpha: 0.0,
        ..look
    });
    assert_eq!(
        get(&transparent, "background").as_deref(),
        Some("rgba(12, 34, 56, 0.000)")
    );
}

#[test]
fn m90b_1_caption_css_survives_hostile_numbers_and_font_injection() {
    let look = CaptionLook {
        font: Some("Evil\"; x: y}".to_owned()),
        text: [255, 255, 0],
        background: [1, 2, 3],
        background_alpha: f32::NAN,
        font_px: f32::INFINITY,
        padding_px: -5.0,
        radius_px: f32::NEG_INFINITY,
        margin_px: f32::NAN,
        ..CaptionLook::default()
    };
    let container = caption_container_css(&look, [f32::NAN, 0.0, 100.0, 100.0]);
    let box_css = caption_box_css(&look);
    let value = |css: &[(&'static str, String)], key: &str| {
        css.iter()
            .find(|(name, _)| *name == key)
            .map(|(_, v)| v.clone())
            .unwrap_or_default()
    };
    assert_eq!(value(&box_css, "color"), "rgb(255, 255, 0)");
    assert_eq!(value(&box_css, "background"), "rgba(1, 2, 3, 0.000)");
    assert_eq!(value(&box_css, "font-size"), "0px");
    assert_eq!(value(&box_css, "padding"), "0px");
    assert_eq!(value(&box_css, "border-radius"), "0px");
    assert!(
        value(&box_css, "font-family").starts_with("\"Evil x: y\""),
        "{}",
        value(&box_css, "font-family")
    );
    assert!(!value(&box_css, "font-family").contains(';'));
    assert!(
        container
            .iter()
            .chain(box_css.iter())
            .all(|(_, v)| !v.contains("NaN") && !v.contains("inf"))
    );
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn m91_t2_pcm_source_fade_envelope_ramps_and_clamps() {
    use crate::sound::{FadeConfig, PcmSource};

    let pcm = Arc::new(coursecraft_codecs::Pcm {
        sample_rate: 1000,
        channels: 1,
        samples: vec![1.0; 2000],
    });
    let samples: Vec<f32> = PcmSource::starting_at_with_fade(
        Arc::clone(&pcm),
        0,
        FadeConfig {
            trim_start_ms: 0,
            trim_end_ms: Some(2000),
            fade_in_ms: 500,
            fade_out_ms: 500,
        },
    )
    .collect();
    assert_eq!(samples.len(), 2000);
    assert!((samples[0] - 0.0).abs() < 0.01, "at 0ms: {}", samples[0]);
    assert!(
        (samples[250] - 0.5).abs() < 0.01,
        "at 250ms: {}",
        samples[250]
    );
    assert!(
        (samples[500] - 1.0).abs() < 0.01,
        "at 500ms: {}",
        samples[500]
    );
    assert!(
        (samples[1000] - 1.0).abs() < 0.01,
        "at 1000ms: {}",
        samples[1000]
    );
    assert!(
        (samples[1750] - 0.5).abs() < 0.01,
        "at 1750ms: {}",
        samples[1750]
    );
    assert!(samples[1999] < 0.01, "at 1999ms: {}", samples[1999]);

    // Fades longer than the kept clip scale proportionally after clamping each to `kept`:
    // min(1500, 1000) = 1000 in + 500 out over 1000 ms -> 666.67 ms in, 333.33 ms out.
    let clamped: Vec<f32> = PcmSource::starting_at_with_fade(
        pcm,
        0,
        FadeConfig {
            trim_start_ms: 0,
            trim_end_ms: Some(1000),
            fade_in_ms: 1500,
            fade_out_ms: 500,
        },
    )
    .collect();
    assert!(
        (clamped[0] - 0.0).abs() < 0.01,
        "clamped 0ms: {}",
        clamped[0]
    );
    assert!(
        (clamped[333] - 0.5).abs() < 0.01,
        "clamped 333ms: {}",
        clamped[333]
    );
    assert!(
        (clamped[667] - 1.0).abs() < 0.01,
        "clamped 667ms: {}",
        clamped[667]
    );
    assert!(
        (clamped[833] - 0.5).abs() < 0.01,
        "clamped 833ms: {}",
        clamped[833]
    );
    assert!(clamped[999] < 0.01, "clamped 999ms: {}", clamped[999]);
}

#[test]
fn m91_t2_web_gain_ramp_continues_smoothly_when_retargeted_mid_ramp() {
    use crate::GainRamp;

    // Start silent, ramp 0.0 -> 0.15 over 0.000..0.015 (15 ms window).
    let ramp0 = GainRamp::constant(0.0);
    let (anchor0, ramp1) = ramp0.retarget(0.0, 0.15, true);
    assert!((anchor0 - 0.0).abs() < 1e-6);
    assert!((ramp1.end_time - 0.015).abs() < 1e-9);

    // At 120 Hz, the next frame arrives at t = 0.008 s (mid-ramp).
    // The new ramp must anchor from the interpolated ~0.08, never snapping back to 0.0.
    let (anchor1, ramp2) = ramp1.retarget(0.008, 0.30, true);
    let expected_mid = 0.15 * (0.008 / 0.015);
    assert!(
        (f64::from(anchor1) - expected_mid).abs() < 1e-4,
        "expected anchor near {expected_mid}, got {anchor1}"
    );
    assert!((ramp2.start_val - anchor1).abs() < 1e-6);
    assert!((ramp2.end_val - 0.30).abs() < 1e-6);
    assert!((ramp2.end_time - 0.023).abs() < 1e-9);

    // Past the end of the ramp clamps cleanly to end_val; before start clamps to start_val.
    assert!((ramp2.value_at(0.004) - anchor1).abs() < 1e-6);
    assert!((ramp2.value_at(0.050) - 0.30).abs() < 1e-6);

    // Non-ramped retarget (e.g. mute/volume slider) snaps immediately to target.
    let (snapped, ramp3) = ramp2.retarget(0.012, 0.0, false);
    assert_eq!(snapped, 0.0);
    assert_eq!(ramp3.value_at(0.012), 0.0);

    // Non-finite timestamps or hostile values never produce NaN or out-of-range gain.
    assert!((ramp2.value_at(f64::NAN) - 0.30).abs() < 1e-6);
    assert!((ramp2.value_at(f64::INFINITY) - 0.30).abs() < 1e-6);
    let (hostile_anchor, hostile_ramp) = ramp2.retarget(f64::NAN, f32::NAN, true);
    assert_eq!(hostile_anchor, 0.0);
    assert_eq!(hostile_ramp.value_at(0.0), 0.0);
}

// A video held at a cue is snapped back to the cue a frame after it played
// past it; on a server that ignores byte ranges any seek restarts the video,
// so a seek that changes nothing visible is skipped.
#[test]
fn cue_resume_seek_to_where_the_video_already_is_is_skipped() {
    assert!(!crate::seek_moves(10.01, 10.0));
    assert!(!crate::seek_moves(9.95, 10.0));
    assert!(crate::seek_moves(0.0, 10.0));
    assert!(crate::seek_moves(10.2, 10.0));
    assert!(crate::seek_moves(f64::NAN, 10.0));
}

// Chrome reports a stream from a server without byte ranges as seekable only
// at [0, 0]: a seek to 10 s cannot land there, a seek to the start can.
#[test]
fn cue_resume_stream_without_byte_ranges_cannot_seek_past_the_start() {
    assert!(!crate::seek_reachable(&[(0.0, 0.0)], 10.0));
    assert!(!crate::seek_reachable(&[], 10.0));
    assert!(crate::seek_reachable(&[(0.0, 0.0)], 0.0));
    assert!(crate::seek_reachable(&[(0.0, 20.0)], 10.0));
    assert!(crate::seek_reachable(&[(0.0, 20.0)], 20.05));
    assert!(!crate::seek_reachable(&[(0.0, f64::NAN)], 10.0));
}

#[test]
fn rel0190_f2_seek_past_duration_is_clamped_before_reachable_check() {
    assert_eq!(crate::clamped_seek_secs(12.0, Some(10.0)), 10.0);
    assert_eq!(crate::clamped_seek_secs(5.0, Some(10.0)), 5.0);
    assert_eq!(crate::clamped_seek_secs(12.0, None), 12.0);
    assert_eq!(crate::clamped_seek_secs(12.0, Some(f64::NAN)), 12.0);
    assert!(crate::seek_reachable_clamped(
        &[(0.0, 10.0)],
        12.0,
        Some(10.0)
    ));
    assert!(!crate::seek_reachable_clamped(
        &[(0.0, 0.0)],
        12.0,
        Some(20.0)
    ));
}

#[test]
fn rel0190_f2_local_blob_and_data_urls_are_not_reopened_whole() {
    assert!(!crate::is_streamable_for_whole_file("blob:file:///x"));
    assert!(!crate::is_streamable_for_whole_file(
        "data:video/mp4;base64,AAAA"
    ));
    assert!(!crate::is_streamable_for_whole_file(""));
    assert!(crate::is_streamable_for_whole_file(
        "https://example.com/clip.mp4"
    ));
    assert!(crate::is_streamable_for_whole_file("media/clip.mp4"));
}

#[test]
fn cue_resume_whole_file_fallback_has_a_size_cap() {
    // A missing Content-Length no longer allows the download: without a
    // declared bound a chunked or live body could fill memory unbounded.
    assert!(!crate::whole_file_allowed(None));
    assert!(crate::whole_file_allowed(Some(500_978.0)));
    assert!(crate::whole_file_allowed(Some(crate::WHOLE_FILE_MAX_BYTES)));
    assert!(!crate::whole_file_allowed(Some(
        crate::WHOLE_FILE_MAX_BYTES + 1.0
    )));
    assert!(!crate::whole_file_allowed(Some(f64::INFINITY)));
    assert!(!crate::whole_file_allowed(Some(f64::NAN)));
}

#[test]
fn m109_s4_rodio_seek_rebuilds_at_the_target_and_tolerates_hostile_times() {
    // A seek (the runtime's skip over a removed part lands here) rebuilds
    // the sink at the new offset, so sound queued before it is dropped.
    // With no audio device the sound simply ends, as before.
    let mut backend = crate::RodioBackend::new();
    backend.play(
        "a1",
        "ten.wav",
        MediaKind::Audio,
        Arc::from(wav_of_ms(10_000)),
    );
    let mut ended_without_device = false;
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    while backend.position_ms("a1").is_none() {
        if !backend.take_ended().is_empty() {
            ended_without_device = true;
            break;
        }
        if std::time::Instant::now() >= deadline {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    if !ended_without_device && backend.position_ms("a1").is_some() {
        backend.seek("a1", 5000);
        let pos = backend.position_ms("a1").expect("seeking keeps the track");
        assert!(
            (4900..=6000).contains(&pos),
            "position after the rebuilding seek is at the target, got {pos}"
        );
    }
    // Hostile seeks never panic, with or without a track.
    backend.seek("a1", u64::MAX);
    backend.seek("a1", 0);
    backend.seek("missing", u64::MAX);
    backend.stop_all();
}

#[test]
fn m109_s4_start_sound_volume_applies_fade_gain_only_when_pcm_fade_is_flat() {
    use crate::sound::FadeConfig;

    let mut backend = crate::RodioBackend::new_without_device();
    backend.set_volume(0.8);
    backend.set_object_volume("aud", 0.5);
    backend.set_object_fade_gain("aud", 0.25);

    // Flat PCM fade (cut audio clip): fade_gains applies immediately on start/seek.
    let flat = FadeConfig {
        trim_start_ms: 0,
        trim_end_ms: None,
        fade_in_ms: 0,
        fade_out_ms: 0,
    };
    let vol_flat = backend.sound_start_volume("aud", flat);
    assert!(
        (vol_flat - 0.1).abs() < 1e-5,
        "expected 0.8 * 0.5 * 0.25 = 0.1, got {vol_flat}"
    );

    // Non-zero PCM fade (plain clip with baked envelope): do not double-apply fade_gains.
    let baked = FadeConfig {
        trim_start_ms: 0,
        trim_end_ms: Some(5000),
        fade_in_ms: 500,
        fade_out_ms: 0,
    };
    let vol_baked = backend.sound_start_volume("aud", baked);
    assert!(
        (vol_baked - 0.4).abs() < 1e-5,
        "expected 0.8 * 0.5 = 0.4 without double fade, got {vol_baked}"
    );
}

#[test]
fn m109_s4_video_audio_slice_offsets_midstream_and_ends_at_or_past_duration() {
    // 10 seconds of 1000 Hz stereo PCM = 20,000 interleaved i16 samples.
    let samples: Vec<i16> = (0..20_000).map(|i| (i % 1000) as i16).collect();
    let pcm = crate::AudioPcm {
        sample_rate: 1_000,
        channels: 2,
        samples,
    };

    // Mid-stream seek slices directly from 5000 ms (sample 10,000) without 0 ms samples.
    let (mid_slice, mid_ms) = crate::video_audio_slice(&pcm, 5_000);
    assert_eq!(mid_ms, 5_000);
    assert_eq!(mid_slice.len(), 10_000);
    assert_eq!(mid_slice[0], pcm.samples[10_000]);

    // Seeking at or past duration produces an empty slice and duration effective_ms (never 0).
    let (at_end_slice, at_end_ms) = crate::video_audio_slice(&pcm, 10_000);
    assert!(at_end_slice.is_empty());
    assert_eq!(at_end_ms, 10_000);

    let (past_end_slice, past_end_ms) = crate::video_audio_slice(&pcm, 15_000);
    assert!(past_end_slice.is_empty());
    assert_eq!(past_end_ms, 10_000);
}

/// A cut skip seek to the end of a removed part must actually move the web
/// media element even when the part is short (the minimum cut is 100 ms).
/// `apply_seek_to_element` treats any seek within 100 ms of `currentTime` as
/// a no-op, so a skip from 3016 ms to 3100 ms is dropped and the removed part
/// plays to its end. The clip's own map decides: leaving a removed part
/// always moves, every other seek keeps the 0.1 s rule.
#[test]
fn huntm109_d_web_cut_skip_seek_is_not_a_noop() {
    let removed_ms = [(3000, 3100)];
    assert!(
        !crate::seek_moves(3.016, 3.1),
        "the plain 0.1 s no-op rule still applies to other seeks"
    );
    assert!(
        crate::seek_moves_with_removed(3.016, 3.1, &removed_ms),
        "a skip seek over a valid 100 ms removed part must move the element"
    );
    assert!(
        !crate::seek_moves_with_removed(3.016, 3.05, &removed_ms),
        "a seek staying inside the removed part is not a cut-skip"
    );
    assert!(
        !crate::seek_moves_with_removed(2.99, 3.0, &removed_ms),
        "a short seek that does not leave a removed part keeps the threshold"
    );
    assert!(
        crate::seek_leaves_removed_part(3.0, 3.1, &removed_ms),
        "a position exactly at the cut start is inside the removed part"
    );
    assert!(
        !crate::seek_leaves_removed_part(3.1, 3.12, &removed_ms),
        "a position exactly at the cut end is kept, not removed"
    );
    assert!(
        !crate::seek_leaves_removed_part(f64::NAN, 3.1, &removed_ms),
        "hostile positions are never inside a removed part"
    );
    assert!(
        !crate::seek_leaves_removed_part(3.016, f64::INFINITY, &removed_ms),
        "hostile targets are never outside a removed part"
    );
}

/// A paused seek to the effective end of a trailing cut (the first removed
/// frame) must not publish that removed frame. The worker is configured
/// with the clip's bounds (effective end 8000 ms in a 10000 ms file), as
/// the driver configures it from the clip's map.
#[test]
fn huntm109_d_paused_seek_to_trailing_cut_end_shows_removed_frame() {
    struct Frames(Vec<u64>);
    impl crate::VideoDecoder for Frames {
        fn duration_ms(&self) -> u64 {
            10_000
        }
        fn seek(&mut self, ms: u64) -> Result<(), String> {
            self.0.retain(|&pts| pts >= ms);
            Ok(())
        }
        fn next_frame(&mut self) -> Result<Option<crate::VideoFrame>, String> {
            if self.0.is_empty() {
                return Ok(None);
            }
            let pts_ms = self.0.remove(0);
            Ok(Some(crate::VideoFrame {
                pts_ms,
                width: 2,
                height: 2,
                rgba: vec![0; 16],
            }))
        }
    }
    struct Clock;
    impl crate::VideoClock for Clock {
        fn now_ms(&self) -> u64 {
            0
        }
        fn sleep_ms(&self, _ms: u64) {}
        fn on_publish(&self, _pts_ms: u64) {}
    }
    let frames: Vec<u64> = (0..10_000).step_by(16).collect();
    let mut decoder = Frames(frames);
    let shared = Arc::new(std::sync::Mutex::new(crate::WorkerState {
        clip_effective_start_ms: 0,
        clip_effective_end_ms: Some(8_000),
        ..crate::WorkerState::default()
    }));
    let clock = Clock;
    let mut playing = false;
    let mut position_ms = 0;
    let mut last_pts = None;
    let mut anchor_master_ms = 0;
    let mut anchor_clock_ms = 0;
    let mut paused_seek = None;
    crate::apply_worker_seek(
        &mut decoder,
        &shared,
        &clock,
        10_000,
        8_000,
        &mut playing,
        &mut position_ms,
        &mut last_pts,
        &mut anchor_master_ms,
        &mut anchor_clock_ms,
        &mut paused_seek,
    );
    let pts = shared
        .lock()
        .unwrap()
        .frame
        .as_ref()
        .map(|f| f.pts_ms)
        .expect("frame published");
    assert!(
        pts < 8_000,
        "paused seek to a trailing cut's effective end published removed frame at {pts} ms"
    );
}

#[test]
fn m109_b4_web_paused_held_end_seek_moves_from_plain_trim_end_and_resolves_trailing_cut() {
    // Plain trimmed clip [0, 8000) on a 10 s file (removed_ms = []):
    // paused seek to 8.0 s maps to 7.999 s and must move even from 8.016 s
    // (within the 0.1 s no-op threshold).
    let (target, held_end) =
        crate::web_resolve_seek_secs(8.0, 10.0, true, true, 0, Some(8_000), &[]);
    assert!((target - 7.999).abs() < 1e-9, "target={target}");
    assert_eq!(held_end, Some(8_000));
    assert!(
        crate::web_seek_forces_move(8.016, target, &[], held_end),
        "must force move from 8.016 s past plain trim end onto 7.999 s"
    );
    assert!(
        crate::web_seek_moves(8.016, target, &[], held_end),
        "web_seek_moves must be true when leaving a plain trim tail"
    );
    assert!(
        crate::web_seek_forces_move(8.0, target, &[], held_end),
        "must force move from exact trim end 8.0 s onto 7.999 s"
    );
    assert!(
        !crate::web_seek_forces_move(7.999, target, &[], held_end),
        "already at held end must not force a redundant move"
    );

    // Untrimmed clip with a trailing cut [8000, 10000) configured before the
    // file opened (effective_end_ms = None): once duration (10 s) arrives on
    // loadedmetadata, a paused seek to 8.0 s resolves to 7.999 s.
    let (target_untrimmed, held_end_untrimmed) =
        crate::web_resolve_seek_secs(8.0, 10.0, true, true, 0, None, &[(8_000, 10_000)]);
    assert!(
        (target_untrimmed - 7.999).abs() < 1e-9,
        "target_untrimmed={target_untrimmed}"
    );
    assert_eq!(held_end_untrimmed, Some(8_000));
}

#[test]
fn m109_b4_paused_worker_seek_resolves_untrimmed_trailing_cut_from_removed_ms() {
    struct Frames(Vec<u64>);
    impl crate::VideoDecoder for Frames {
        fn duration_ms(&self) -> u64 {
            10_000
        }
        fn seek(&mut self, ms: u64) -> Result<(), String> {
            self.0.retain(|&pts| pts >= ms);
            Ok(())
        }
        fn next_frame(&mut self) -> Result<Option<crate::VideoFrame>, String> {
            if self.0.is_empty() {
                return Ok(None);
            }
            let pts_ms = self.0.remove(0);
            Ok(Some(crate::VideoFrame {
                pts_ms,
                width: 2,
                height: 2,
                rgba: vec![0; 16],
            }))
        }
    }
    struct Clock;
    impl crate::VideoClock for Clock {
        fn now_ms(&self) -> u64 {
            0
        }
        fn sleep_ms(&self, _ms: u64) {}
        fn on_publish(&self, _pts_ms: u64) {}
    }
    let frames: Vec<u64> = (0..10_000).step_by(16).collect();
    let mut decoder = Frames(frames);
    let shared = Arc::new(std::sync::Mutex::new(crate::WorkerState {
        clip_effective_start_ms: 0,
        clip_effective_end_ms: None,
        clip_removed_ms: vec![(8_000, 10_000)],
        ..crate::WorkerState::default()
    }));
    let clock = Clock;
    let mut playing = false;
    let mut position_ms = 0;
    let mut last_pts = None;
    let mut anchor_master_ms = 0;
    let mut anchor_clock_ms = 0;
    let mut paused_seek = None;
    crate::apply_worker_seek(
        &mut decoder,
        &shared,
        &clock,
        10_000,
        8_000,
        &mut playing,
        &mut position_ms,
        &mut last_pts,
        &mut anchor_master_ms,
        &mut anchor_clock_ms,
        &mut paused_seek,
    );
    let pts = shared
        .lock()
        .unwrap()
        .frame
        .as_ref()
        .map(|f| f.pts_ms)
        .expect("frame published");
    assert!(
        pts < 8_000,
        "paused seek to untrimmed trailing cut published removed frame at {pts} ms"
    );
}
