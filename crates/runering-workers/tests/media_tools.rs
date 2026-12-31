use std::fs;
use std::path::Path;
use std::process::Command;

use tempfile::tempdir;

use runering_workers::tools::media::{
    change_media_speed, compress_video, convert_audio, crop_video, extract_audio,
    extract_audio_waveform, extract_video_filmstrip, extract_video_frame_rgba, join_media_clips,
    probe_media_duration, remove_audio, save_video_frames, trim_media, video_to_gif, AudioFormat,
    FfmpegRunner,
};
use runering_workers::{UndoStore, WorkerError};

/// Generates a tiny 1-second 160x120 MP4 with a sine-wave audio track using host `ffmpeg`.
fn generate_test_video(path: &Path) {
    let status = Command::new("ffmpeg")
        .args([
            "-y",
            "-f",
            "lavfi",
            "-i",
            "testsrc=duration=1:size=160x120:rate=15",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=440:duration=1",
            "-c:v",
            "libx264",
            "-pix_fmt",
            "yuv420p",
            "-c:a",
            "aac",
            "-shortest",
        ])
        .arg(path)
        .output()
        .expect("run ffmpeg to generate test video");
    assert!(
        status.status.success(),
        "ffmpeg test video generation failed: {}",
        String::from_utf8_lossy(&status.stderr)
    );
}

/// Generates a tiny 1-second WAV sine-wave audio file using host `ffmpeg`.
fn generate_test_wav(path: &Path) {
    let status = Command::new("ffmpeg")
        .args([
            "-y",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=440:duration=1",
            "-c:a",
            "pcm_s16le",
        ])
        .arg(path)
        .output()
        .expect("run ffmpeg to generate test wav");
    assert!(
        status.status.success(),
        "ffmpeg test wav generation failed: {}",
        String::from_utf8_lossy(&status.stderr)
    );
}

#[test]
fn missing_ffmpeg_binary_returns_command_failed() {
    let dir = tempdir().unwrap();
    let undo = UndoStore::open_in_memory().unwrap();
    let dummy_video = dir.path().join("clip.mp4");
    let dummy_audio = dir.path().join("tone.wav");
    fs::write(&dummy_video, b"not-a-real-mp4").unwrap();
    fs::write(&dummy_audio, b"not-a-real-wav").unwrap();

    let runner = FfmpegRunner::with_binary("nonexistent-ffmpeg-bin");
    assert!(!runner.is_available());

    for res in [
        runner.compress_video(&dummy_video, 28, &undo),
        runner.trim_media(&dummy_video, 0.0, 1.0, &undo),
        runner.video_to_gif(&dummy_video, 10, 120, &undo),
        runner.extract_audio(&dummy_video, AudioFormat::Mp3, &undo),
        runner.convert_audio(&dummy_audio, AudioFormat::Flac, &undo),
        runner.change_media_speed(&dummy_video, 1.5, &undo),
        runner.remove_audio(&dummy_video, &undo),
        runner.save_video_frames(&dummy_video, 1.0, &undo),
        runner.join_media_clips(&[dummy_video.clone(), dummy_video.clone()], &undo),
        runner.crop_video(&dummy_video, 80, 60, 0, 0, &undo),
    ] {
        match res {
            Err(WorkerError::CommandFailed {
                cmd,
                status,
                stderr,
            }) => {
                assert_eq!(cmd, "nonexistent-ffmpeg-bin");
                assert_eq!(status, None);
                assert!(stderr.contains("not found"));
            }
            other => panic!("expected CommandFailed for missing binary, got {other:?}"),
        }
    }
}

