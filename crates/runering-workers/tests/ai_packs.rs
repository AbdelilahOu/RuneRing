use std::fs;

use runering_workers::{AiPackId, AiPackRegistry, AiPackStatus, WorkerError};
use tempfile::tempdir;

#[test]
fn catalog_lists_all_four_modular_ai_packs() {
    let catalog = AiPackRegistry::catalog();
    assert_eq!(catalog.len(), 4);
    assert!(catalog.iter().any(|s| s.id == AiPackId::BackgroundRemoval));
    assert!(catalog.iter().any(|s| s.id == AiPackId::PdfOcr));
    assert!(catalog.iter().any(|s| s.id == AiPackId::ShareSafelyPii));
    assert!(catalog.iter().any(|s| s.id == AiPackId::TinyAsrSpeech));

    for spec in catalog {
        assert!(!spec.name.is_empty());
        assert!(!spec.model_filename.is_empty());
        assert!(spec.approx_mb > 0);
        assert!(spec.download_url.starts_with("https://"));
    }
}

#[test]
fn missing_pack_returns_clear_error_with_name_and_url() {
    let dir = tempdir().unwrap();
    let registry = AiPackRegistry::new(dir.path());

    assert!(!registry.is_installed(AiPackId::BackgroundRemoval));
    let err = registry
        .require_installed(AiPackId::BackgroundRemoval)
        .unwrap_err();
    match err {
        WorkerError::InvalidInput(msg) => {
            let spec = AiPackRegistry::spec(AiPackId::BackgroundRemoval);
            assert!(msg.contains(spec.name), "expected pack name in: {msg}");
            assert!(
                msg.contains(spec.download_url),
                "expected download URL in: {msg}"
            );
        }
        other => panic!("expected InvalidInput, got {other:?}"),
    }
}

#[test]
fn installed_pack_is_detected_and_returns_model_path() {
    let dir = tempdir().unwrap();
    let registry = AiPackRegistry::new(dir.path());

    let expected_path = registry.model_path(AiPackId::PdfOcr);
    assert!(!registry.is_installed(AiPackId::PdfOcr));

    fs::write(&expected_path, b"onnx-model-placeholder").unwrap();
    assert!(registry.is_installed(AiPackId::PdfOcr));

    let resolved = registry.require_installed(AiPackId::PdfOcr).unwrap();
    assert_eq!(resolved, expected_path);
}

#[test]
fn status_and_remove_pack_report_installed_bytes_and_delete_cleanly() {
    let dir = tempdir().unwrap();
    let registry = AiPackRegistry::new(dir.path());

    assert_eq!(
        registry.status(AiPackId::ShareSafelyPii),
        AiPackStatus::NotInstalled
    );
    assert!(!registry.remove_pack(AiPackId::ShareSafelyPii).unwrap());

    let path = registry.model_path(AiPackId::ShareSafelyPii);
    let payload = b"quantized-pii-weights-v1";
    fs::write(&path, payload).unwrap();

    assert_eq!(
        registry.status(AiPackId::ShareSafelyPii),
        AiPackStatus::Installed {
            bytes: payload.len() as u64,
        }
    );

    assert!(registry.remove_pack(AiPackId::ShareSafelyPii).unwrap());
    assert_eq!(
        registry.status(AiPackId::ShareSafelyPii),
        AiPackStatus::NotInstalled
    );
    assert!(!path.exists());
}

#[test]
fn tinyasr_pack_requires_both_model_and_vad_companion_and_removes_both() {
    let dir = tempdir().unwrap();
    let registry = AiPackRegistry::new(dir.path());

    let asr_path = registry.model_path(AiPackId::TinyAsrSpeech);
    let vad_path = registry.tinyasr_vad_path();

    assert!(!registry.is_installed(AiPackId::TinyAsrSpeech));
    let err = registry
        .require_installed(AiPackId::TinyAsrSpeech)
        .unwrap_err();
    match err {
        WorkerError::InvalidInput(msg) => {
            assert!(
                msg.contains("TinyASR Speech"),
                "expected pack name in: {msg}"
            );
            assert!(
                msg.contains("Settings -> Local AI"),
                "expected actionable hint in: {msg}"
            );
        }
        other => panic!("expected InvalidInput, got {other:?}"),
    }

    // Primary file alone is not complete without silero_vad.onnx.
    fs::write(&asr_path, b"tzf-weights").unwrap();
    assert!(!registry.is_installed(AiPackId::TinyAsrSpeech));
    assert_eq!(
        registry.status(AiPackId::TinyAsrSpeech),
        AiPackStatus::NotInstalled
    );

    // Once both files exist, status reports combined bytes.
    fs::write(&vad_path, b"vad-onnx").unwrap();
    assert!(registry.is_installed(AiPackId::TinyAsrSpeech));
    assert_eq!(
        registry.status(AiPackId::TinyAsrSpeech),
        AiPackStatus::Installed {
            bytes: (b"tzf-weights".len() + b"vad-onnx".len()) as u64
        }
    );

    // Removing deletes both files cleanly.
    assert!(registry.remove_pack(AiPackId::TinyAsrSpeech).unwrap());
    assert!(!asr_path.exists());
    assert!(!vad_path.exists());
    assert_eq!(
        registry.status(AiPackId::TinyAsrSpeech),
        AiPackStatus::NotInstalled
    );
}
