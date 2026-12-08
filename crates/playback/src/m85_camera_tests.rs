use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use coursecraft_video::VideoFile;

use crate::camera::{
    AudioSettings, CameraError, CameraFrame, CameraInfo, MAX_CAMERA_LIST, MAX_WEBCAM_HEIGHT,
    MAX_WEBCAM_MS, MAX_WEBCAM_WIDTH, WebcamEncoder, build_capture_args, encode_take,
    normalize_audio_for_settings, parse_avfoundation_devices, parse_dshow_devices,
    validate_device_id,
};
use crate::record::Recording;

static TEST_MP4_SEQ: AtomicU64 = AtomicU64::new(0);

struct TempMp4(PathBuf);

impl TempMp4 {
    fn from_bytes(bytes: &[u8]) -> std::io::Result<Self> {
        let seq = TEST_MP4_SEQ.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "coursecraft-m85-s9-test-{}-{seq}.mp4",
            std::process::id()
        ));
        std::fs::write(&path, bytes)?;
        Ok(Self(path))
    }
}

impl Drop for TempMp4 {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn synthetic_frame(width: u32, height: u32, pts_ms: u64, tint: u8) -> CameraFrame {
    let mut rgba = Vec::with_capacity((width as usize) * (height as usize) * 4);
    for y in 0..height {
        for x in 0..width {
            let r = if x < width / 2 { 210 } else { 40 };
            let g = if y < height / 2 { 190 } else { 50 };
            rgba.extend_from_slice(&[r, g, tint, 255]);
        }
    }
    CameraFrame {
        width,
        height,
        rgba,
        pts_ms,
    }
}

#[test]
fn m85_s9_webcam_encoder_synthetic_frames_and_audio_roundtrip()
-> Result<(), Box<dyn std::error::Error>> {
    let frames: Vec<CameraFrame> = (0..15)
        .map(|i| synthetic_frame(320, 180, i * 33, ((i * 15) % 250) as u8))
        .collect();

    // 0.5 s of 48 kHz mono 440 Hz sine wave.
    let sample_rate = 48_000_u32;
    let samples: Vec<i16> = (0..24_000)
        .map(|i| {
            let t = i as f64 / f64::from(sample_rate);
            ((std::f64::consts::TAU * 440.0 * t).sin() * 10_000.0) as i16
        })
        .collect();
    let recording = Recording {
        sample_rate,
        channels: 1,
        samples,
        truncated: false,
    };

    let mp4_bytes = encode_take(&frames, Some(&recording), 30)?;
    assert!(!mp4_bytes.is_empty());

    let temp = TempMp4::from_bytes(&mp4_bytes)?;
    let mut file = VideoFile::open(&temp.0)?;
    assert_eq!(file.width(), 320);
    assert_eq!(file.height(), 180);
    assert!(file.has_audio(), "expected AAC audio track");

    let mut decoded_frames = 0_usize;
    while let Some(frame) = file.next_frame()? {
        assert_eq!(frame.width, 320);
        assert_eq!(frame.height, 180);
        assert_eq!(frame.rgba.len(), 320 * 180 * 4);
        decoded_frames += 1;
    }
    assert!(
        decoded_frames >= 10,
        "expected most of the 15 frames to decode, got {decoded_frames}"
    );

    let pcm = VideoFile::decode_audio(&temp.0)?;
    let Some(pcm) = pcm else {
        return Err("expected decoded audio PCM".into());
    };
    assert_eq!(pcm.sample_rate, 48_000);
    assert!(!pcm.samples.is_empty());
    Ok(())
}

#[test]
fn m85_s9_webcam_encoder_caps_oversized_frame_and_duration()
-> Result<(), Box<dyn std::error::Error>> {
    let mut encoder = WebcamEncoder::new(2560, 1440, 30, None)?;
    assert!(encoder.width() <= MAX_WEBCAM_WIDTH);
    assert!(encoder.height() <= MAX_WEBCAM_HEIGHT);
    assert_eq!(encoder.width(), 1920);
    assert_eq!(encoder.height(), 1080);
    assert!(!encoder.truncated());

    let oversized = synthetic_frame(2560, 1440, 0, 120);
    let accepted = encoder.push_frame(&oversized)?;
    assert!(accepted);
    assert!(!encoder.truncated());

    let past_cap = synthetic_frame(2560, 1440, MAX_WEBCAM_MS + 1000, 180);
    let accepted_past = encoder.push_frame(&past_cap)?;
    assert!(!accepted_past);
    assert!(encoder.truncated());

    let bytes = encoder.finish()?;
    let temp = TempMp4::from_bytes(&bytes)?;
    let file = VideoFile::open(&temp.0)?;
    assert_eq!(file.width(), 1920);
    assert_eq!(file.height(), 1080);
    Ok(())
}

#[test]
fn m85_s9_webcam_encoder_empty_frames_errors() -> Result<(), Box<dyn std::error::Error>> {
    assert_eq!(encode_take(&[], None, 30), Err(CameraError::Empty));

    let encoder = WebcamEncoder::new(320, 180, 30, None)?;
    assert_eq!(encoder.finish(), Err(CameraError::Empty));
    Ok(())
}

#[test]
fn m85_s9_device_list_parsers_avfoundation_and_dshow() {
    let avf_sample = "\
[AVFoundation indev @ 0x600001234] AVFoundation video devices:
[AVFoundation indev @ 0x600001234] [0] FaceTime HD Camera
[AVFoundation indev @ 0x600001234] [1] Studio Display Camera
[AVFoundation indev @ 0x600001234] AVFoundation audio devices:
[AVFoundation indev @ 0x600001234] [0] MacBook Pro Microphone
";
    assert_eq!(
        parse_avfoundation_devices(avf_sample),
        vec![
            CameraInfo {
                id: "0".to_owned(),
                name: "FaceTime HD Camera".to_owned(),
            },
            CameraInfo {
                id: "1".to_owned(),
                name: "Studio Display Camera".to_owned(),
            },
        ]
    );
    assert!(parse_avfoundation_devices("").is_empty());

    let dshow_modern = "\
[dshow @ 000001] \"Integrated Camera\" (video)
[dshow @ 000001]   Alternative name \"@device_pnp_\\\\?\\usb#vid_1\"
[dshow @ 000001] \"USB Webcam\" (video)
[dshow @ 000001] \"Microphone Array\" (audio)
";
    assert_eq!(
        parse_dshow_devices(dshow_modern),
        vec![
            CameraInfo {
                id: "Integrated Camera".to_owned(),
                name: "Integrated Camera".to_owned(),
            },
            CameraInfo {
                id: "USB Webcam".to_owned(),
                name: "USB Webcam".to_owned(),
            },
        ]
    );

    let dshow_legacy = "\
[dshow @ 000001] DirectShow video devices (some may be both video and audio devices)
[dshow @ 000001]  \"HD Pro Webcam C920\"
[dshow @ 000001]     Alternative name \"@device_pnp_\\\\?\\usb#vid_2\"
[dshow @ 000001] DirectShow audio devices
[dshow @ 000001]  \"Desktop Microphone\"
";
    assert_eq!(
        parse_dshow_devices(dshow_legacy),
        vec![CameraInfo {
            id: "HD Pro Webcam C920".to_owned(),
            name: "HD Pro Webcam C920".to_owned(),
        }]
    );
    assert!(parse_dshow_devices("").is_empty());

    // Hostile / long / over-cap lists.
    let mut hostile_avf = String::from("AVFoundation video devices:\n");
    hostile_avf.push_str("[0] \x07EvilControlChar\n");
    hostile_avf.push_str("[1]   \n");
    let long_name = "A".repeat(1000);
    hostile_avf.push_str(&format!("[2] {long_name}\n"));
    for i in 3..(MAX_CAMERA_LIST + 40) {
        hostile_avf.push_str(&format!("[{i}] Camera {i}\n"));
    }
    let parsed_avf = parse_avfoundation_devices(&hostile_avf);
    assert_eq!(parsed_avf.len(), MAX_CAMERA_LIST);
    assert_eq!(parsed_avf[0].id, "2");
    assert!(parsed_avf[0].name.len() <= 200);

    let mut hostile_dshow = String::from("DirectShow video devices\n");
    hostile_dshow.push_str("\"Bad\x00Name\" (video)\n");
    hostile_dshow.push_str("\"\" (video)\n");
    hostile_dshow.push_str(&format!("\"{long_name}\" (video)\n"));
    for i in 0..(MAX_CAMERA_LIST + 40) {
        hostile_dshow.push_str(&format!("\"Cam {i}\" (video)\n"));
    }
    let parsed_dshow = parse_dshow_devices(&hostile_dshow);
    assert_eq!(parsed_dshow.len(), MAX_CAMERA_LIST);
    assert!(parsed_dshow[0].name.len() <= 200);
}

fn sine_pcm(sample_rate: u32, frames: usize, channels: u16, freq_hz: f64) -> Vec<i16> {
    let mut samples = Vec::with_capacity(frames * usize::from(channels));
    for i in 0..frames {
        let t = i as f64 / f64::from(sample_rate);
        let s = ((std::f64::consts::TAU * freq_hz * t).sin() * 12_000.0) as i16;
        for _ in 0..channels {
            samples.push(s);
        }
    }
    samples
}

#[test]
fn m85_s9_push_audio_after_video_truncation_keeps_audio_track()
-> Result<(), Box<dyn std::error::Error>> {
    let mut encoder = WebcamEncoder::new(
        320,
        180,
        30,
        Some(AudioSettings {
            sample_rate: 48_000,
            channels: 1,
        }),
    )?;
    assert!(encoder.push_frame(&synthetic_frame(320, 180, 0, 80))?);
    assert!(!encoder.push_frame(&synthetic_frame(320, 180, MAX_WEBCAM_MS + 1000, 160))?);
    assert!(encoder.truncated());

    let samples = sine_pcm(48_000, 24_000, 1, 440.0);
    encoder.push_audio(&samples, 0)?;

    let bytes = encoder.finish()?;
    let temp = TempMp4::from_bytes(&bytes)?;
    let file = VideoFile::open(&temp.0)?;
    assert_eq!(file.width(), 320);
    assert_eq!(file.height(), 180);
    assert!(
        file.has_audio(),
        "audio track must survive video truncation"
    );

    let pcm = VideoFile::decode_audio(&temp.0)?
        .ok_or("expected decoded audio PCM after video truncation")?;
    assert_eq!(pcm.sample_rate, 48_000);
    assert!(
        pcm.samples.len() >= 12_000,
        "expected ~0.5 s of decoded audio, got {} samples",
        pcm.samples.len()
    );
    let peak = pcm
        .samples
        .iter()
        .map(|s| i32::from(*s).abs())
        .max()
        .unwrap_or(0);
    assert!(
        peak > 1_000,
        "expected non-silent sine audio after video truncation, peak was {peak}"
    );
    Ok(())
}

#[test]
fn m85_s9_video_first_push_recording_and_channel_normalization()
-> Result<(), Box<dyn std::error::Error>> {
    // Unit-check channel normalization and resampling directly.
    let mono_rec = Recording {
        sample_rate: 48_000,
        channels: 1,
        samples: vec![100, -200, 300],
        truncated: false,
    };
    assert_eq!(
        normalize_audio_for_settings(
            &mono_rec,
            AudioSettings {
                sample_rate: 48_000,
                channels: 2,
            }
        ),
        vec![100, 100, -200, -200, 300, 300]
    );

    let stereo_trailing = Recording {
        sample_rate: 48_000,
        channels: 2,
        samples: vec![100, 300, -400, -200, 999],
        truncated: false,
    };
    assert_eq!(
        normalize_audio_for_settings(
            &stereo_trailing,
            AudioSettings {
                sample_rate: 48_000,
                channels: 1,
            }
        ),
        vec![200, -300]
    );

    let quad_rec = Recording {
        sample_rate: 48_000,
        channels: 4,
        samples: vec![100, 200, 300, 400, -100, -100, -100, -100],
        truncated: false,
    };
    assert_eq!(
        normalize_audio_for_settings(
            &quad_rec,
            AudioSettings {
                sample_rate: 48_000,
                channels: 1,
            }
        ),
        vec![250, -100]
    );
    assert_eq!(
        normalize_audio_for_settings(
            &quad_rec,
            AudioSettings {
                sample_rate: 48_000,
                channels: 2,
            }
        ),
        vec![250, 250, -100, -100]
    );

    // Rate mismatch resampling: 24 kHz -> 48 kHz doubles frame count.
    let half_rate = Recording {
        sample_rate: 24_000,
        channels: 1,
        samples: vec![1000; 2400],
        truncated: false,
    };
    let upsampled = normalize_audio_for_settings(
        &half_rate,
        AudioSettings {
            sample_rate: 48_000,
            channels: 1,
        },
    );
    assert_eq!(upsampled.len(), 4800);

    // Hostile / empty recordings produce empty output cleanly.
    let bad_zero_ch = Recording {
        sample_rate: 48_000,
        channels: 0,
        samples: vec![1, 2, 3],
        truncated: false,
    };
    assert!(
        normalize_audio_for_settings(
            &bad_zero_ch,
            AudioSettings {
                sample_rate: 48_000,
                channels: 1,
            }
        )
        .is_empty()
    );
    let bad_zero_rate = Recording {
        sample_rate: 0,
        channels: 1,
        samples: vec![1, 2, 3],
        truncated: false,
    };
    assert!(
        normalize_audio_for_settings(
            &bad_zero_rate,
            AudioSettings {
                sample_rate: 48_000,
                channels: 1,
            }
        )
        .is_empty()
    );

    // Round-trip (a): stream video frames first, then push mono mic into stereo encoder.
    let mut stereo_enc = WebcamEncoder::new(
        320,
        180,
        30,
        Some(AudioSettings {
            sample_rate: 48_000,
            channels: 2,
        }),
    )?;
    for i in 0..10_u64 {
        assert!(stereo_enc.push_frame(&synthetic_frame(320, 180, i * 33, (i * 20) as u8))?);
    }
    let mono_take = Recording {
        sample_rate: 48_000,
        channels: 1,
        samples: sine_pcm(48_000, 16_000, 1, 440.0),
        truncated: false,
    };
    stereo_enc.push_recording(&mono_take, 0)?;
    let bytes_stereo = stereo_enc.finish()?;
    let temp_stereo = TempMp4::from_bytes(&bytes_stereo)?;
    let file_stereo = VideoFile::open(&temp_stereo.0)?;
    assert!(file_stereo.has_audio());
    let pcm_stereo =
        VideoFile::decode_audio(&temp_stereo.0)?.ok_or("expected decoded stereo audio")?;
    assert_eq!(pcm_stereo.channels, 2);
    assert_eq!(pcm_stereo.sample_rate, 48_000);
    let stereo_peak = pcm_stereo
        .samples
        .iter()
        .map(|s| i32::from(*s).abs())
        .max()
        .unwrap_or(0);
    assert!(stereo_peak > 1_000);

    // Round-trip (b): stream video frames first, then push 4-ch 44.1 kHz mic into mono 48 kHz encoder.
    let mut mono_enc = WebcamEncoder::new(
        320,
        180,
        30,
        Some(AudioSettings {
            sample_rate: 48_000,
            channels: 1,
        }),
    )?;
    for i in 0..10_u64 {
        assert!(mono_enc.push_frame(&synthetic_frame(320, 180, i * 33, (i * 20) as u8))?);
    }
    let quad_44k = Recording {
        sample_rate: 44_100,
        channels: 4,
        samples: sine_pcm(44_100, 14_700, 4, 440.0),
        truncated: false,
    };
    mono_enc.push_recording(&quad_44k, 0)?;
    let bytes_mono = mono_enc.finish()?;
    let temp_mono = TempMp4::from_bytes(&bytes_mono)?;
    let file_mono = VideoFile::open(&temp_mono.0)?;
    assert!(file_mono.has_audio());
    let pcm_mono = VideoFile::decode_audio(&temp_mono.0)?.ok_or("expected decoded mono audio")?;
    assert_eq!(pcm_mono.channels, 1);
    assert_eq!(pcm_mono.sample_rate, 48_000);
    let mono_peak = pcm_mono
        .samples
        .iter()
        .map(|s| i32::from(*s).abs())
        .max()
        .unwrap_or(0);
    assert!(mono_peak > 1_000);
    Ok(())
}

#[test]
fn m85_s9_audio_track_configured_with_no_samples_finishes_cleanly()
-> Result<(), Box<dyn std::error::Error>> {
    for truncate_video in [false, true] {
        let mut encoder = WebcamEncoder::new(
            320,
            180,
            30,
            Some(AudioSettings {
                sample_rate: 48_000,
                channels: 1,
            }),
        )?;
        assert!(encoder.push_frame(&synthetic_frame(320, 180, 0, 50))?);
        assert!(encoder.push_frame(&synthetic_frame(320, 180, 33, 100))?);
        if truncate_video {
            assert!(!encoder.push_frame(&synthetic_frame(320, 180, MAX_WEBCAM_MS + 1000, 150))?);
            assert!(encoder.truncated());
        }
        // Finish without ever calling push_audio (e.g. mic failed or RecordError::Empty).
        let bytes = encoder.finish()?;
        let temp = TempMp4::from_bytes(&bytes)?;
        let mut file = VideoFile::open(&temp.0)?;
        assert_eq!(file.width(), 320);
        assert_eq!(file.height(), 180);
        let mut decoded = 0_usize;
        while file.next_frame()?.is_some() {
            decoded += 1;
        }
        assert!(decoded >= 1, "expected at least one decoded video frame");
        let _ = VideoFile::decode_audio(&temp.0)?;
    }
    Ok(())
}

#[test]
fn m85_s9_capture_args_and_validate_device_id() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = build_capture_args("0")?
        .into_iter()
        .map(|a| a.to_string_lossy().into_owned())
        .collect();

