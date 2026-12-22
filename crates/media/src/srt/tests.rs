use super::{parse_srt, tidy_cues, to_srt, to_webvtt};
use crate::webvtt::{CaptionError, Cue, MAX_INPUT_BYTES, parse_webvtt};

fn cue(start_ms: u64, end_ms: u64, text: &str) -> Cue {
    Cue {
        start_ms,
        end_ms,
        text: text.to_owned(),
    }
}

#[test]
fn srt_with_bom_and_crlf_parses() {
    let input = "\u{feff}1\r\n00:00:01,000 --> 00:00:02,500\r\nHello\r\nworld\r\n\r\n2\r\n00:00:03,000 --> 00:00:04,000\r\n<i>Bye</i>\r\n";
    let cues = parse_srt(input.as_bytes()).expect("cues");
    assert_eq!(
        cues,
        vec![cue(1000, 2500, "Hello\nworld"), cue(3000, 4000, "Bye")]
    );
}

#[test]
fn srt_cue_settings_are_ignored() {
    let cues = parse_srt(b"1\n00:00:01,000 --> 00:00:02,000 align:start\nHi\n").expect("cues");
    assert_eq!(cues, vec![cue(1000, 2000, "Hi")]);
}

#[test]
fn srt_without_numbers_parses() {
    let cues = parse_srt(b"00:00:01.000 --> 00:00:02.000\nA\n\n00:01:00,250 --> 01:00:00,000\nB\n")
        .expect("cues");
    assert_eq!(
        cues,
        vec![cue(1000, 2000, "A"), cue(60_250, 3_600_000, "B")]
    );
}

#[test]
fn srt_with_no_cue_is_an_error() {
    assert_eq!(parse_srt(b""), Err(CaptionError::NoCues));
    assert_eq!(parse_srt(b"hello\n\nworld\n"), Err(CaptionError::NoCues));
}

#[test]
fn oversized_srt_is_refused() {
    let big = vec![b'a'; MAX_INPUT_BYTES + 1];
    assert!(matches!(
        parse_srt(&big),
        Err(CaptionError::TooLarge { .. })
    ));
}

#[test]
fn overlapping_cues_start_when_the_one_before_ends() {
    let mut cues = vec![cue(2000, 4000, "B"), cue(1000, 3000, "A")];
    tidy_cues(&mut cues, None);
    assert_eq!(cues, vec![cue(1000, 3000, "A"), cue(3000, 4000, "B")]);
}

#[test]
fn cues_are_cut_at_the_media_end() {
    let mut cues = vec![cue(1000, 3000, "A"), cue(2000, 4000, "B")];
    tidy_cues(&mut cues, Some(1500));
    assert_eq!(cues, vec![cue(1000, 1500, "A")]);
}

#[test]
fn tidy_drops_cues_left_empty() {
    let mut cues = vec![cue(1000, 3000, "A"), cue(1500, 2500, "inside")];
    tidy_cues(&mut cues, None);
    assert_eq!(cues, vec![cue(1000, 3000, "A")]);
}

#[test]
fn to_webvtt_round_trips_through_parse_webvtt() {
    let cues = vec![
        cue(1000, 2500, "Hello\nworld"),
        cue(3_723_004, 3_800_000, "B"),
    ];
    let vtt = to_webvtt(&cues);
    assert!(vtt.starts_with("WEBVTT\n\n00:00:01.000 --> 00:00:02.500\nHello\nworld\n\n"));
    assert!(vtt.contains("01:02:03.004 --> 01:03:20.000"));
    assert_eq!(parse_webvtt(vtt.as_bytes()), Ok(cues));
}

#[test]
fn to_webvtt_escapes_markup_and_skips_empty_lines() {
    let cues = vec![cue(0, 1000, "a <b> & c\n\n--> x")];
    let vtt = to_webvtt(&cues);
    assert!(vtt.contains("a &lt;b&gt; &amp; c\n--&gt; x\n"));
    assert_eq!(
        parse_webvtt(vtt.as_bytes()),
        Ok(vec![cue(0, 1000, "a <b> & c\n--> x")])
    );
}

