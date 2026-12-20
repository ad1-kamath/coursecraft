//! M101 t1a: transcript sidecars, sentence spans, fuzzy sync.

use crate::{
    Course, SyncTarget, TranscriptWord, parse_transcript, plan_sync, sentence_spans,
    to_transcript_json, transcript_sidecar_keys, transcript_sidecar_src,
    transcript_sync::normalize_tokens, words_to_webvtt_cues,
};
use serde_json::json;

fn word(text: &str, start_ms: u64, end_ms: u64) -> TranscriptWord {
    TranscriptWord {
        text: text.to_owned(),
        start_ms,
        end_ms,
        confidence: None,
    }
}

#[test]
fn m101_t1a_sidecar_parse_sanitizes_hostile_input() {
    assert_eq!(transcript_sidecar_src("../a.wav"), None);
    assert_eq!(transcript_sidecar_src("https://x/a.wav"), None);
    assert_eq!(transcript_sidecar_src("/a.wav"), None);
    assert_eq!(transcript_sidecar_src("a\\b.wav"), None);
    assert_eq!(transcript_sidecar_src(""), None);
    assert_eq!(
        transcript_sidecar_src("audio/a.wav").as_deref(),
        Some("audio/a.wav.transcript.json")
    );

    let big = vec![b'x'; crate::MAX_TRANSCRIPT_BYTES + 1];
    assert_eq!(
        parse_transcript(&big),
        Err(crate::TranscriptError::TooLarge)
    );

    let bad_version = br#"{"schema_version":2,"model":"m","words":[]}"#;
    assert_eq!(
        parse_transcript(bad_version),
        Err(crate::TranscriptError::UnsupportedVersion(2))
    );

    let raw = br#"{"schema_version":1,"model":"m","words":[
        {"text":"  second  ","start_ms":500,"end_ms":400,"confidence":2.5},
        {"text":" ","start_ms":0,"end_ms":10},
        {"text":"first","start_ms":100,"end_ms":200,"confidence":0.5},
        {"text":"third","start_ms":900,"end_ms":1000,"confidence":-3.0}
    ]}"#;
    let t = parse_transcript(raw).expect("parse");
    let texts: Vec<&str> = t.words.iter().map(|w| w.text.as_str()).collect();
    assert_eq!(texts, ["first", "second", "third"]);
    assert_eq!(t.words[0].confidence, Some(0.5));
    // A non-finite confidence cannot survive JSON: serde writes null, parse drops it.
    let nan_t = crate::Transcript {
        schema_version: 1,
        model: "m".into(),
        aligner: None,
        language: String::new(),
        duration_ms: 0,
        words: vec![TranscriptWord {
            text: "x".into(),
            start_ms: 0,
            end_ms: 1,
            confidence: Some(f32::NAN),
        }],
    };
    let nan_rt =
        parse_transcript(&to_transcript_json(&nan_t).expect("nan json")).expect("nan parse");
    assert_eq!(
        nan_rt.words[0].confidence, None,
        "non-finite confidence dropped"
    );
    assert_eq!(t.words[1].confidence, Some(1.0), "clamped");
    assert_eq!(t.words[1].end_ms, 500, "end clamped to start");
    assert_eq!(t.words[2].confidence, Some(0.0), "clamped low");

    let json1 = to_transcript_json(&t).expect("json");
    let json2 = to_transcript_json(&t).expect("json2");
    assert_eq!(json1, json2, "deterministic");
    assert!(json1.ends_with(b"\n"));
    assert!(String::from_utf8_lossy(&json1).contains("\n  \"model\""));
    let reparsed = parse_transcript(&json1).expect("round trip");
    assert_eq!(reparsed, t);

    // Long word truncated on char boundary.
    let long = "é".repeat(200);
    let raw = format!(
        r#"{{"schema_version":1,"model":"m","words":[{{"text":"{long}","start_ms":0,"end_ms":1}}]}}"#
    );
    let t = parse_transcript(raw.as_bytes()).expect("long");
    assert_eq!(t.words[0].text.chars().count(), crate::MAX_WORD_CHARS);
}