#[test]
fn invalid_parameters_rejected_before_spawning_ffmpeg() {
    let dir = tempdir().unwrap();
    let undo = UndoStore::open_in_memory().unwrap();
    let dummy = dir.path().join("clip.mp4");
    fs::write(&dummy, b"stub").unwrap();

    // Using a nonexistent binary proves validation fails before spawning ffmpeg.
    let runner = FfmpegRunner::with_binary("nonexistent-ffmpeg-bin");

    assert!(matches!(
        runner.compress_video(&dummy, 52, &undo),
        Err(WorkerError::InvalidInput(_))
    ));
    assert!(matches!(
        runner.trim_media(&dummy, -0.5, 1.0, &undo),
        Err(WorkerError::InvalidInput(_))
    ));
    assert!(matches!(
        runner.trim_media(&dummy, 0.0, 0.0, &undo),
        Err(WorkerError::InvalidInput(_))
    ));
    assert!(matches!(
        runner.trim_media(&dummy, 0.0, -2.0, &undo),
        Err(WorkerError::InvalidInput(_))
    ));
    assert!(matches!(
        runner.video_to_gif(&dummy, 0, 120, &undo),
        Err(WorkerError::InvalidInput(_))
    ));
    assert!(matches!(
        runner.video_to_gif(&dummy, 10, 0, &undo),
        Err(WorkerError::InvalidInput(_))
    ));
    assert!(matches!(
        runner.change_media_speed(&dummy, 0.24, &undo),
        Err(WorkerError::InvalidInput(_))
    ));
    assert!(matches!(
        runner.change_media_speed(&dummy, 4.1, &undo),
        Err(WorkerError::InvalidInput(_))
    ));
    assert!(matches!(
        runner.change_media_speed(&dummy, f32::NAN, &undo),
        Err(WorkerError::InvalidInput(_))
    ));
    assert!(matches!(
        runner.save_video_frames(&dummy, 0.0, &undo),
        Err(WorkerError::InvalidInput(_))
    ));
    assert!(matches!(
        runner.save_video_frames(&dummy, -1.0, &undo),
        Err(WorkerError::InvalidInput(_))
    ));
    assert!(matches!(
        runner.save_video_frames(&dummy, f32::NAN, &undo),
        Err(WorkerError::InvalidInput(_))
    ));
    assert!(matches!(
        runner.join_media_clips(&[], &undo),
        Err(WorkerError::InvalidInput(_))
    ));
    assert!(matches!(
        runner.join_media_clips(std::slice::from_ref(&dummy), &undo),
        Err(WorkerError::InvalidInput(_))
    ));
    assert!(matches!(
        runner.crop_video(&dummy, 0, 60, 0, 0, &undo),
        Err(WorkerError::InvalidInput(_))
    ));
    assert!(matches!(
        runner.crop_video(&dummy, 80, 0, 0, 0, &undo),
        Err(WorkerError::InvalidInput(_))
    ));
}

#[test]
fn end_to_end_video_tools_and_undo() {
    let runner = FfmpegRunner::new();
    assert!(runner.is_available(), "host ffmpeg must be installed");

    let dir = tempdir().unwrap();
    let undo = UndoStore::open_in_memory().unwrap();
    let input = dir.path().join("sample.mp4");
    generate_test_video(&input);

    // 1. compress_video
    let compressed = compress_video(&input, 30, &undo).unwrap();
    let compressed_path = compressed.primary_output.expect("compressed output");
    assert!(compressed_path.exists());
    assert!(fs::metadata(&compressed_path).unwrap().len() > 0);
    assert!(compressed_path
        .file_name()
        .unwrap()
        .to_string_lossy()
        .ends_with("_compressed.mp4"));
    undo.revert(compressed.undo_id.unwrap()).unwrap();
    assert!(!compressed_path.exists());

    // 2. trim_media
    let trimmed = trim_media(&input, 0.0, 0.5, &undo).unwrap();
    let trimmed_path = trimmed.primary_output.expect("trimmed output");
    assert!(trimmed_path.exists());
    assert!(fs::metadata(&trimmed_path).unwrap().len() > 0);
    assert!(trimmed_path
        .file_name()
        .unwrap()
        .to_string_lossy()
        .ends_with("_trimmed.mp4"));
    undo.revert(trimmed.undo_id.unwrap()).unwrap();
    assert!(!trimmed_path.exists());

    // 3. video_to_gif
    let gif = video_to_gif(&input, 10, 80, &undo).unwrap();
    let gif_path = gif.primary_output.expect("gif output");
    assert!(gif_path.exists());
    let gif_bytes = fs::read(&gif_path).unwrap();
    assert!(gif_bytes.starts_with(b"GIF89a") || gif_bytes.starts_with(b"GIF87a"));
    undo.revert(gif.undo_id.unwrap()).unwrap();
    assert!(!gif_path.exists());

    // 4. extract_audio (WAV and M4A)
    for fmt in [AudioFormat::Wav, AudioFormat::M4a] {
        let extracted = extract_audio(&input, fmt, &undo).unwrap();
        let audio_path = extracted.primary_output.expect("audio output");
        assert!(audio_path.exists());
        assert!(fs::metadata(&audio_path).unwrap().len() > 0);
        assert_eq!(
            audio_path.extension().and_then(|e| e.to_str()),
            Some(fmt.extension())
        );
        undo.revert(extracted.undo_id.unwrap()).unwrap();
        assert!(!audio_path.exists());
    }

    // 5. change_media_speed on video+audio (2.0x)
    let sped = change_media_speed(&input, 2.0, &undo).unwrap();
    let sped_path = sped.primary_output.expect("speed output");
    assert!(sped_path.exists());
    assert!(fs::metadata(&sped_path).unwrap().len() > 0);
    assert!(sped_path
        .file_name()
        .unwrap()
        .to_string_lossy()
        .ends_with("_speed.mp4"));
    undo.revert(sped.undo_id.unwrap()).unwrap();
    assert!(!sped_path.exists());

    // Original input must remain completely untouched.
    assert!(input.exists());
}

