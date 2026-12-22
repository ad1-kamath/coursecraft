use craft_image_codecs::web::{GifFrame, encode_gif_animated};
use craft_image_codecs::{ChannelLayout, EncodeOptions, Format, Image};

use crate::animation::{MAX_ANIMATION_FRAMES, clamp_frame_delay_ms, decode_animation};
use crate::svg::{MAX_SVG_BYTES, decode_svg, svg_natural_size};
use crate::{
    FontFileStyle, Limits, MAX_FONT_BYTES, MediaError, decode_image, decode_image_fitted,
    encode_png_rgba, font_info,
};

use crate::text_metrics::{INTER_BOLD, INTER_ITALIC, INTER_REGULAR};

fn make_png_2x2() -> Vec<u8> {
    let pixels = [
        255, 0, 0, 255, // (0, 0)
        0, 255, 0, 255, // (1, 0)
        0, 0, 255, 255, // (0, 1)
        255, 255, 255, 128, // (1, 1)
    ];
    encode_png_rgba(2, 2, &pixels).expect("PNG encoding failed")
}

fn make_jpeg_2x2() -> Vec<u8> {
    let rgb = vec![200, 50, 50, 50, 200, 50, 50, 50, 200, 200, 200, 200];
    let image = Image::from_u8(2, 2, ChannelLayout::Rgb, rgb).expect("2x2 image");
    craft_image_codecs::encode(&image, Format::Jpeg, &EncodeOptions::default())
        .expect("JPEG encoding failed")
}

fn make_animated_gif_2x2() -> Vec<u8> {
    // Red, then blue.
    make_gif(&[[255, 0, 0, 255], [0, 0, 255, 255]], &[100, 100])
}

#[test]
fn decodes_2x2_png() {
    let bytes = make_png_2x2();
    let img = decode_image(&bytes, &Limits::default()).expect("failed to decode PNG");
    assert_eq!(img.width, 2);
    assert_eq!(img.height, 2);
    assert_eq!(img.pixels.len(), 16);
    // pixel (0, 0)
    assert_eq!(&img.pixels[0..4], &[255, 0, 0, 255]);
    // pixel (1, 0)
    assert_eq!(&img.pixels[4..8], &[0, 255, 0, 255]);
    // pixel (0, 1)
    assert_eq!(&img.pixels[8..12], &[0, 0, 255, 255]);
    // pixel (1, 1)
    assert_eq!(&img.pixels[12..16], &[255, 255, 255, 128]);
}

#[test]
fn decodes_2x2_jpeg() {
    let bytes = make_jpeg_2x2();
    let img = decode_image(&bytes, &Limits::default()).expect("failed to decode JPEG");
    assert_eq!(img.width, 2);
    assert_eq!(img.height, 2);
    assert_eq!(img.pixels.len(), 16);
    // JPEG converts to RGBA with alpha = 255
    assert_eq!(img.pixels[3], 255);
    assert_eq!(img.pixels[7], 255);
    assert_eq!(img.pixels[11], 255);
    assert_eq!(img.pixels[15], 255);
}

#[test]
fn decodes_first_frame_of_gif() {
    let bytes = make_animated_gif_2x2();
    let img = decode_image(&bytes, &Limits::default()).expect("failed to decode GIF");
    assert_eq!(img.width, 2);
    assert_eq!(img.height, 2);
    assert_eq!(img.pixels.len(), 16);
    // First frame is solid red
    for chunk in img.pixels.as_chunks::<4>().0 {
        assert_eq!(chunk, &[255, 0, 0, 255]);
    }
}

#[test]
fn rejects_empty_input() {
    let err = decode_image(&[], &Limits::default()).expect_err("empty should fail");
    assert_eq!(err, MediaError::Unsupported);
}

#[test]
fn rejects_random_bytes() {
    let random_data = [0x12, 0x34, 0x56, 0x78, 0x9A, 0xBC, 0xDE, 0xF0];
    let err = decode_image(&random_data, &Limits::default()).expect_err("random should fail");
    assert_eq!(err, MediaError::Unsupported);
}

#[test]
fn rejects_truncated_bytes() {
    let png = make_png_2x2();
    assert!(png.len() > 10);
    // Truncate PNG to first 12 bytes (signature is present, but IHDR is truncated)
    let truncated = &png[..12];
    let err = decode_image(truncated, &Limits::default()).expect_err("truncated should fail");
    assert!(matches!(err, MediaError::Corrupt(_)));
}

#[test]
fn rejects_image_over_width_limit() {
    let png = make_png_2x2();
    let limits = Limits {
        max_width: 1,
        max_height: 10,
        max_decoded_bytes: 1024,
    };
    let err = decode_image(&png, &limits).expect_err("over width limit should fail");
    assert_eq!(
        err,
        MediaError::TooLarge {
            width: 2,
            height: 2
        }
    );
}

#[test]
fn rejects_image_over_height_limit() {
    let png = make_png_2x2();
    let limits = Limits {
        max_width: 10,
        max_height: 1,
        max_decoded_bytes: 1024,
    };
    let err = decode_image(&png, &limits).expect_err("over height limit should fail");
    assert_eq!(
        err,
        MediaError::TooLarge {
            width: 2,
            height: 2
        }
    );
}

#[test]
fn rejects_image_over_bytes_limit() {
    let png = make_png_2x2();
    // 2x2 RGBA is 16 bytes. Cap at 15.
    let limits = Limits {
        max_width: 10,
        max_height: 10,
        max_decoded_bytes: 15,
    };
    let err = decode_image(&png, &limits).expect_err("over bytes limit should fail");
    assert_eq!(
        err,
        MediaError::TooLarge {
            width: 2,
            height: 2
        }
    );
}

