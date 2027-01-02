//! End-to-end Linux XDG Desktop Portal (`org.freedesktop.portal.Screenshot`) integration tests.
//!
//! Spawns a real isolated `dbus-daemon --session` and serves a mock
//! `org.freedesktop.portal.Desktop` / `org.freedesktop.portal.Screenshot` service over `rune-dbus`
//! to verify the exact wire protocol used on Ubuntu GNOME, KDE Plasma, Fedora, and Wayland:
//! - `PickColor` happy path (`(ddd)` -> `#RRGGBB`)
//! - `PickColor` user cancellation (`response = 1`)
//! - `PickColor` in-flight cancellation (`org.freedesktop.portal.Request.Close`)
//! - `Screenshot` happy path (`file://` percent-encoded URI -> local PNG path)
//! - Graceful `PortalOutcome::Unavailable` when no portal daemon is registered on the bus

#![cfg(all(unix, not(target_os = "macos")))]

use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use rune_dbus::{
    fdo, poll_until, CallContext, Connection, DbusDecode, Decoder, EncodedBody, Interface,
    MethodError, ObjectPath, PollSource, Value, VarDict,
};
use runering_bridge::{pick_color_portal_on_address, screenshot_portal_on_address, PortalOutcome};

struct PrivateBus {
    child: Child,
    address: String,
}

impl PrivateBus {
    fn spawn() -> Self {
        let mut child = Command::new("dbus-daemon")
            .args(["--session", "--nofork", "--nopidfile", "--print-address=1"])
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("dbus-daemon must be installed on Linux test host");

        let stdout = child.stdout.take().expect("dbus-daemon stdout");
        let mut reader = BufReader::new(stdout);
        let mut address = String::new();
        reader
            .read_line(&mut address)
            .expect("read dbus-daemon address");
        let address = address.trim().to_owned();
        assert!(
            !address.is_empty(),
            "dbus-daemon should print a valid session address"
        );
        Self { child, address }
    }
}

impl Drop for PrivateBus {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[derive(Clone)]
enum MockBehavior {
    PickColor { r: f64, g: f64, b: f64 },
    Screenshot { uri: String },
    UserCancelled,
    HangUntilClosed { closed_flag: Arc<AtomicBool> },
}

struct MockRequestIface {
    closed_flag: Arc<AtomicBool>,
}

impl Interface for MockRequestIface {
    fn name(&self) -> &'static str {
        "org.freedesktop.portal.Request"
    }

    fn call(
        &self,
        _ctx: &CallContext<'_>,
        member: &str,
        _args: &mut Decoder<'_>,
    ) -> Result<EncodedBody, MethodError> {
        if member == "Close" {
            self.closed_flag.store(true, Ordering::Release);
            Ok(EncodedBody::encode(&()).expect("encode empty"))
        } else {
            Err(MethodError::unknown_method(member))
        }
    }
}

struct MockScreenshotPortal {
    behavior: MockBehavior,
}

impl Interface for MockScreenshotPortal {
    fn name(&self) -> &'static str {
        "org.freedesktop.portal.Screenshot"
    }

    fn call(
        &self,
        ctx: &CallContext<'_>,
        member: &str,
        args: &mut Decoder<'_>,
    ) -> Result<EncodedBody, MethodError> {
        let (_parent_window, options): (String, VarDict) =
            <(String, VarDict) as DbusDecode>::decode(args)
                .map_err(|e| MethodError::invalid_args(e.to_string()))?;

        let token = options
            .get("handle_token")
            .and_then(|v| match v.unwrap_variants() {
                Value::Str(s) => Some(s.clone()),
                _ => None,
            })
            .unwrap_or_else(|| "default_token".to_owned());
        let sender = ctx
            .sender()
            .unwrap_or(":1.0")
            .trim_start_matches(':')
            .replace('.', "_");
        let req_path = format!("/org/freedesktop/portal/desktop/request/{sender}/{token}");

        if let MockBehavior::HangUntilClosed { closed_flag } = &self.behavior {
            ctx.conn.serve_at(
                &req_path,
                MockRequestIface {
                    closed_flag: Arc::clone(closed_flag),
                },
            );
        }

        let conn_clone = ctx.conn.clone();
        let path_clone = req_path.clone();
        let behavior = self.behavior.clone();
        let member_owned = member.to_owned();
        thread::spawn(move || {
            thread::sleep(Duration::from_millis(25));
            match (member_owned.as_str(), behavior) {
                ("PickColor", MockBehavior::PickColor { r, g, b }) => {
                    let mut results = VarDict::new();
                    results.insert(
                        "color".to_owned(),
                        Value::Struct(vec![Value::F64(r), Value::F64(g), Value::F64(b)]),
                    );
                    let _ = conn_clone.emit_signal(
                        None,
                        &path_clone,
                        "org.freedesktop.portal.Request",
                        "Response",
                        &(0u32, results),
                    );
                }
                ("Screenshot", MockBehavior::Screenshot { uri }) => {
                    let mut results = VarDict::new();
                    results.insert("uri".to_owned(), Value::Str(uri));
                    let _ = conn_clone.emit_signal(
                        None,
                        &path_clone,
                        "org.freedesktop.portal.Request",
                        "Response",
                        &(0u32, results),
                    );
                }
                (_, MockBehavior::UserCancelled) => {
                    let _ = conn_clone.emit_signal(
                        None,
                        &path_clone,
                        "org.freedesktop.portal.Request",
                        "Response",
                        &(1u32, VarDict::new()),
                    );
                }
                (_, MockBehavior::HangUntilClosed { .. }) => {}
                _ => {}
            }
        });

        let obj_path = ObjectPath::new(req_path).map_err(|e| MethodError::failed(e.to_string()))?;
        Ok(EncodedBody::encode(&(obj_path,)).expect("encode ObjectPath"))
    }
}

