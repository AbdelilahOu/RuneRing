use std::path::PathBuf;

use runering_core::{
    route_files, step_overlay_phase, HitResult, OverlayEvent, OverlayPhase, RingCategory,
};

#[test]
fn route_empty_paths_to_starter() {
    assert_eq!(route_files(&[]), RingCategory::Starter);
}

#[test]
fn route_homogeneous_images_case_insensitive() {
    let paths = vec![
        PathBuf::from("/tmp/photo.png"),
        PathBuf::from("/tmp/WALLPAPER.JPG"),
        PathBuf::from("/tmp/shot.jpeg"),
        PathBuf::from("/tmp/hero.webp"),
        PathBuf::from("/tmp/modern.avif"),
        PathBuf::from("/tmp/anim.GIF"),
        PathBuf::from("/tmp/old.bmp"),
        PathBuf::from("/tmp/scan.tiff"),
        PathBuf::from("/tmp/iphone.HEIC"),
    ];
    assert_eq!(route_files(&paths), RingCategory::Images);
}

#[test]
fn route_homogeneous_video_audio_pdf() {
    let video = vec![
        PathBuf::from("a.mp4"),
        PathBuf::from("b.MKV"),
        PathBuf::from("c.mov"),
        PathBuf::from("d.webm"),
        PathBuf::from("e.avi"),
    ];
    assert_eq!(route_files(&video), RingCategory::Video);

    let audio = vec![
        PathBuf::from("a.mp3"),
        PathBuf::from("b.WAV"),
        PathBuf::from("c.m4a"),
        PathBuf::from("d.flac"),
        PathBuf::from("e.ogg"),
        PathBuf::from("f.aac"),
        PathBuf::from("g.aiff"),
    ];
    assert_eq!(route_files(&audio), RingCategory::Audio);

    let pdfs = vec![PathBuf::from("doc.pdf"), PathBuf::from("REPORT.PDF")];
    assert_eq!(route_files(&pdfs), RingCategory::Pdf);
}

#[test]
fn route_mixed_or_unknown_extensions_to_files() {
    let mixed = vec![PathBuf::from("photo.png"), PathBuf::from("doc.pdf")];
    assert_eq!(route_files(&mixed), RingCategory::Files);

    let no_ext = vec![PathBuf::from("/tmp/README")];
    assert_eq!(route_files(&no_ext), RingCategory::Files);

    let unknown = vec![PathBuf::from("archive.tar.gz"), PathBuf::from("notes.md")];
    assert_eq!(route_files(&unknown), RingCategory::Files);

    let broken_path = vec![PathBuf::from("/nonexistent/symlink/without_ext")];
    assert_eq!(route_files(&broken_path), RingCategory::Files);
}

#[test]
fn overlay_phase_full_lifecycle_and_escape_dismiss() {
    let mut phase = OverlayPhase::Hidden;

    step_overlay_phase(&mut phase, OverlayEvent::Summon);
    assert_eq!(phase, OverlayPhase::Summoned);

    step_overlay_phase(&mut phase, OverlayEvent::PointerHit(HitResult::Slice(2)));
    assert_eq!(phase, OverlayPhase::HoveringSlice(2));

    step_overlay_phase(&mut phase, OverlayEvent::PointerHit(HitResult::CenterHub));
    assert_eq!(phase, OverlayPhase::Summoned);

    step_overlay_phase(&mut phase, OverlayEvent::DropHover(true));
    assert_eq!(phase, OverlayPhase::DropTargetActive);

    step_overlay_phase(&mut phase, OverlayEvent::DropCommitted);
    assert_eq!(phase, OverlayPhase::Summoned);

    step_overlay_phase(&mut phase, OverlayEvent::PointerHit(HitResult::Slice(1)));
    assert_eq!(phase, OverlayPhase::HoveringSlice(1));

    step_overlay_phase(&mut phase, OverlayEvent::StartExecution(42));
    assert_eq!(phase, OverlayPhase::Executing(42));

    step_overlay_phase(&mut phase, OverlayEvent::FinishExecution { undo_id: 99 });
    assert_eq!(phase, OverlayPhase::ToastFeedback(99));

    step_overlay_phase(&mut phase, OverlayEvent::Dismiss);
    assert_eq!(phase, OverlayPhase::Hidden);

    // Dismiss from every active phase transitions cleanly to Hidden.
    for start in [
        OverlayPhase::Summoned,
        OverlayPhase::HoveringSlice(0),
        OverlayPhase::DropTargetActive,
        OverlayPhase::Executing(1),
        OverlayPhase::ToastFeedback(1),
    ] {
        let mut p = start;
        step_overlay_phase(&mut p, OverlayEvent::Dismiss);
        assert_eq!(p, OverlayPhase::Hidden);
    }
}

#[test]
fn pointer_hover_and_retrigger_never_lock_during_execution_or_toast() {
    let mut phase = OverlayPhase::Executing(7);

    // Moving across slices while a job is executing immediately updates hover.
    step_overlay_phase(&mut phase, OverlayEvent::PointerHit(HitResult::Slice(3)));
    assert_eq!(phase, OverlayPhase::HoveringSlice(3));

    // Moving to center hub or outside clears hover back to Summoned.
    step_overlay_phase(&mut phase, OverlayEvent::PointerHit(HitResult::CenterHub));
    assert_eq!(phase, OverlayPhase::Summoned);

    // Finishing execution from Summoned/HoveringSlice still transitions cleanly to ToastFeedback.
    step_overlay_phase(&mut phase, OverlayEvent::FinishExecution { undo_id: 5 });
    assert_eq!(phase, OverlayPhase::ToastFeedback(5));

    // Moving across slices during ToastFeedback immediately updates hover instead of locking.
    step_overlay_phase(&mut phase, OverlayEvent::PointerHit(HitResult::Slice(0)));
    assert_eq!(phase, OverlayPhase::HoveringSlice(0));

    // Moving off slices from ToastFeedback clears hover back to Summoned.
    phase = OverlayPhase::ToastFeedback(5);
    step_overlay_phase(&mut phase, OverlayEvent::PointerHit(HitResult::Outside));
    assert_eq!(phase, OverlayPhase::Summoned);

    // Starting a new execution directly from Executing or ToastFeedback is allowed.
    phase = OverlayPhase::Executing(1);
    step_overlay_phase(&mut phase, OverlayEvent::StartExecution(2));
    assert_eq!(phase, OverlayPhase::Executing(2));

    phase = OverlayPhase::ToastFeedback(5);
    step_overlay_phase(&mut phase, OverlayEvent::StartExecution(3));
    assert_eq!(phase, OverlayPhase::Executing(3));
}