/// U-01: `decode_image_fitted` downscales oversized rasters while preserving
/// exact natural dimensions, skips downscaling for already-small images, and
/// rejects hostile/empty/oversized inputs with `Err`.
#[test]
fn u01_decode_image_fitted_downscales_and_preserves_natural_dims() {
    let pixels = vec![42u8; 1280 * 720 * 4];
    let large_png = encode_png_rgba(1280, 720, &pixels).expect("encode 1280x720 png");

    // Downscale to <= 384 px preserving 16:9 aspect ratio and natural [1280, 720].
    let (fitted, natural) = decode_image_fitted(&large_png, Some((384, 384)), &Limits::default())
        .expect("decode fitted 1280x720");
    assert_eq!(natural, [1280, 720]);
    assert!(fitted.width >= 1 && fitted.width <= 384);
    assert!(fitted.height >= 1 && fitted.height <= 384);
    assert_eq!((fitted.width, fitted.height), (384, 216));
    assert_eq!(
        fitted.pixels.len(),
        (fitted.width as usize) * (fitted.height as usize) * 4
    );

    // None max_dim returns full resolution.
    let (full, full_natural) =
        decode_image_fitted(&large_png, None, &Limits::default()).expect("decode full 1280x720");
    assert_eq!(full_natural, [1280, 720]);
    assert_eq!((full.width, full.height), (1280, 720));

    // Already small image skips downscaling.
    let small_png = make_png_2x2();
    let (small, small_natural) =
        decode_image_fitted(&small_png, Some((384, 384)), &Limits::default())
            .expect("decode small png");
    assert_eq!(small_natural, [2, 2]);
    assert_eq!((small.width, small.height), (2, 2));

    // Zero max_dim is treated safely without panicking.
    let (zero_guard, zero_natural) =
        decode_image_fitted(&small_png, Some((0, 0)), &Limits::default())
            .expect("zero max_dim should not panic");
    assert_eq!(zero_natural, [2, 2]);
    assert_eq!((zero_guard.width, zero_guard.height), (2, 2));

    // Hostile, empty, truncated, and over-limit inputs return Err.
    assert_eq!(
        decode_image_fitted(&[], Some((384, 384)), &Limits::default()),
        Err(MediaError::Unsupported)
    );
    assert_eq!(
        decode_image_fitted(
            &[1, 2, 3, 4, 5, 6, 7, 8],
            Some((384, 384)),
            &Limits::default()
        ),
        Err(MediaError::Unsupported)
    );
    assert!(matches!(
        decode_image_fitted(&large_png[..12], Some((384, 384)), &Limits::default()),
        Err(MediaError::Corrupt(_))
    ));
    let tight = Limits {
        max_width: 640,
        max_height: 640,
        max_decoded_bytes: 64 * 1024 * 1024,
    };
    assert_eq!(
        decode_image_fitted(&large_png, Some((384, 384)), &tight),
        Err(MediaError::TooLarge {
            width: 1280,
            height: 720
        })
    );
}

/// Build a tiny but valid single-font sfnt with a `name` table and, optionally,
/// an OS/2 table. `fs_type == None` omits OS/2 entirely; `licence == None`
/// omits the name ID 13 record.
#[path = "test_font.rs"]
mod test_font;

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn m100_51_odd_weight_250_uses_name_for_thin_and_extralight() {
    let folder = test_font::FontFixtureFolder::new(env!("CARGO_MANIFEST_DIR"));
    let weights = [100, 200, 300, 400, 500, 600, 700, 800, 900];
    let names = [
        "Thin",
        "ExtraLight",
        "Light",
        "Regular",
        "Medium",
        "SemiBold",
        "Bold",
        "ExtraBold",
        "Black",
    ];
    for italic in [false, true] {
        for (weight, name) in weights.into_iter().zip(names) {
            let style = if italic {
                format!("{name} Italic")
            } else {
                name.to_owned()
            };
            let legacy = format!("Montserrat {name}");
            let stored = if weight < 300 { 250 } else { weight };
            let bytes = test_font::weighted_font(
                stored,
                &[(1, &legacy), (2, &style), (16, "Montserrat"), (17, &style)],
            );
            std::fs::write(folder.0.join(format!("{style}.ttf")), bytes).unwrap();
        }
    }
    let index = crate::system_fonts::SystemFontIndex::from_folders(std::slice::from_ref(&folder.0));
    for italic in [false, true] {
        assert_eq!(index.weights("Montserrat", italic), weights);
        for (weight, name) in [(100, "Thin"), (200, "ExtraLight")] {
            let alias = format!("Montserrat {name}");
            let (_, face) = index.resolve_weighted(&alias, 400, italic).unwrap();
            let suffix = if italic { " Italic" } else { "" };
            assert_eq!(face.weight, weight);
            assert_eq!(face.path, folder.0.join(format!("{name}{suffix}.ttf")));
        }
    }
}

