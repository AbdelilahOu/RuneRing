use std::fs;
use std::path::Path;

use runering_workers::{
    format_srt_subtitles, format_srt_timestamp, join_transcript_words, pcm_f32_le_to_f32,
    pcm_i16_le_to_f32, transcribe_media, transcribe_pcm_with_registry, AiPackRegistry,
    TranscribeOutputMode, TranscriptWord, UndoStore, WorkerError,
};
use tempfile::tempdir;

#[test]
fn srt_timestamp_formatting_handles_boundaries_and_clamps_negative() {
    assert_eq!(format_srt_timestamp(0.0), "00:00:00,000");
    assert_eq!(format_srt_timestamp(-3.5), "00:00:00,000");
    assert_eq!(format_srt_timestamp(f32::NAN), "00:00:00,000");
    assert_eq!(format_srt_timestamp(1.25), "00:00:01,250");
    assert_eq!(format_srt_timestamp(65.004), "00:01:05,004");
    assert_eq!(format_srt_timestamp(3661.999), "01:01:01,999");
}

#[test]
fn join_transcript_words_respects_join_flag() {
    let words = vec![
        TranscriptWord {
            text: "Hello,".to_owned(),
            start: 0.0,
            end: 0.4,
            join: false,
        },
        TranscriptWord {
            text: "world!".to_owned(),
            start: 0.5,
            end: 0.9,
            join: false,
        },
        TranscriptWord {
            text: "你".to_owned(),
            start: 1.0,
            end: 1.2,
            join: false,
        },
        TranscriptWord {
            text: "好".to_owned(),
            start: 1.2,
            end: 1.4,
            join: true,
        },
    ];
    assert_eq!(join_transcript_words(&words), "Hello, world! 你好");
}

#[test]
fn format_srt_subtitles_groups_sentences_and_pauses_cleanly() {
    let words = vec![
        TranscriptWord {
            text: "Hello".to_owned(),
            start: 0.1,
            end: 0.5,
            join: false,
        },
        TranscriptWord {
            text: "world.".to_owned(),
            start: 0.55,
            end: 1.0,
            join: false,
        },
        TranscriptWord {
            text: "Second".to_owned(),
            start: 2.5,
            end: 2.9,
            join: false,
        },
        TranscriptWord {
            text: "line!".to_owned(),
            start: 3.0,
            end: 3.4,
            join: false,
        },
    ];

    let srt = format_srt_subtitles(&words);
    assert_eq!(
        srt,
        "1\n00:00:00,100 --> 00:00:01,000\nHello world.\n\n2\n00:00:02,500 --> 00:00:03,400\nSecond line!\n"
    );
}

#[test]
fn pcm_conversion_helpers_decode_little_endian_samples() {
    let mut i16_bytes = Vec::new();
    i16_bytes.extend_from_slice(&0i16.to_le_bytes());
    i16_bytes.extend_from_slice(&16384i16.to_le_bytes());
    i16_bytes.extend_from_slice(&(-32768i16).to_le_bytes());
    let samples = pcm_i16_le_to_f32(&i16_bytes);
    assert_eq!(samples.len(), 3);
    assert!((samples[0] - 0.0).abs() < 1e-6);
    assert!((samples[1] - 0.5).abs() < 1e-6);
    assert!((samples[2] - (-1.0)).abs() < 1e-6);

    let mut f32_bytes = Vec::new();
    f32_bytes.extend_from_slice(&0.25f32.to_le_bytes());
    f32_bytes.extend_from_slice(&2.5f32.to_le_bytes());
    f32_bytes.extend_from_slice(&f32::NAN.to_le_bytes());
    let f32_samples = pcm_f32_le_to_f32(&f32_bytes);
    assert_eq!(f32_samples, vec![0.25, 1.0, 0.0]);
}

#[test]
fn transcribe_without_tinyasr_pack_returns_actionable_error() {
    let dir = tempdir().unwrap();
    let media_path = dir.path().join("sample.wav");
    fs::write(&media_path, b"not-even-decoded-when-pack-missing").unwrap();

    let registry = AiPackRegistry::new(dir.path().join("packs"));
    let undo = UndoStore::open_in_memory().unwrap();

    let err = transcribe_media(
        &media_path,
        TranscribeOutputMode::CopyText,
        &registry,
        &undo,
    )
    .unwrap_err();
    match err {
        WorkerError::InvalidInput(msg) => {
            assert!(msg.contains("TinyASR Speech"), "unexpected error: {msg}");
            assert!(
                msg.contains("Settings -> Local AI"),
                "expected Settings -> Local AI hint: {msg}"
            );
        }
        other => panic!("expected InvalidInput, got {other:?}"),
    }

    let err2 = transcribe_pcm_with_registry(&[0.0; 1600], &registry).unwrap_err();
    assert!(err2.to_string().contains("TinyASR Speech"));

    let err3 = transcribe_media(
        Path::new("/tmp/does-not-exist-runering-audio-99999.wav"),
        TranscribeOutputMode::TxtFile,
        &registry,
        &undo,
    )
    .unwrap_err();
    assert!(err3.to_string().contains("does not exist"));
}
