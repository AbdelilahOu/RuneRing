use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use runering_bridge::{
    parse_hyprctl_cursorpos, BridgeError, CursorPos, HyprlandCursorProvider, SummonIpc,
    SummonRequest,
};

fn unique_socket_path(label: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    std::env::temp_dir().join(format!(
        "runering-test-{label}-{}-{nanos}.sock",
        std::process::id()
    ))
}

#[test]
fn parses_valid_hyprctl_cursorpos_json() {
    let pos = parse_hyprctl_cursorpos(r#"{"x": 1280, "y": 720}"#).expect("valid integer JSON");
    assert_eq!(
        pos,
        CursorPos {
            x: 1280.0,
            y: 720.0
        }
    );

    let pos_float =
        parse_hyprctl_cursorpos(r#"{"x": -42.5, "y": 1080.25}"#).expect("valid float JSON");
    assert_eq!(
        pos_float,
        CursorPos {
            x: -42.5,
            y: 1080.25
        }
    );
}

#[test]
fn rejects_malformed_hyprctl_cursorpos_json() {
    assert!(parse_hyprctl_cursorpos("").is_err());
    assert!(parse_hyprctl_cursorpos("not json").is_err());
    assert!(parse_hyprctl_cursorpos(r#"{"x": 100}"#).is_err());
    assert!(parse_hyprctl_cursorpos(r#"{"x": "bad", "y": 200}"#).is_err());
}

#[test]
fn missing_or_failing_hyprctl_falls_back_to_none() {
    let missing = HyprlandCursorProvider::with_binary("/nonexistent/hyprctl-missing-binary");
    assert_eq!(missing.query_cursor().expect("graceful fallback"), None);

    let failing = HyprlandCursorProvider::with_binary("false");
    assert_eq!(failing.query_cursor().expect("graceful fallback"), None);
}

#[test]
fn unix_socket_ipc_round_trip() {
    let sock = unique_socket_path("roundtrip");
    let server = SummonIpc::bind(&sock).expect("bind fresh socket");

    let req = SummonRequest {
        paths: vec![
            PathBuf::from("/tmp/photo.png"),
            PathBuf::from("/tmp/clip.mp4"),
        ],
        cursor: Some(CursorPos { x: 640.0, y: 360.0 }),
    };

    SummonIpc::send(&sock, &req).expect("send summon request");

    let mut received = None;
    for _ in 0..50 {
        if let Some(msg) = server.try_recv().expect("try_recv") {
            received = Some(msg);
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }

    assert_eq!(received, Some(req));
    drop(server);
    assert!(!sock.exists(), "socket file should be cleaned up on drop");
}

#[cfg(unix)]
#[test]
fn stale_unix_socket_is_detected_and_recovered() {
    use std::os::unix::net::{UnixListener, UnixStream};

    let sock = unique_socket_path("stale");
    // Simulate a previous process that bound the socket and crashed without unlinking it.
    {
        let _dead_listener = UnixListener::bind(&sock).expect("create stale socket");
    }
    assert!(sock.exists(), "stale socket file should remain after drop");
    // Guard against parallel test threads calling fork()+exec() while `_dead_listener` was open,
    // which can briefly keep the listening fd alive until the sibling child finishes exec().
    for _ in 0..20 {
        if UnixStream::connect(&sock).is_err() {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }

    // SummonIpc::bind must detect ConnectionRefused, unlink the stale socket, and bind cleanly.
    let server = SummonIpc::bind(&sock).expect("recover stale socket");
    let req = SummonRequest {
        paths: vec![PathBuf::from("/tmp/recovered.pdf")],
        cursor: None,
    };
    SummonIpc::send(&sock, &req).expect("send after stale recovery");

    let mut received = None;
    for _ in 0..50 {
        if let Some(msg) = server.try_recv().expect("try_recv") {
            received = Some(msg);
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(received, Some(req));
}

#[cfg(windows)]
#[test]
fn stale_port_file_is_detected_and_recovered() {
    let sock = unique_socket_path("stale");
    // Simulate a crashed process that left behind a port file pointing to an unused port.
    std::fs::write(&sock, "1").expect("write stale port file");
    assert!(sock.exists(), "stale port file should exist");

    let server = SummonIpc::bind(&sock).expect("recover stale port file");
    let req = SummonRequest {
        paths: vec![PathBuf::from("/tmp/recovered.pdf")],
        cursor: None,
    };
    SummonIpc::send(&sock, &req).expect("send after stale recovery");

    let mut received = None;
    for _ in 0..50 {
        if let Some(msg) = server.try_recv().expect("try_recv") {
            received = Some(msg);
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(received, Some(req));
}

#[test]
fn active_socket_reports_in_use() {
    let sock = unique_socket_path("inuse");
    let _live_server = SummonIpc::bind(&sock).expect("bind live server");
    let err = SummonIpc::bind(&sock).expect_err("second bind must fail");
    assert!(
        matches!(err, BridgeError::SocketInUse(_)),
        "expected SocketInUse, got {err:?}"
    );
}