#[test]
fn m100_51_sane_multiple_of_100_wins_over_name_and_whole_word_matching() {
    for (stored, names, weight, style) in [
        (
            600,
            vec![(1, "Test"), (17, "Light")],
            600,
            FontFileStyle::Bold,
        ),
        (
            475,
            vec![(1, "Test Highlight"), (17, "Highlight")],
            500,
            FontFileStyle::Regular,
        ),
        (
            250,
            vec![(1, "Test"), (17, "Extra-Light Italic")],
            200,
            FontFileStyle::Italic,
        ),
        (
            275,
            vec![(1, "Test"), (2, "Demi Bold"), (17, "Display")],
            600,
            FontFileStyle::Bold,
        ),
        (
            0,
            vec![(1, "Test_Ultra-Light"), (2, "Display")],
            200,
            FontFileStyle::Regular,
        ),
        (
            u16::MAX,
            vec![(1, "Test"), (17, "Thin Oblique")],
            100,
            FontFileStyle::Italic,
        ),
    ] {
        let info = font_info(&test_font::weighted_font(stored, &names)).unwrap();
        assert_eq!((info.weight, info.style), (weight, style), "{names:?}");
    }
    for (raw, expected) in [
        (f32::NAN, 400),
        (f32::INFINITY, 400),
        (0.0, 400),
        (f32::MAX, 900),
    ] {
        assert_eq!(crate::font::resolve_weight(raw, "", || None), expected);
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn m101_58_aptos_display_with_wws_names_indexes_separately_from_aptos() {
    let folder = test_font::FontFixtureFolder::new(env!("CARGO_MANIFEST_DIR"));

    // Aptos: 300/400/600/700/800/900 + italic
    for (weight, name, italic) in [
        (300, "Light", false),
        (400, "Regular", false),
        (600, "SemiBold", false),
        (700, "Bold", false),
        (800, "ExtraBold", false),
        (900, "Black", false),
        (400, "Italic", true),
    ] {
        let legacy = if matches!(name, "Regular" | "Bold" | "Italic") {
            "Aptos".to_owned()
        } else {
            format!("Aptos {name}")
        };
        let bytes = test_font::weighted_font(
            weight,
            &[(1, &legacy), (2, name), (16, "Aptos"), (17, name)],
        );
        std::fs::write(folder.0.join(format!("Aptos-{name}.ttf")), bytes).unwrap();
        let _ = italic;
    }

    // Aptos Display: 400/600/700 + italic, with WWS ID 21/22
    for (weight, id1, id2, id17, id22, file) in [
        (
            400,
            "Aptos Display",
            "Regular",
            "Display",
            "Regular",
            "Aptos-Display.ttf",
        ),
        (
            600,
            "Aptos Display SemiBold",
            "Regular",
            "Display SemiBold",
            "SemiBold",
            "Aptos-Display-SemiBold.ttf",
        ),
        (
            700,
            "Aptos Display",
            "Bold",
            "Display Bold",
            "Bold",
            "Aptos-Display-Bold.ttf",
        ),
        (
            400,
            "Aptos Display",
            "Italic",
            "Display Italic",
            "Italic",
            "Aptos-Display-Italic.ttf",
        ),
    ] {
        let bytes = test_font::weighted_font(
            weight,
            &[
                (1, id1),
                (2, id2),
                (16, "Aptos"),
                (17, id17),
                (21, "Aptos Display"),
                (22, id22),
            ],
        );
        std::fs::write(folder.0.join(file), bytes).unwrap();
    }

    let index = crate::system_fonts::SystemFontIndex::from_folders(std::slice::from_ref(&folder.0));
    let family_names: Vec<&str> = index.families().iter().map(|f| f.name.as_str()).collect();
    assert!(family_names.contains(&"Aptos"), "got {family_names:?}");
    assert!(
        family_names.contains(&"Aptos Display"),
        "got {family_names:?}"
    );

    assert_eq!(
        index.weights("Aptos", false),
        [300, 400, 600, 700, 800, 900]
    );
    assert_eq!(index.weights("Aptos", true), [400]);
    assert_eq!(index.weights("Aptos Display", false), [400, 600, 700]);
    assert_eq!(index.weights("Aptos Display", true), [400]);

    let (_, aptos_reg) = index.resolve_weighted("Aptos", 400, false).unwrap();
    assert_eq!(aptos_reg.path, folder.0.join("Aptos-Regular.ttf"));
    let (_, aptos_bold) = index.resolve_weighted("Aptos", 700, false).unwrap();
    assert_eq!(aptos_bold.path, folder.0.join("Aptos-Bold.ttf"));

    let (_, display_reg) = index.resolve_weighted("Aptos Display", 400, false).unwrap();
    assert_eq!(display_reg.path, folder.0.join("Aptos-Display.ttf"));
    let (_, display_semi) = index.resolve_weighted("Aptos Display", 600, false).unwrap();
    assert_eq!(
        display_semi.path,
        folder.0.join("Aptos-Display-SemiBold.ttf")
    );
    let (_, display_bold) = index.resolve_weighted("Aptos Display", 700, false).unwrap();
    assert_eq!(display_bold.path, folder.0.join("Aptos-Display-Bold.ttf"));
    let (_, display_italic) = index.resolve_weighted("Aptos Display", 400, true).unwrap();
    assert_eq!(
        display_italic.path,
        folder.0.join("Aptos-Display-Italic.ttf")
    );

    let display_fam = index.find_family("Aptos Display").unwrap();
    assert!(
        !display_fam
            .aliases
            .iter()
            .any(|a| a.eq_ignore_ascii_case("Aptos")),
        "Aptos Display must not alias Aptos: {:?}",
        display_fam.aliases
    );

    // Check face_family behavior on Aptos Display Regular vs SemiBold.
    let reg_bytes = std::fs::read(folder.0.join("Aptos-Display.ttf")).unwrap();
    assert_eq!(font_info(&reg_bytes).unwrap().face_family, None);
    let semi_bytes = std::fs::read(folder.0.join("Aptos-Display-SemiBold.ttf")).unwrap();
    assert_eq!(
        font_info(&semi_bytes).unwrap().face_family.as_deref(),
        Some("Aptos Display SemiBold")
    );
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn m101_58_aptos_display_without_wws_names_and_narrow_index_separately() {
    let folder = test_font::FontFixtureFolder::new(env!("CARGO_MANIFEST_DIR"));

    // Aptos Regular & Bold
    std::fs::write(
        folder.0.join("Aptos.ttf"),
        test_font::weighted_font(
            400,
            &[(1, "Aptos"), (2, "Regular"), (16, "Aptos"), (17, "Regular")],
        ),
    )
    .unwrap();
    std::fs::write(
        folder.0.join("Aptos-Bold.ttf"),
        test_font::weighted_font(
            700,
            &[(1, "Aptos"), (2, "Bold"), (16, "Aptos"), (17, "Bold")],
        ),
    )
    .unwrap();

    // Aptos Display WITHOUT Name ID 21/22
    std::fs::write(
        folder.0.join("Aptos-Display.ttf"),
        test_font::weighted_font(
            400,
            &[
                (1, "Aptos Display"),
                (2, "Regular"),
                (16, "Aptos"),
                (17, "Display"),
            ],
        ),
    )
    .unwrap();
    std::fs::write(
        folder.0.join("Aptos-Display-SemiBold.ttf"),
        test_font::weighted_font(
            600,
            &[
                (1, "Aptos Display SemiBold"),
                (2, "Regular"),
                (16, "Aptos"),
                (17, "Display SemiBold"),
            ],
        ),
    )
    .unwrap();
    std::fs::write(
        folder.0.join("Aptos-Display-Bold.ttf"),
        test_font::weighted_font(
            700,
            &[
                (1, "Aptos Display"),
                (2, "Bold"),
                (16, "Aptos"),
                (17, "Display Bold"),
            ],
        ),
    )
    .unwrap();

    // Aptos Narrow WITHOUT Name ID 21/22
    std::fs::write(
        folder.0.join("Aptos-Narrow.ttf"),
        test_font::weighted_font(
            400,
            &[
                (1, "Aptos Narrow"),
                (2, "Regular"),
                (16, "Aptos"),
                (17, "Narrow"),
            ],
        ),
    )
    .unwrap();

    // Montserrat with weight-only legacy names (Thin at weight 250, Regular, ExtraBold)
    std::fs::write(
        folder.0.join("Montserrat-Thin.ttf"),
        test_font::weighted_font(
            250,
            &[
                (1, "Montserrat Thin"),
                (2, "Regular"),
                (16, "Montserrat"),
                (17, "Thin"),
            ],
        ),
    )
    .unwrap();
    std::fs::write(
        folder.0.join("Montserrat-Regular.ttf"),
        test_font::weighted_font(
            400,
            &[
                (1, "Montserrat"),
                (2, "Regular"),
                (16, "Montserrat"),
                (17, "Regular"),
            ],
        ),
    )
    .unwrap();
    std::fs::write(
        folder.0.join("Montserrat-ExtraBold.ttf"),
        test_font::weighted_font(
            800,
            &[
                (1, "Montserrat ExtraBold"),
                (2, "Regular"),
                (16, "Montserrat"),
                (17, "ExtraBold"),
            ],
        ),
    )
    .unwrap();

    let index = crate::system_fonts::SystemFontIndex::from_folders(std::slice::from_ref(&folder.0));
    let family_names: Vec<&str> = index.families().iter().map(|f| f.name.as_str()).collect();
    assert_eq!(
        family_names,
        vec!["Aptos", "Aptos Display", "Aptos Narrow", "Montserrat"]
    );
    assert_eq!(index.weights("Aptos", false), [400, 700]);
    assert_eq!(index.weights("Aptos Display", false), [400, 600, 700]);
    assert_eq!(index.weights("Aptos Narrow", false), [400]);
    assert_eq!(index.weights("Montserrat", false), [100, 400, 800]);

    let (_, aptos_reg) = index.resolve_weighted("Aptos", 400, false).unwrap();
    assert_eq!(aptos_reg.path, folder.0.join("Aptos.ttf"));
    let (_, display_bold) = index.resolve_weighted("Aptos Display", 700, false).unwrap();
    assert_eq!(display_bold.path, folder.0.join("Aptos-Display-Bold.ttf"));
    let (_, narrow_reg) = index.resolve_weighted("Aptos Narrow", 400, false).unwrap();
    assert_eq!(narrow_reg.path, folder.0.join("Aptos-Narrow.ttf"));
    let (_, mont_extra) = index
        .resolve_weighted("Montserrat ExtraBold", 400, false)
        .unwrap();
    assert_eq!(mont_extra.weight, 800);
    assert_eq!(mont_extra.path, folder.0.join("Montserrat-ExtraBold.ttf"));
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn m101_58_alias_does_not_shadow_canonical_family_during_scan() {
    let folder = test_font::FontFixtureFolder::new(env!("CARGO_MANIFEST_DIR"));
    std::fs::write(
        folder.0.join("A-Alpha.ttf"),
        test_font::weighted_font(
            400,
            &[(1, "Beta"), (2, "Regular"), (16, "Alpha"), (17, "Regular")],
        ),
    )
    .unwrap();
    std::fs::write(
        folder.0.join("B-Beta.ttf"),
        test_font::weighted_font(400, &[(1, "Beta"), (2, "Regular")]),
    )
    .unwrap();

    let index = crate::system_fonts::SystemFontIndex::from_folders(std::slice::from_ref(&folder.0));
    let family_names: Vec<&str> = index.families().iter().map(|f| f.name.as_str()).collect();
    assert_eq!(family_names, vec!["Alpha", "Beta"]);
    assert_eq!(index.find_family("Beta").unwrap().name, "Beta");
    let (_, beta_face) = index.resolve_weighted("Beta", 400, false).unwrap();
    assert_eq!(beta_face.path, folder.0.join("B-Beta.ttf"));
}

#[test]
fn m101_58_matching_id1_id16_ending_in_roman_not_truncated() {
    let bytes = test_font::weighted_font(
        400,
        &[
            (1, "Times New Roman"),
            (2, "Regular"),
            (16, "Times New Roman"),
            (17, "MT"),
        ],
    );
    assert_eq!(font_info(&bytes).unwrap().family, "Times New Roman");
}

fn synthetic_font(fs_type: Option<u16>, licence: Option<&str>) -> Vec<u8> {
    fn u16be(out: &mut Vec<u8>, value: u16) {
        out.extend_from_slice(&value.to_be_bytes());
    }
    fn u32be(out: &mut Vec<u8>, value: u32) {
        out.extend_from_slice(&value.to_be_bytes());
    }

    let family: Vec<u16> = "Test Family".encode_utf16().collect();
    let licence_units: Vec<u16> = licence.unwrap_or_default().encode_utf16().collect();

    let has_os2 = fs_type.is_some();
    let num_tables = u16::from(has_os2) + 1;
    let os2_offset = 12u32 + 16 * u32::from(num_tables);
    let os2_len = 78u32;
    let name_offset = if has_os2 {
        os2_offset + os2_len
    } else {
        os2_offset
    };

    let num_records = u16::from(licence.is_some()) + 1;
    let string_offset = 6u16 + 12 * num_records;
    let name_len =
        u32::from(string_offset) + 2 * family.len() as u32 + 2 * licence_units.len() as u32;

    let mut out = Vec::new();
    u32be(&mut out, 0x0001_0000); // sfntVersion: TrueType
    u16be(&mut out, num_tables);
    u16be(&mut out, 0); // searchRange
    u16be(&mut out, 0); // entrySelector
    u16be(&mut out, 0); // rangeShift

    if has_os2 {
        u32be(&mut out, 0x4F53_2F32); // 'OS/2'
        u32be(&mut out, 0); // checksum
        u32be(&mut out, os2_offset);
        u32be(&mut out, os2_len);
    }
    u32be(&mut out, 0x6E61_6D65); // 'name'
    u32be(&mut out, 0);
    u32be(&mut out, name_offset);
    u32be(&mut out, name_len);

    if let Some(fs) = fs_type {
        debug_assert_eq!(out.len() as u32, os2_offset);
        u16be(&mut out, 0); // version
        u16be(&mut out, 0); // xAvgCharWidth
        u16be(&mut out, 400); // usWeightClass
        u16be(&mut out, 5); // usWidthClass
        u16be(&mut out, fs); // fsType
        out.resize(os2_offset as usize + os2_len as usize, 0);
    }

    debug_assert_eq!(out.len() as u32, name_offset);
    u16be(&mut out, 0); // format
    u16be(&mut out, num_records);
    u16be(&mut out, string_offset);

    // Family name (name ID 1), en-US.
    u16be(&mut out, 3); // platformID: Windows
    u16be(&mut out, 1); // encodingID: Unicode BMP
    u16be(&mut out, 0x0409); // languageID: en-US
    u16be(&mut out, 1);
    u16be(&mut out, (2 * family.len()) as u16);
    u16be(&mut out, 0);
    if licence.is_some() {
        // Licence text (name ID 13), en-US.
        u16be(&mut out, 3);
        u16be(&mut out, 1);
        u16be(&mut out, 0x0409);
        u16be(&mut out, 13);
        u16be(&mut out, (2 * licence_units.len()) as u16);
        u16be(&mut out, (2 * family.len()) as u16);
    }
    for unit in family {
        u16be(&mut out, unit);
    }
    for unit in licence_units {
        u16be(&mut out, unit);
    }
    out
}

#[test]
fn font_info_reads_family_and_style_from_the_name_table() {
    let regular = font_info(INTER_REGULAR).expect("read Inter Regular");
    assert_eq!(regular.family, "Inter");
    assert_eq!(regular.style, FontFileStyle::Regular);

    let bold = font_info(INTER_BOLD).expect("read Inter Bold");
    assert_eq!(bold.family, "Inter");
    assert_eq!(bold.style, FontFileStyle::Bold);

    let italic = font_info(INTER_ITALIC).expect("read Inter Italic");
    assert_eq!(italic.family, "Inter");
    assert_eq!(italic.style, FontFileStyle::Italic);
}

#[test]
fn font_info_reads_embedding_restriction() {
    let restricted = font_info(&synthetic_font(Some(0x0002), None)).expect("read restricted font");
    assert!(restricted.embedding_restricted);

    // Other fsType bits do not count as restricted embedding.
    let unrestricted = font_info(&synthetic_font(Some(0x0004), None)).expect("read open font");
    assert!(!unrestricted.embedding_restricted);

    // No OS/2 table means no restriction.
    let no_os2 = font_info(&synthetic_font(None, None)).expect("read font without OS/2");
    assert!(!no_os2.embedding_restricted);
}

#[test]
fn font_info_reads_and_cleans_licence() {
    let with_licence = font_info(&synthetic_font(
        Some(0),
        Some("  Licensed \u{0007} for testing.  "),
    ))
    .expect("read font with licence");
    assert_eq!(
        with_licence.licence.as_deref(),
        Some("Licensed  for testing.")
    );

    let no_licence = font_info(&synthetic_font(Some(0), None)).expect("read font without licence");
    assert_eq!(no_licence.licence, None);

    let empty = font_info(&synthetic_font(Some(0), Some("   "))).expect("read blank licence");
    assert_eq!(empty.licence, None);

    let long = "x".repeat(250);
    let capped = font_info(&synthetic_font(Some(0), Some(&long))).expect("read long licence");
    assert_eq!(capped.licence.as_deref().map(str::len), Some(200));
}

#[test]
fn font_info_rejects_bad_and_oversized_files() {
    assert!(matches!(
        font_info(b"this is not a font"),
        Err(MediaError::InvalidFont(_))
    ));
    assert!(matches!(font_info(&[]), Err(MediaError::InvalidFont(_))));
    let oversized = vec![0u8; MAX_FONT_BYTES.saturating_add(1)];
    assert!(matches!(
        font_info(&oversized),
        Err(MediaError::FontTooLarge { .. })
    ));
}

#[test]
fn encodes_and_decodes_2x2_png() {
    let pixels: Vec<u8> = vec![
        255, 0, 0, 255, // red
        0, 255, 0, 255, // green
        0, 0, 255, 255, // blue
        255, 255, 0, 128, // yellow semi-transparent
    ];
    let encoded = encode_png_rgba(2, 2, &pixels).expect("encode 2x2 png");
    assert!(encoded.starts_with(b"\x89PNG\r\n\x1a\n"));

    let decoded = decode_image(&encoded, &Limits::default()).expect("decode encoded png");
    assert_eq!(decoded.width, 2);
    assert_eq!(decoded.height, 2);
    assert_eq!(decoded.pixels, pixels);
}

#[test]
fn encode_png_rejects_zero_or_mismatched_dimensions() {
    assert!(encode_png_rgba(0, 10, &[]).is_err());
    assert!(encode_png_rgba(10, 0, &[]).is_err());
    assert!(encode_png_rgba(2, 2, &[0, 0, 0]).is_err());
}

// ---------------------------------------------------------------- SVG tests

fn simple_svg(width: u32, height: u32) -> Vec<u8> {
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}" viewBox="0 0 {width} {height}"><rect width="{width}" height="{height}" fill="#ff0000"/></svg>"##
    )
    .into_bytes()
}

#[test]
fn svg_decodes_at_two_sizes_with_pixels() {
    let bytes = simple_svg(40, 20);
    for (w, h) in [(8u32, 4u32), (40, 20)] {
        let image = decode_svg(&bytes, (w, h), &Limits::default()).expect("decode SVG");
        assert_eq!((image.width, image.height), (w, h));
        assert_eq!(image.pixels.len(), (w * h * 4) as usize);
        for pixel in image.pixels.as_chunks::<4>().0 {
            assert_eq!(pixel, &[255, 0, 0, 255]);
        }
    }
}

#[test]
fn svg_natural_size_reads_width_and_height() {
    assert_eq!(svg_natural_size(&simple_svg(40, 20)), Some((40.0, 20.0)));
}

#[test]
fn svg_external_reference_is_blocked() {
    let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="4" height="4" viewBox="0 0 4 4">
        <rect width="4" height="4" fill="#00ff00"/>
        <image xlink:href="file:///etc/passwd" width="4" height="4"/>
        <image href="https://example.com/picture.png" width="4" height="4"/>
    </svg>"##;
    // The rectangle still renders; the external images are dropped, never read.
    let image = decode_svg(svg, (4, 4), &Limits::default()).expect("decode SVG");
    for pixel in image.pixels.as_chunks::<4>().0 {
        assert_eq!(pixel, &[0, 255, 0, 255]);
    }
}

#[test]
fn svg_rejects_garbage_and_oversized_input_without_panicking() {
    assert!(matches!(
        decode_svg(b"not an svg at all", (4, 4), &Limits::default()),
        Err(MediaError::Corrupt(_))
    ));
    let oversized = vec![b' '; MAX_SVG_BYTES.saturating_add(1)];
    assert!(matches!(
        decode_svg(&oversized, (4, 4), &Limits::default()),
        Err(MediaError::SvgTooLarge { .. })
    ));
    assert_eq!(svg_natural_size(b"not an svg"), None);
}

#[test]
fn svg_output_is_clamped_to_the_pixel_cap() {
    let limits = Limits {
        max_width: 10,
        max_height: 10,
        max_decoded_bytes: 100,
    };
    let image = decode_svg(&simple_svg(40, 20), (1000, 1000), &limits).expect("decode SVG");
    assert!(image.width <= 10 && image.height <= 10);
    assert!(u64::from(image.width) * u64::from(image.height) * 4 <= 100);
}

// --------------------------------------------------------- animation tests

/// A looping 2×2 GIF: one solid frame per colour (alpha ignored), delays in ms.
fn make_gif(frames: &[[u8; 4]], delays_ms: &[u32]) -> Vec<u8> {
    let frames: Vec<GifFrame> = frames
        .iter()
        .zip(delays_ms)
        .map(|(colour, delay)| GifFrame {
            indices: vec![0; 4],
            palette: vec![[colour[0], colour[1], colour[2]]],
            transparent: None,
            delay_cs: u16::try_from(delay / 10).expect("delay"),
        })
        .collect();
    encode_gif_animated(2, 2, &frames, true).expect("encode GIF")
}

fn put_u24(out: &mut Vec<u8>, value: u32) {
    let value = value & 0x00FF_FFFF;
    out.extend_from_slice(&value.to_le_bytes()[..3]);
}

fn riff_chunk(out: &mut Vec<u8>, fourcc: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(fourcc);
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out.extend_from_slice(data);
    if data.len() % 2 == 1 {
        out.push(0);
    }
}

fn still_webp_lossless(pixels: &[u8], width: u32, height: u32) -> Vec<u8> {
    let image = Image::from_u8(width, height, ChannelLayout::Rgba, pixels.to_vec()).expect("image");
    craft_image_codecs::encode(&image, Format::WebP, &EncodeOptions::default())
        .expect("encode still WebP")
}

/// Build a minimal animated WebP around still lossless VP8L frames using
/// `image`'s encoder. ANMF/ANIM/VP8X follow the WebP container format.
fn make_animated_webp_2x2(delays_ms: &[u32]) -> Vec<u8> {
    let width = 2u32;
    let height = 2u32;
    let mut frames = Vec::new();
    for (index, delay) in delays_ms.iter().enumerate() {
        let colour = if index % 2 == 0 { 200 } else { 40 };
        let pixels: Vec<u8> = std::iter::repeat_n([colour, 40, 200, 255], 4)
            .flatten()
            .collect();
        let still = still_webp_lossless(&pixels, width, height);
        let size = u32::from_le_bytes([still[16], still[17], still[18], still[19]]) as usize;
        let vp8l = still.get(20..20 + size).expect("VP8L payload");

        let mut anmf = Vec::new();
        put_u24(&mut anmf, 0); // x / 2
        put_u24(&mut anmf, 0); // y / 2
        put_u24(&mut anmf, width - 1);
        put_u24(&mut anmf, height - 1);
        put_u24(&mut anmf, *delay);
        anmf.push(0x02); // do not blend: replace the canvas
        riff_chunk(&mut anmf, b"VP8L", vp8l);
        frames.push(anmf);
    }

    let mut chunks = Vec::new();
    let mut vp8x = vec![0x02 | 0x10, 0, 0, 0];
    put_u24(&mut vp8x, width - 1);
    put_u24(&mut vp8x, height - 1);
    riff_chunk(&mut chunks, b"VP8X", &vp8x);

    let mut anim = vec![0, 0, 0, 0];
    anim.extend_from_slice(&0u16.to_le_bytes()); // loop forever
    riff_chunk(&mut chunks, b"ANIM", &anim);
    for frame in &frames {
        riff_chunk(&mut chunks, b"ANMF", frame);
    }

    let mut out = Vec::new();
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&((chunks.len() + 4) as u32).to_le_bytes());
    out.extend_from_slice(b"WEBP");
    out.extend_from_slice(&chunks);
    out
}

#[test]
fn gif_animation_decodes_frames_and_delays() {
    let bytes = make_gif(&[[255, 0, 0, 255], [0, 0, 255, 255]], &[100, 40]);
    let animation = decode_animation(&bytes, &Limits::default())
        .expect("decode GIF")
        .expect("animated GIF");
    assert_eq!(animation.frames.len(), 2);
    assert_eq!(animation.frames[0].delay_ms, 100);
    assert_eq!(animation.frames[1].delay_ms, 40);
    assert_eq!((animation.width, animation.height), (2, 2));
    assert_eq!(animation.frame_index_at(0), 0);
    assert_eq!(animation.frame_index_at(99), 0);
    assert_eq!(animation.frame_index_at(100), 1);
    assert_eq!(animation.frame_index_at(140), 0); // loop
}

#[test]
fn tiny_and_zero_delays_become_one_hundred_ms() {
    let bytes = make_gif(&[[1, 2, 3, 255], [4, 5, 6, 255]], &[0, 10]);
    let animation = decode_animation(&bytes, &Limits::default())
        .expect("decode GIF")
        .expect("animated GIF");
    assert_eq!(animation.frames[0].delay_ms, 100);
    assert_eq!(animation.frames[1].delay_ms, 100);
    assert_eq!(clamp_frame_delay_ms(0), 100);
    assert_eq!(clamp_frame_delay_ms(10), 100);
    assert_eq!(clamp_frame_delay_ms(15), 20);
    assert_eq!(clamp_frame_delay_ms(50_000), 10_000);
}

#[test]
fn webp_animation_decodes_frames_and_delays() {
    let bytes = make_animated_webp_2x2(&[60, 120]);
    let animation = decode_animation(&bytes, &Limits::default())
        .expect("decode WebP")
        .expect("animated WebP");
    assert_eq!(animation.frames.len(), 2);
    assert_eq!(animation.frames[0].delay_ms, 60);
    assert_eq!(animation.frames[1].delay_ms, 120);
    assert_eq!(animation.frame_index_at(59), 0);
    assert_eq!(animation.frame_index_at(60), 1);
    assert_eq!(animation.frame_index_at(180), 0);
}

#[test]
fn still_images_are_not_animations() {
    assert_eq!(
        decode_animation(&make_png_2x2(), &Limits::default()).expect("PNG is not animation"),
        None
    );
    let still = still_webp_lossless(
        &[255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 9, 9, 9, 255],
        2,
        2,
    );
    assert_eq!(
        decode_animation(&still, &Limits::default()).expect("still WebP is not animation"),
        None
    );
}

#[test]
fn animation_frame_cap_is_enforced() {
    let colours: Vec<[u8; 4]> = (0..=MAX_ANIMATION_FRAMES)
        .map(|index| [index as u8, 0, 0, 255])
        .collect();
    let delays = vec![20u32; colours.len()];
    let bytes = make_gif(&colours, &delays);
    assert!(matches!(
        decode_animation(&bytes, &Limits::default()),
        Err(MediaError::AnimationTooLarge { .. })
    ));
}

#[test]
fn animation_decoded_size_cap_is_enforced() {
    let bytes = make_gif(&[[255, 0, 0, 255], [0, 0, 255, 255]], &[100, 100]);
    let limits = Limits {
        max_width: 10,
        max_height: 10,
        max_decoded_bytes: 8,
    };
    assert!(matches!(
        decode_animation(&bytes, &limits),
        Err(MediaError::AnimationTooLarge { .. }) | Err(MediaError::TooLarge { .. })
    ));
}

#[test]
fn fs_type_allows_restricted_when_permissive_bit_also_set() {
    let preview_also =
        font_info(&synthetic_font(Some(0x0006), None)).expect("restricted + preview&print");
    assert!(!preview_also.embedding_restricted);

    let editable_also =
        font_info(&synthetic_font(Some(0x000A), None)).expect("restricted + editable");
    assert!(!editable_also.embedding_restricted);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn system_font_index_handles_lookup_fallback_ttc_corrupt_and_missing_dirs() {
    use crate::system_fonts::SystemFontIndex;

    let dir = std::env::temp_dir().join("coursecraft-media-sysfont-test");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp font dir");

    // Empty dir -> empty index.
    assert!(
        SystemFontIndex::from_folders(std::slice::from_ref(&dir))
            .families()
            .is_empty()
    );
    // Missing dir -> empty index.
    assert!(
        SystemFontIndex::from_folders(&[dir.join("does-not-exist")])
            .families()
            .is_empty()
    );

    // Copy a real repo font under a different filename, plus a corrupt file.
    let dm_serif =
        include_bytes!("../../../examples/healthy-habits/media/fonts/dm-serif-display-regular.ttf");
    let font_path = dir.join("custom-display.ttf");
    std::fs::write(&font_path, dm_serif).expect("write dm serif");
    std::fs::write(dir.join("corrupt.ttf"), b"not a font").expect("write corrupt");

    // Build a 2-face .ttc collection from two copies of synthetic_font,
    // shifting each face's table offsets by its start offset in the collection.
    let mut f1 = synthetic_font(Some(0x0000), None);
    let mut f2 = synthetic_font(Some(0x0002), None);
    let header_len = 12u32 + 2 * 4;
    let off1 = header_len;
    let off2 = off1 + f1.len() as u32;
    let shift_offsets = |sfnt: &mut [u8], delta: u32| {
        let num_tables = u16::from_be_bytes([sfnt[4], sfnt[5]]) as usize;
        for i in 0..num_tables {
            let entry = 12 + i * 16;
            let orig = u32::from_be_bytes([
                sfnt[entry + 8],
                sfnt[entry + 9],
                sfnt[entry + 10],
                sfnt[entry + 11],
            ]);
            let shifted = (orig + delta).to_be_bytes();
            sfnt[entry + 8..entry + 12].copy_from_slice(&shifted);
        }
    };
    shift_offsets(&mut f1, off1);
    shift_offsets(&mut f2, off2);
    let mut ttc = Vec::new();
    ttc.extend_from_slice(b"ttcf");
    ttc.extend_from_slice(&0x0001_0000u32.to_be_bytes());
    ttc.extend_from_slice(&2u32.to_be_bytes());
    ttc.extend_from_slice(&off1.to_be_bytes());
    ttc.extend_from_slice(&off2.to_be_bytes());
    ttc.extend_from_slice(&f1);
    ttc.extend_from_slice(&f2);
    std::fs::write(dir.join("pair.ttc"), &ttc).expect("write ttc");

    let index = crate::system_fonts::SystemFontIndex::from_folders(std::slice::from_ref(&dir));
    for ch in (0x10f000..0x10f000 + 3000).filter_map(char::from_u32) {
        assert!(index.face_covering(ch, None).is_none());
    }
    crate::system_fonts::SCANS.with_borrow(|counts| {
        assert_eq!(counts.get(&dir.join("pair.ttc")), Some(&(1, 2)));
    });
    assert!(index.has_family("dm serif display"));
    assert!(index.has_family("  DM Serif Display  "));
    assert!(index.has_family("test family"));
    assert_eq!(
        index.find_family("Test Family").map(|f| f.name.as_str()),
        Some("Test Family")
    );

    // Style fallback: Bold requested when only Regular exists -> resolves to Regular.
    let (fam, face) = index
        .resolve_face("DM SERIF DISPLAY", FontFileStyle::Bold)
        .expect("resolve with fallback to regular");
    assert_eq!(fam.name, "DM Serif Display");
    assert_eq!(face.style, FontFileStyle::Regular);

    // Removing the file after indexing (before loading bytes) returns None without crashing.
    let index_uncached = SystemFontIndex::from_folders(std::slice::from_ref(&dir));
    let (_, uncached_face) = index_uncached
        .resolve_face("DM Serif Display", FontFileStyle::Regular)
        .expect("resolve before delete");
    std::fs::remove_file(&font_path).expect("remove font file");
    assert!(index_uncached.load_face_bytes(uncached_face).is_none());

    // Now load from the first index? No, file was deleted; test load_face_bytes on existing ttc.
    let (_, ttc_face) = index
        .resolve_face("Test Family", FontFileStyle::Regular)
        .expect("resolve ttc face");
    assert!(index.load_face_bytes(ttc_face).is_some());

    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn m53_b55_resolve_face_falls_back_to_only_face_for_heavy_single_weight_family() {
    use std::time::{SystemTime, UNIX_EPOCH};

    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock")
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("coursecraft-m53-b55-{stamp}"));
    std::fs::create_dir_all(&dir).expect("create temp dir");

    let mut heavy = synthetic_font(Some(0), None);
    // OS/2 starts at offset 44 (12-byte sfnt header + two 16-byte table records);
    // usWeightClass is at OS/2 + 4 = 48..50.
    heavy[48..50].copy_from_slice(&900u16.to_be_bytes());
    let info = font_info(&heavy).expect("read heavy synthetic font");
    assert_eq!(info.style, FontFileStyle::Bold);

    std::fs::write(dir.join("HeavyOnly.ttf"), &heavy).expect("write heavy font");

    let index = crate::system_fonts::SystemFontIndex::from_folders(std::slice::from_ref(&dir));
    let (fam, face) = index
        .resolve_face("Test Family", FontFileStyle::Regular)
        .expect("heavy-only family must still resolve when Regular is requested");
    assert_eq!(fam.name, "Test Family");
    assert_eq!(face.style, FontFileStyle::Bold);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn system_index_keeps_every_weight_and_picks_the_nearest() {
    use crate::system_fonts::SystemFontIndex;
    let dir =
        std::env::temp_dir().join(format!("coursecraft-media-weights-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("dir");
    std::fs::write(dir.join("regular.ttf"), INTER_REGULAR).expect("write");
    std::fs::write(dir.join("bold.ttf"), INTER_BOLD).expect("write");
    std::fs::write(dir.join("italic.ttf"), INTER_ITALIC).expect("write");

    let info = crate::font_info(INTER_BOLD).expect("info");
    assert_eq!((info.weight, info.italic), (700, false));
    assert!(crate::font_info(INTER_ITALIC).expect("info").italic);

    let index = SystemFontIndex::from_folders(std::slice::from_ref(&dir));
    assert_eq!(index.weights("Inter", false), [400, 700]);
    assert_eq!(index.weights("Inter", true), [400]);
    let weight_of = |w: u16, italic: bool| {
        index
            .resolve_weighted("Inter", w, italic)
            .map(|(_, face)| (face.weight, face.italic))
    };
    // Up to 500 lighter faces win ties; above, heavier ones.
    assert_eq!(weight_of(300, false), Some((400, false)));
    assert_eq!(weight_of(550, false), Some((700, false)));
    assert_eq!(weight_of(900, false), Some((700, false)));
    // No bold italic installed: the italic face, not an upright one.
    assert_eq!(weight_of(700, true), Some((400, true)));
    // The old style lookup still finds the regular and bold faces.
    let (_, bold) = index
        .resolve_face("Inter", FontFileStyle::Bold)
        .expect("bold");
    assert_eq!(bold.weight, 700);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn picture_size_reads_png_and_jpeg_headers() {
    use crate::picture_size;
    assert_eq!(picture_size(&make_png_2x2()), Some((2, 2)));
    assert_eq!(picture_size(&make_jpeg_2x2()), Some((2, 2)));
    let wide = encode_png_rgba(7, 3, &[0; 7 * 3 * 4]).unwrap();
    assert_eq!(picture_size(&wide), Some((7, 3)));
    assert_eq!(picture_size(b"<svg viewBox=\"0 0 10 10\"/>"), None);
    assert_eq!(picture_size(b"not a picture"), None);
    assert_eq!(picture_size(&wide[..20]), None, "a cut header");
}

#[test]
fn hunt0170_c_font_info_absurd_family_names_never_panic() {
    let rtl = "فونت نمایش";
    let long = "A".repeat(500);
    for name in ["", "   ", "\t\n", long.as_str(), rtl, "Bad\u{0007}Name"] {
        let bytes = test_font::weighted_font(400, &[(1, name), (2, "Regular")]);
        match font_info(&bytes) {
            Ok(info) => {
                assert!(!info.family.is_empty(), "empty family for {name:?}");
                assert!(
                    info.family.chars().count() <= 64,
                    "family not capped: {}",
                    info.family.len()
                );
                assert!(!info.family.chars().any(char::is_control));
                if name == rtl {
                    assert_eq!(info.family, rtl);
                }
                if name == long.as_str() {
                    assert_eq!(info.family.chars().count(), 64);
                }
                if name == "Bad\u{0007}Name" {
                    assert_eq!(info.family, "BadName");
                }
            }
            Err(err) => {
                assert!(
                    name.trim().is_empty(),
                    "valid name {name:?} rejected: {err}"
                );
            }
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn hunt0170_c_font_index_handles_many_weights_and_duplicate_family_spellings() {
    let folder = test_font::FontFixtureFolder::new(env!("CARGO_MANIFEST_DIR"));
    // 50 faces across the weight range with mixed case family spellings.
    for i in 0..50u16 {
        let weight = 100 + (i % 9) * 100;
        let family = if i % 2 == 0 {
            "Brand Font"
        } else {
            "brand font"
        };
        let bytes = test_font::weighted_font(weight, &[(1, family), (2, "Regular"), (16, family)]);
        std::fs::write(folder.0.join(format!("Brand-{i}.ttf")), bytes).unwrap();
    }
    let index = crate::system_fonts::SystemFontIndex::from_folders(std::slice::from_ref(&folder.0));
    let families = index.families();
    assert_eq!(
        families.len(),
        1,
        "mixed-case spellings should merge: {families:?}"
    );
    let weights = index.weights(families[0].name.as_str(), false);
    assert_eq!(weights.len(), 9, "weights: {weights:?}");
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn hunt0180_system_fonts_duplicate_family_loses_second_face() {
    use crate::system_fonts::SystemFontIndex;

    let dir = std::env::temp_dir().join(format!(
        "coursecraft-hunt0180-dup-family-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("dir");

    // Two files with the same family name and weight. The first has no usable
    // cmap; the second is a real font that draws 'A'. The index keeps only the
    // first face for that (family, weight, italic), so coverage lookup loses
    // every glyph the second file could have supplied.
    let good =
        include_bytes!("../../../examples/healthy-habits/media/fonts/dm-serif-display-regular.ttf");
    let mut broken = good.to_vec();
    let num_tables = u16::from_be_bytes([broken[4], broken[5]]) as usize;
    let mut renamed = false;
    for i in 0..num_tables {
        let off = 12 + i * 16;
        if &broken[off..off + 4] == b"cmap" {
            broken[off..off + 4].copy_from_slice(b"cmpx");
            renamed = true;
            break;
        }
    }
    assert!(renamed, "fixture has a cmap table");
    std::fs::write(dir.join("a_broken.ttf"), &broken).expect("write broken");
    std::fs::write(dir.join("b_good.ttf"), good).expect("write good");

    let index = SystemFontIndex::from_folders(std::slice::from_ref(&dir));
    assert!(
        index.face_covering('A', None).is_some(),
        "the second same-family font covers 'A' and must stay in the coverage index"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn m108_b11_collection_face_index_prefers_exact_weight_then_style() {
    let make_face = |index: u32, subfamily: &str, style: FontFileStyle, weight: u16| {
        (
            index,
            crate::FontInfo {
                family: "Sample Sans".to_owned(),
                subfamily: subfamily.to_owned(),
                style,
                weight,
                italic: matches!(style, FontFileStyle::Italic | FontFileStyle::BoldItalic),
                face_family: None,
                embedding_restricted: false,
                licence: None,
            },
            Vec::new(),
        )
    };
    let faces = vec![
        make_face(0, "Light", FontFileStyle::Regular, 300),
        make_face(1, "Regular", FontFileStyle::Regular, 400),
        make_face(2, "SemiBold", FontFileStyle::Bold, 600),
        make_face(3, "Bold", FontFileStyle::Bold, 700),
    ];
    assert_eq!(
        crate::font::collection_face_index(&faces, "Sample Sans", Some(700), |s| {
            s == FontFileStyle::Bold
        }),
        3,
        "exact 700 Bold beats an earlier 600 Bold face"
    );
    assert_eq!(
        crate::font::collection_face_index(&faces, "Sample Sans", Some(400), |s| {
            s == FontFileStyle::Regular
        }),
        1,
        "exact 400 Regular beats an earlier 300 Regular face"
    );
    let without_700 = vec![
        make_face(0, "Light", FontFileStyle::Regular, 300),
        make_face(1, "SemiBold", FontFileStyle::Bold, 600),
    ];
    assert_eq!(
        crate::font::collection_face_index(&without_700, "Sample Sans", Some(700), |s| {
            s == FontFileStyle::Bold
        }),
        1,
        "falls back to (family, style) 600 Bold when no 700 face exists"
    );
}