#[test]
fn m101_t1a_sentence_spans_and_webvtt_cues() {
    let words = vec![
        word("Hello", 0, 200),
        word("world.", 200, 400),
        word("Next", 1300, 1500),
        word("sentence", 1500, 1700),
        word("here", 1700, 1900),
        word("now", 2700, 2900),
    ];
    let spans = sentence_spans(&words);
    assert_eq!(spans.len(), 3, "{spans:?}");
    assert_eq!(spans[0].text, "Hello world.");
    assert_eq!(spans[0].preview_words, "Hello world.");
    assert_eq!(spans[1].preview_words, "Next sentence here");
    assert_eq!(spans[1].start_word, 2);
    assert_eq!(spans[1].end_word, 5);
    assert_eq!(spans[2].text, "now");

    let long_sentence = vec![
        word("one", 0, 100),
        word("two", 100, 200),
        word("three", 200, 300),
        word("four", 300, 400),
    ];
    let spans = sentence_spans(&long_sentence);
    assert_eq!(spans[0].preview_words, "one two three …");

    // 24-word sentence cap without punctuation or long pauses.
    let run_on: Vec<_> = (0..30u64)
        .map(|i| word("w", i * 200, i * 200 + 150))
        .collect();
    let spans = sentence_spans(&run_on);
    assert_eq!(spans.len(), 2, "{spans:?}");
    assert_eq!(spans[0].start_word, 0);
    assert_eq!(spans[0].end_word, 24);
    assert_eq!(spans[1].start_word, 24);
    assert_eq!(spans[1].end_word, 30);

    assert!(sentence_spans(&[]).is_empty());
    assert!(words_to_webvtt_cues(&[], 84, 6000).is_empty());

    // Char cap: many short words, no terminal punctuation.
    let mut many = Vec::new();
    for i in 0..40u64 {
        many.push(word("word", i * 100, i * 100 + 50));
    }
    let cues = words_to_webvtt_cues(&many, 20, 6000);
    assert!(cues.len() > 1);
    assert!(
        cues.iter().all(|(_, _, text)| text.chars().count() <= 20),
        "{cues:?}"
    );

    // Duration cap: inter-word gaps stay below 600 ms so only max_duration_ms triggers breaks.
    let mut timed = Vec::new();
    for i in 0..10u64 {
        timed.push(word("w", i * 500, i * 500 + 450));
    }
    let cues = words_to_webvtt_cues(&timed, 84, 2500);
    assert!(cues.len() > 1 && cues.len() < timed.len(), "{cues:?}");
    assert!(cues.iter().all(|(s, e, _)| e - s <= 2500), "{cues:?}");

    // Pause >=600 breaks.
    let paused = vec![word("one", 0, 100), word("two", 800, 900)];
    let cues = words_to_webvtt_cues(&paused, 84, 6000);
    assert_eq!(cues.len(), 2, "{cues:?}");
}

#[test]
fn m101_t1a_normalize_tokens_whole_word_contractions() {
    // Contraction normalization must be whole-word anchored (never split "she's", "there's", "unit's").
    let norm = normalize_tokens("She's sure there's a way she'll check the unit's score");
    assert_eq!(
        norm,
        vec![
            "she", "is", "sure", "there", "is", "a", "way", "she", "will", "check", "the", "units",
            "score"
        ]
    );
    assert!(
        !norm
            .iter()
            .any(|t| matches!(t.as_str(), "s" | "t" | "un" | "it"))
    );

    let contraction_words = ["She's", "sure", "there's", "a", "way"]
        .iter()
        .enumerate()
        .map(|(i, t)| word(t, (i as u64) * 500, (i as u64) * 500 + 300))
        .collect::<Vec<_>>();
    let contraction_t = crate::Transcript {
        schema_version: 1,
        model: "m".into(),
        aligner: None,
        language: "en".into(),
        duration_ms: 3000,
        words: contraction_words,
    };
    let contraction_p = plan_sync(
        &[SyncTarget {
            object_id: "c".into(),
            part: None,
            text: "She is sure there is a way".into(),
        }],
        &contraction_t,
        200,
    );
    assert_eq!(contraction_p[0].start_ms, Some(200));
    assert!(!contraction_p[0].flagged, "{contraction_p:?}");
    assert!((contraction_p[0].score - 1.0).abs() < 1e-6);
}

