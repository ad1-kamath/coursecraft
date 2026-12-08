use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use coursecraft_video::VideoFile;

use crate::camera::{
    CameraError, CameraFrame, CameraInfo, MAX_CAMERA_LIST, MAX_WEBCAM_HEIGHT, MAX_WEBCAM_MS,
    MAX_WEBCAM_WIDTH, WebcamEncoder, encode_take, parse_avfoundation_devices, parse_dshow_devices,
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