#[test]
fn a_line_emptied_by_tag_stripping_does_not_split_the_cue() {
    let cues =
        parse_srt(b"00:00:00,000 --> 00:00:01,000\nOne\n<i></i>\n{\\an8}\nTwo\n").expect("cues");
    let vtt = to_webvtt(&cues);
    assert_eq!(parse_webvtt(vtt.as_bytes()).expect("vtt").len(), 1);
    assert!(vtt.contains("One\nTwo\n"), "{vtt:?}");
}

#[test]
fn a_huge_line_of_open_angle_brackets_is_read_in_linear_time() {
    let header = b"00:00:00,000 --> 00:00:01,000\n";
    let input_of = |brackets: usize| {
        let mut input = header.to_vec();
        input.extend(std::iter::repeat_n(b'<', brackets));
        input
    };
    let cues = parse_srt(&input_of(MAX_INPUT_BYTES - 64)).expect("cues");
    assert_eq!(cues.len(), 1);
    assert!(cues.first().is_some_and(|c| c.text.starts_with("<<<<")));

    // Growth, not a wall-clock limit: four times the brackets must not take
    // more than about eight times as long (best of 3). The smaller time is
    // floored at 50 ms, so the larger run may take up to 400 ms before this
    // fails: noise of a few ms on a slow machine cannot trip it. The sizes
    // stay at the input cap, so they cannot be enlarged further.
    let measure = |brackets: usize| {
        let input = input_of(brackets);
        (0..3)
            .map(|_| {
                let started = std::time::Instant::now();
                let _ = parse_srt(&input).expect("cues");
                started.elapsed()
            })
            .min()
            .unwrap_or_default()
    };
    let small = measure((MAX_INPUT_BYTES - 64) / 4).max(std::time::Duration::from_millis(50));
    let large = measure(MAX_INPUT_BYTES - 64).max(std::time::Duration::from_millis(50));
    assert!(
        large <= small * 8,
        "parsing grew faster than the line: quarter size took {small:?}, full size took {large:?}"
    );
}

#[test]
fn m85_s6_to_srt_roundtrip_and_skips_empty_cues() {
    let cues = vec![
        cue(1_000, 1_000, "zero length"),
        cue(1_500, 1_000, "reversed"),
        cue(500, 1_200, "   \n  "),
        cue(1_000, 2_500, "Hello\nworld"),
        cue(3_723_004, 3_800_000, "a <b> & c\n\n--> next"),
    ];
    let srt = to_srt(&cues);
    assert_eq!(
        srt,
        "1\n00:00:01,000 --> 00:00:02,500\nHello\nworld\n\n\
         2\n01:02:03,004 --> 01:03:20,000\na &lt;b&gt; &amp; c\n--&gt; next\n\n"
    );

    let tidy = vec![
        cue(1_000, 2_500, "Hello\nworld"),
        cue(3_723_004, 3_800_000, "a <b> & c\n--> next"),
    ];
    assert_eq!(
        parse_srt(to_srt(&tidy).as_bytes()),
        parse_webvtt(to_webvtt(&tidy).as_bytes())
    );
    assert_eq!(parse_srt(to_srt(&tidy).as_bytes()), Ok(tidy));
}

#[test]
fn m85_s6_bare_cr_does_not_split_cue_blocks() {
    let cues = vec![
        cue(500, 1_500, "  \r\r  "),
        cue(1_000, 2_500, "first\r\rsecond"),
        cue(3_000, 4_500, "one\rtwo\r\nthree"),
    ];
    let srt = to_srt(&cues);
    let vtt = to_webvtt(&cues);
    assert!(!srt.contains('\r'), "SRT must not contain raw CR: {srt:?}");
    assert!(
        !vtt.contains('\r'),
        "WebVTT must not contain raw CR: {vtt:?}"
    );
    assert!(srt.contains("first\nsecond\n\n"), "{srt:?}");
    assert!(vtt.contains("first\nsecond\n\n"), "{vtt:?}");

    let expected = vec![
        cue(1_000, 2_500, "first\nsecond"),
        cue(3_000, 4_500, "one\ntwo\nthree"),
    ];
    assert_eq!(parse_srt(srt.as_bytes()), Ok(expected.clone()));
    assert_eq!(parse_webvtt(vtt.as_bytes()), Ok(expected));
}