#[test]
fn m101_t1a_fuzzy_sync_matches_and_flags_unmatched() {
    // Spoken intro (>= 10 words) before targets and >= 10 filler words between targets.
    let transcript_words = [
        // 0..12: spoken intro
        "Before", "we", "begin", "please", "take", "a", "moment", "to", "review", "all", "the",
        "notes.", // 12..17: target a (reworded)
        "Welcome", "to", "this", "course", "today.", // 17..28: 11 spoken filler words
        "As", "you", "listen", "closely", "remember", "every", "single", "detail", "from", "our",
        "guide.", // 28..32: target b (contraction)
        "We", "don't", "stop", "here.", // 32..43: 11 spoken filler words
        "Moving", "right", "along", "into", "another", "brief", "aside", "about", "daily",
        "practice", "habits.",
        // 43..47: target c (exact after unmatched target in the middle)
        "Second", "bullet", "point", "now.",
        // 47..51: partial match (2 of 4 words -> score 0.50 in [0.35, 0.55))
        "Final", "summary", "extra", "items.",
    ]
    .iter()
    .enumerate()
    .map(|(i, t)| word(t, (i as u64) * 1000, (i as u64) * 1000 + 400))
    .collect::<Vec<_>>();
    let transcript = crate::Transcript {
        schema_version: 1,
        model: "m".into(),
        aligner: None,
        language: "en".into(),
        duration_ms: 51_000,
        words: transcript_words,
    };
    let targets = vec![
        SyncTarget {
            object_id: "a".into(),
            part: None,
            text: "Welcome to the course today".into(),
        },
        SyncTarget {
            object_id: "b".into(),
            part: Some(1),
            text: "We do not stop here".into(),
        },
        // Unmatched target in the middle while transcript tokens remain after cursor.
        SyncTarget {
            object_id: "missing".into(),
            part: None,
            text: "Zebra quantum flux capacitor".into(),
        },
        SyncTarget {
            object_id: "c".into(),
            part: Some(2),
            text: "Second bullet point now".into(),
        },
        // Partial match in the 0.35 <= score < 0.55 band (2 of 4 words = 0.5).
        SyncTarget {
            object_id: "partial".into(),
            part: None,
            text: "Final summary closing checklist".into(),
        },
    ];
    let proposals = plan_sync(&targets, &transcript, 500);
    assert_eq!(proposals.len(), 5);
    assert_eq!(proposals[0].start_ms, Some(12_500), "{proposals:?}");
    assert!(!proposals[0].flagged, "{proposals:?}");
    assert!(proposals[0].score >= 0.55);
    assert_eq!(proposals[1].start_ms, Some(28_500), "{proposals:?}");
    assert!(!proposals[1].flagged);
    // Middle unmatched target is flagged with no timestamp or matched phrase, and does not break later matches.
    assert!(proposals[2].flagged, "{proposals:?}");
    assert_eq!(proposals[2].start_ms, None);
    assert!(proposals[2].matched_phrase.is_empty(), "{proposals:?}");
    assert!(proposals[2].score < 0.35, "{proposals:?}");
    // Subsequent target still matches cleanly.
    assert_eq!(proposals[3].start_ms, Some(43_500), "{proposals:?}");
    assert!(!proposals[3].flagged, "{proposals:?}");
    // Partial match in [0.35, 0.55) is flagged AND keeps its start_ms proposal.
    assert!(proposals[4].flagged, "{proposals:?}");
    assert!(
        proposals[4].score >= 0.35 && proposals[4].score < 0.55,
        "{proposals:?}"
    );
    assert_eq!(proposals[4].start_ms, Some(47_500), "{proposals:?}");
    assert!(!proposals[4].matched_phrase.is_empty(), "{proposals:?}");

    // Empty transcript / empty target never panic.
    let empty = crate::Transcript {
        schema_version: 1,
        model: String::new(),
        aligner: None,
        language: String::new(),
        duration_ms: 0,
        words: Vec::new(),
    };
    let p = plan_sync(&targets, &empty, 0);
    assert!(p.iter().all(|x| x.flagged && x.start_ms.is_none()));
    let blank = vec![SyncTarget {
        object_id: "x".into(),
        part: None,
        text: "   ".into(),
    }];
    let p = plan_sync(&blank, &transcript, 0);
    assert!(p[0].flagged && p[0].score == 0.0);

    // sidecar keys from a course with audio + video + image.
    let course: Course = serde_json::from_value(json!({
        "schema_version": 1, "id": "c1", "title": "T", "slide_size": {"w":1280,"h":720},
        "scenes": [{"id":"sc","title":"S","slides":[{"id":"s1","title":"S1","objects":[
            {"id":"a1","kind":{"type":"audio","src":"n.wav"},"frame":{"x":0,"y":0,"w":10,"h":10}},
            {"id":"v1","kind":{"type":"video","src":"v.mp4"},"frame":{"x":0,"y":0,"w":10,"h":10}},
            {"id":"i1","kind":{"type":"image","src":"p.png","alt":""},"frame":{"x":0,"y":0,"w":10,"h":10}}
        ]}]}]
    }))
    .expect("course");
    let keys = transcript_sidecar_keys(&course);
    assert!(keys.contains("n.wav.transcript.json"), "{keys:?}");
    assert!(keys.contains("v.mp4.transcript.json"));
    assert!(!keys.contains("p.png.transcript.json"));
}

#[test]
fn m101_final_writer_enforces_reader_cap_and_flags_fallback() {
    let mut transcript = crate::Transcript {
        schema_version: 1,
        model: "wav2vec2-base-960h".to_owned(),
        aligner: None,
        language: "en".to_owned(),
        duration_ms: 100,
        words: vec![word("Welcome", 0, 100)],
    };
    transcript.words[0].confidence = Some(0.0);
    let targets = [SyncTarget {
        object_id: "t".to_owned(),
        part: None,
        text: "Welcome".to_owned(),
    }];
    let proposal = &plan_sync(&targets, &transcript, 0)[0];
    assert!(proposal.flagged);
    assert_eq!(proposal.start_ms, Some(0));
    transcript.words = vec![word(&"x".repeat(128), 0, 100); 30_000];
    assert_eq!(
        to_transcript_json(&transcript),
        Err(crate::TranscriptError::TooLarge)
    );
}