    #[cfg(target_os = "macos")]
    {
        let i_pos = args
            .iter()
            .position(|a| a == "-i")
            .ok_or("missing -i arg")?;
        let fr_pos = args
            .iter()
            .position(|a| a == "-framerate")
            .ok_or("missing -framerate arg on macOS")?;
        assert!(
            fr_pos + 1 < i_pos,
            "-framerate <fps> must appear before -i in {args:?}"
        );
        assert_eq!(args.get(fr_pos + 1).map(String::as_str), Some("30"));
        assert_eq!(args.get(i_pos + 1).map(String::as_str), Some("0:none"));
    }

    let vf_pos = args
        .iter()
        .position(|a| a == "-vf")
        .ok_or("missing -vf arg")?;
    let vf = args.get(vf_pos + 1).ok_or("missing -vf value")?;
    assert!(
        vf.contains("1280") && vf.contains("720"),
        "unexpected -vf: {vf}"
    );
    assert!(args.windows(2).any(|w| w == ["-f", "rawvideo"]));
    assert!(args.windows(2).any(|w| w == ["-pix_fmt", "rgba"]));
    assert_eq!(args.last().map(String::as_str), Some("pipe:1"));

    // Valid device IDs.
    assert_eq!(validate_device_id("0")?, "0");
    assert_eq!(validate_device_id(" /dev/video0 ")?, "/dev/video0");
    assert_eq!(
        validate_device_id("HD Pro Webcam C920")?,
        "HD Pro Webcam C920"
    );

    // Rejected device IDs.
    assert!(matches!(
        validate_device_id(""),
        Err(CameraError::Device(_))
    ));
    assert!(matches!(
        validate_device_id("   "),
        Err(CameraError::Device(_))
    ));
    assert!(matches!(
        validate_device_id("-0"),
        Err(CameraError::Device(_))
    ));
    assert!(matches!(
        validate_device_id("-f"),
        Err(CameraError::Device(_))
    ));
    assert!(matches!(
        validate_device_id("cam\x00name"),
        Err(CameraError::Device(_))
    ));
    assert!(matches!(
        validate_device_id("cam\nname"),
        Err(CameraError::Device(_))
    ));
    let too_long = "x".repeat(257);
    assert!(matches!(
        validate_device_id(&too_long),
        Err(CameraError::Device(_))
    ));
    Ok(())
}