#[test]
fn end_to_end_audio_tools_and_undo() {
    let dir = tempdir().unwrap();
    let undo = UndoStore::open_in_memory().unwrap();
    let wav = dir.path().join("tone.wav");
    generate_test_wav(&wav);

    // 1. convert_audio (WAV -> FLAC & MP3)
    for fmt in [AudioFormat::Flac, AudioFormat::Mp3] {
        let converted = convert_audio(&wav, fmt, &undo).unwrap();
        let out_path = converted.primary_output.expect("converted output");
        assert!(out_path.exists());
        assert!(fs::metadata(&out_path).unwrap().len() > 0);
        assert_eq!(
            out_path.extension().and_then(|e| e.to_str()),
            Some(fmt.extension())
        );
        undo.revert(converted.undo_id.unwrap()).unwrap();
        assert!(!out_path.exists());
    }

    // 2. change_media_speed on audio-only at extremes (0.25x and 4.0x chained atempo)
    for factor in [0.25_f32, 4.0_f32] {
        let sped = change_media_speed(&wav, factor, &undo).unwrap();
        let out_path = sped.primary_output.expect("speed audio output");
        assert!(out_path.exists());
        assert!(fs::metadata(&out_path).unwrap().len() > 0);
        assert!(out_path
            .file_name()
            .unwrap()
            .to_string_lossy()
            .ends_with("_speed.wav"));
        undo.revert(sped.undo_id.unwrap()).unwrap();
        assert!(!out_path.exists());
    }

    assert!(wav.exists());
}

#[test]
fn end_to_end_extra_video_tools_and_undo() {
    let runner = FfmpegRunner::new();
    assert!(runner.is_available(), "host ffmpeg must be installed");

    let dir = tempdir().unwrap();
    let undo = UndoStore::open_in_memory().unwrap();
    let clip1 = dir.path().join("clip1.mp4");
    let clip2 = dir.path().join("clip2.mp4");
    generate_test_video(&clip1);
    generate_test_video(&clip2);

    // 1. remove_audio
    let muted = remove_audio(&clip1, &undo).unwrap();
    let muted_path = muted.primary_output.expect("muted output");
    assert!(muted_path.exists());
    assert!(fs::metadata(&muted_path).unwrap().len() > 0);
    assert!(muted_path
        .file_name()
        .unwrap()
        .to_string_lossy()
        .ends_with("_muted.mp4"));
    undo.revert(muted.undo_id.unwrap()).unwrap();
    assert!(!muted_path.exists());

    // 2. save_video_frames
    let frames = save_video_frames(&clip1, 2.0, &undo).unwrap();
    let frames_dir = frames.primary_output.expect("frames dir");
    assert!(frames_dir.is_dir());
    let pngs: Vec<_> = fs::read_dir(&frames_dir)
        .unwrap()
        .filter_map(|e| e.ok().map(|entry| entry.path()))
        .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("png"))
        .collect();
    assert!(
        pngs.len() >= 2,
        "expected at least 2 extracted PNG frames, got {}",
        pngs.len()
    );
    let first_frame = pngs[0].clone();
    undo.revert(frames.undo_id.unwrap()).unwrap();
    assert!(!first_frame.exists());
    assert!(!frames_dir.exists());

    // 3. join_media_clips
    let joined = join_media_clips(&[clip1.clone(), clip2.clone()], &undo).unwrap();
    let joined_path = joined.primary_output.expect("joined output");
    assert!(joined_path.exists());
    assert!(fs::metadata(&joined_path).unwrap().len() > 0);
    assert!(joined_path
        .file_name()
        .unwrap()
        .to_string_lossy()
        .ends_with("_joined.mp4"));
    undo.revert(joined.undo_id.unwrap()).unwrap();
    assert!(!joined_path.exists());

    // 4. crop_video
    let cropped = crop_video(&clip1, 80, 60, 10, 10, &undo).unwrap();
    let cropped_path = cropped.primary_output.expect("cropped output");
    assert!(cropped_path.exists());
    assert!(fs::metadata(&cropped_path).unwrap().len() > 0);
    assert!(cropped_path
        .file_name()
        .unwrap()
        .to_string_lossy()
        .ends_with("_cropped.mp4"));
    undo.revert(cropped.undo_id.unwrap()).unwrap();
    assert!(!cropped_path.exists());

    assert!(clip1.exists());
    assert!(clip2.exists());
}