fn spawn_mock_portal(
    address: &str,
    behavior: MockBehavior,
) -> (Arc<AtomicBool>, thread::JoinHandle<()>) {
    let stop = Arc::new(AtomicBool::new(false));
    let stop_bg = Arc::clone(&stop);
    let ready = Arc::new(AtomicBool::new(false));
    let ready_bg = Arc::clone(&ready);
    let addr = address.to_owned();

    let handle = thread::spawn(move || {
        let conn = Connection::connect_address(&addr, Duration::from_secs(3))
            .expect("mock portal connect");
        conn.serve_at(
            "/org/freedesktop/portal/desktop",
            MockScreenshotPortal { behavior },
        );
        let reply = conn
            .request_name(
                "org.freedesktop.portal.Desktop",
                fdo::REQUEST_NAME_DO_NOT_QUEUE,
                Duration::from_secs(3),
            )
            .expect("request portal bus name");
        assert_eq!(reply, fdo::REQUEST_NAME_REPLY_PRIMARY_OWNER);
        ready_bg.store(true, Ordering::Release);

        while !stop_bg.load(Ordering::Acquire) {
            let _ = conn.pump_incoming();
            let mut sources = [PollSource::read(conn.as_fd())];
            let _ = poll_until(
                &mut sources,
                Some(std::time::Instant::now() + Duration::from_millis(20)),
            );
        }
    });

    for _ in 0..200 {
        if ready.load(Ordering::Acquire) {
            break;
        }
        thread::sleep(Duration::from_millis(10));
    }
    assert!(ready.load(Ordering::Acquire), "mock portal failed to start");
    (stop, handle)
}

#[test]
fn linux_xdg_portal_pick_color_roundtrip_and_cancel() {
    let bus = PrivateBus::spawn();

    // 1. Happy path: Ubuntu GNOME / KDE portal returns normalized (r, g, b) -> #38BDF8.
    let (stop, server) = spawn_mock_portal(
        &bus.address,
        MockBehavior::PickColor {
            r: 56.0 / 255.0,
            g: 189.0 / 255.0,
            b: 248.0 / 255.0,
        },
    );
    let cancel = AtomicBool::new(false);
    let res = pick_color_portal_on_address(&bus.address, &cancel);
    assert_eq!(res, PortalOutcome::Success("#38BDF8".to_owned()));
    stop.store(true, Ordering::Release);
    server.join().unwrap();

    // 2. User pressed Escape in portal -> PortalOutcome::Cancelled.
    let (stop, server) = spawn_mock_portal(&bus.address, MockBehavior::UserCancelled);
    let res = pick_color_portal_on_address(&bus.address, &AtomicBool::new(false));
    assert_eq!(res, PortalOutcome::Cancelled);
    stop.store(true, Ordering::Release);
    server.join().unwrap();

    // 3. RuneRing cancels in-flight portal request -> sends Request.Close & returns Cancelled.
    let closed_flag = Arc::new(AtomicBool::new(false));
    let (stop, server) = spawn_mock_portal(
        &bus.address,
        MockBehavior::HangUntilClosed {
            closed_flag: Arc::clone(&closed_flag),
        },
    );
    let cancel_arc = Arc::new(AtomicBool::new(false));
    let cancel_trigger = Arc::clone(&cancel_arc);
    let addr = bus.address.clone();
    let client = thread::spawn(move || pick_color_portal_on_address(&addr, &cancel_arc));
    thread::sleep(Duration::from_millis(80));
    cancel_trigger.store(true, Ordering::Release);
    let res = client.join().unwrap();
    assert_eq!(res, PortalOutcome::Cancelled);
    // Give server a brief moment to process Request.Close.
    for _ in 0..50 {
        if closed_flag.load(Ordering::Acquire) {
            break;
        }
        thread::sleep(Duration::from_millis(10));
    }
    assert!(
        closed_flag.load(Ordering::Acquire),
        "cancelling an in-flight portal call must invoke org.freedesktop.portal.Request.Close"
    );
    stop.store(true, Ordering::Release);
    server.join().unwrap();
}

#[test]
fn linux_xdg_portal_screenshot_decodes_uri_and_falls_back_when_absent() {
    let bus = PrivateBus::spawn();
    let tmp = tempfile::tempdir().expect("tempdir");
    let shot_path = tmp.path().join("Screenshot from Ubuntu 24.04.png");
    std::fs::write(&shot_path, b"\x89PNG\r\n\x1a\nstub").expect("write stub png");
    let encoded_uri = format!("file://{}", shot_path.to_string_lossy().replace(' ', "%20"));

    let (stop, server) =
        spawn_mock_portal(&bus.address, MockBehavior::Screenshot { uri: encoded_uri });
    let res = screenshot_portal_on_address(&bus.address, &AtomicBool::new(false));
    assert_eq!(res, PortalOutcome::Success(PathBuf::from(&shot_path)));
    stop.store(true, Ordering::Release);
    server.join().unwrap();

    // When no portal service owns org.freedesktop.portal.Desktop on the bus, must report Unavailable.
    let res = screenshot_portal_on_address(&bus.address, &AtomicBool::new(false));
    assert!(
        matches!(res, PortalOutcome::Unavailable(_)),
        "expected PortalOutcome::Unavailable when portal service absent, got {res:?}"
    );
}