#[test]
fn probe_duration_video_frame_filmstrip_and_audio_waveform_work_end_to_end() {
    if !FfmpegRunner::new().is_available() {
        eprintln!("skipping studio media worker test: ffmpeg not found on PATH");
        return;
    }

    let dir = tempdir().unwrap();
    let clip = dir.path().join("studio_clip.mp4");
    let tone = dir.path().join("studio_tone.wav");
    generate_test_video(&clip);
    generate_test_wav(&tone);

    // 1. probe_media_duration on both video & audio
    let video_dur = probe_media_duration(&clip).unwrap();
    assert!(
        (0.7..=1.5).contains(&video_dur),
        "expected ~1.0s video duration, got {video_dur}"
    );
    let audio_dur = probe_media_duration(&tone).unwrap();
    assert!(
        (0.7..=1.5).contains(&audio_dur),
        "expected ~1.0s audio duration, got {audio_dur}"
    );

    // 2. extract_video_frame_rgba respects bounds and returns valid RGBA8 bytes
    let (fw, fh, rgba) = extract_video_frame_rgba(&clip, 0.35, 120, 90).unwrap();
    assert!(fw > 0 && fw <= 120, "frame width {fw} out of bounds");
    assert!(fh > 0 && fh <= 90, "frame height {fh} out of bounds");
    assert_eq!(rgba.len(), (fw as usize) * (fh as usize) * 4);

    // Seeking right at the very end should gracefully fall back to the final frame.
    let (ew, eh, end_rgba) = extract_video_frame_rgba(&clip, video_dur, 120, 90).unwrap();
    assert!(ew > 0 && eh > 0);
    assert_eq!(end_rgba.len(), (ew as usize) * (eh as usize) * 4);

    // 3. extract_video_filmstrip returns requested thumbnail count
    let strip = extract_video_filmstrip(&clip, video_dur, 4).unwrap();
    assert_eq!(strip.len(), 4);
    for (tw, th, bytes) in strip {
        assert!(tw > 0 && th > 0);
        assert_eq!(bytes.len(), (tw as usize) * (th as usize) * 4);
    }

    // 4. extract_audio_waveform returns duration and normalized RMS peaks in [0.0, 1.0]
    let (wf_dur, peaks) = extract_audio_waveform(&tone, 48).unwrap();
    assert!(
        (0.7..=1.5).contains(&wf_dur),
        "unexpected waveform dur {wf_dur}"
    );
    assert_eq!(peaks.len(), 48);
    assert!(
        peaks
            .iter()
            .all(|p| p.is_finite() && *p >= 0.0 && *p <= 1.0),
        "peaks must be normalized in [0, 1]"
    );
    assert!(
        peaks.iter().any(|p| *p > 0.5),
        "sine wave should produce strong normalized peaks"
    );
}
