#![forbid(unsafe_code)]

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use rune::{
    App, AppSpec, Color, Cx, DisplayTarget, DoublePress, El, Key, KeyEvent, KeyPolicy,
    OverlayHandle, OverlayInput, OverlayLevel, OverlayOptions, OverlaySpec, ShortcutModifier, Tx,
    col, el, row, text,
};
use runering_bridge::{
    CursorPos, HyprlandCursorProvider, ShellBridge, SummonIpc, SummonRequest, WaylandBridge,
};
use runering_core::{
    AccentColor, OverlayEvent, OverlayPhase, RadialGeometry, RingCategory, RingMaterial, RingStyle,
    step_overlay_phase,
};

const CANVAS_SIZE: f32 = 360.0;
const SLICES: [&str; 6] = ["Compress", "Convert", "Resize", "Zip", "Move", "Copy"];

#[derive(Default)]
struct OverlayHandles {
    ring: Option<OverlayHandle<AppState>>,
}

struct AppState {
    phase: OverlayPhase,
    category: RingCategory,
    style: RingStyle,
    material: RingMaterial,
    accent: AccentColor,
    geometry: RadialGeometry,
    files: Vec<PathBuf>,
    last_cursor: Option<CursorPos>,
    next_job_id: u64,
    status_note: String,
    handles: Arc<Mutex<OverlayHandles>>,
}

impl Default for AppState {
    fn default() -> Self {
        Self {
            phase: OverlayPhase::Summoned,
            category: RingCategory::Starter,
            style: RingStyle::Ring,
            material: RingMaterial::Frosted,
            accent: AccentColor::Ice,
            geometry: RadialGeometry::default(),
            files: Vec::new(),
            last_cursor: None,
            next_job_id: 1,
            status_note: "Drop files or hover a wedge · Esc to dismiss".to_owned(),
            handles: Arc::default(),
        }
    }
}

impl AppState {
    fn summon_with(&mut self, req: SummonRequest) {
        self.files = req.paths;
        self.last_cursor = req.cursor;
        step_overlay_phase(&mut self.phase, OverlayEvent::Summon);
        self.status_note = if self.files.is_empty() {
            "Summoned (Starter Ring)".to_owned()
        } else {
            format!("Summoned with {} file(s)", self.files.len())
        };
        if let Ok(guard) = self.handles.lock() {
            if let Some(ring) = &guard.ring {
                ring.show();
                ring.request_keys();
            }
        }
    }

    fn dismiss(&mut self) {
        step_overlay_phase(&mut self.phase, OverlayEvent::Dismiss);
        self.status_note = "Hidden".to_owned();
        if let Ok(guard) = self.handles.lock() {
            if let Some(ring) = &guard.ring {
                ring.hide();
            }
        }
    }

    fn trigger_slice(&mut self, idx: usize) {
        if idx >= SLICES.len() {
            return;
        }
        let job_id = self.next_job_id;
        self.next_job_id = self.next_job_id.wrapping_add(1);
        step_overlay_phase(&mut self.phase, OverlayEvent::StartExecution(job_id));
        step_overlay_phase(
            &mut self.phase,
            OverlayEvent::FinishExecution { undo_id: job_id },
        );
        self.status_note = format!("Executed {} (job #{job_id})", SLICES[idx]);
    }
}

fn accent_color(accent: AccentColor) -> Color {
    let [r, g, b, a] = accent.to_rgba_f32();
    Color { r, g, b, a }
}

fn on_key(s: &mut AppState, ev: &KeyEvent, _tx: &mut Tx) -> bool {
    match &ev.key {
        Key::Escape => {
            s.dismiss();
            true
        }
        Key::Text(ch) if ch.len() == 1 => {
            if let Some(digit) = ch.chars().next().and_then(|c| c.to_digit(10)) {
                let idx = digit.saturating_sub(1) as usize;
                if digit >= 1 && idx < SLICES.len() {
                    s.trigger_slice(idx);
                    return true;
                }
            }
            false
        }
        _ => false,
    }
}

fn on_global_summon(s: &mut AppState, _tx: &mut Tx) {
    let handles = s.handles.clone();
    // Query Hyprland cursor off the UI thread, then update overlay state.
    HyprlandCursorProvider::new().query_cursor_async(move |cursor| {
        if let Ok(guard) = handles.lock() {
            if let Some(ring) = &guard.ring {
                ring.update(move |state, _| {
                    state.summon_with(SummonRequest {
                        paths: Vec::new(),
                        cursor,
                    });
                });
            }
        }
    });
    s.summon_with(SummonRequest {
        paths: s.files.clone(),
        cursor: s.last_cursor,
    });
}

fn view(s: &AppState, _cx: &mut Cx<AppState>) -> El {
    let accent = accent_color(s.accent);
    let bg_ring = Color {
        r: 0.08,
        g: 0.09,
        b: 0.12,
        a: 0.90,
    };
    let hub_bg = Color {
        r: 0.05,
        g: 0.06,
        b: 0.08,
        a: 0.96,
    };

    let active_slice = match s.phase {
        OverlayPhase::HoveringSlice(idx) => Some(idx),
        _ => None,
    };
    let drop_active = matches!(s.phase, OverlayPhase::DropTargetActive);

    let ring_border = if drop_active {
        accent
    } else {
        Color::WHITE.alpha(0.22)
    };

    let phase_label = match s.phase {
        OverlayPhase::Hidden => "Hidden".to_owned(),
        OverlayPhase::Summoned => "RuneRing".to_owned(),
        OverlayPhase::HoveringSlice(i) => SLICES.get(i).copied().unwrap_or("Slice").to_owned(),
        OverlayPhase::DropTargetActive => "Drop Files".to_owned(),
        OverlayPhase::Executing(id) => format!("Running #{id}"),
        OverlayPhase::ToastFeedback(id) => format!("Done · Undo #{id}"),
    };

    let mut slices_row = row().key("slices-row").gap(6.0).center();
    for (idx, label) in SLICES.iter().enumerate() {
        let hovered = active_slice == Some(idx);
        let fill = if hovered {
            accent.alpha(0.32)
        } else {
            Color::WHITE.alpha(0.08)
        };
        slices_row = slices_row.child(
            el().key(format!("slice-{idx}"))
                .px(8.0)
                .py(5.0)
                .radius(12.0)
                .fill(fill)
                .border(1.0, if hovered { accent } else { Color::WHITE.alpha(0.14) })
                .child(text(*label).color(Color::WHITE))
                .on_press(move |state: &mut AppState| state.trigger_slice(idx)),
        );
    }

    let center_hub = col()
        .key("center-hub")
        .size(s.geometry.inner_radius * 2.0, s.geometry.inner_radius * 2.0)
        .radius(s.geometry.inner_radius)
        .fill(hub_bg)
        .border(1.5, ring_border)
        .center()
        .gap(4.0)
        .child(text(phase_label).key("phase-label").color(Color::WHITE))
        .child(
            text(format!("{:?} · {:?} · {:?}", s.category, s.style, s.material))
                .key("style-label")
                .color(accent),
        )
        .on_press(|state: &mut AppState| state.dismiss());

    let outer_ring = col()
        .key("radial-ring")
        .size(s.geometry.outer_radius * 2.0, s.geometry.outer_radius * 2.0)
        .radius(s.geometry.outer_radius)
        .fill(bg_ring)
        .border(if drop_active { 2.5 } else { 1.5 }, ring_border)
        .center()
        .gap(12.0)
        .child(center_hub)
        .child(slices_row)
        .child(
            text(s.status_note.as_str())
                .key("status-note")
                .color(Color::WHITE.alpha(0.75)),
        )
        .on_drop_hover(|state: &mut AppState, over, _| {
            step_overlay_phase(&mut state.phase, OverlayEvent::DropHover(over));
            if over {
                state.status_note = "Release to drop files onto RuneRing".to_owned();
            }
        })
        .on_drop_files(|state: &mut AppState, files, _| {
            state.files = files.to_vec();
            step_overlay_phase(&mut state.phase, OverlayEvent::DropCommitted);
            state.status_note = format!("Dropped {} file(s)", state.files.len());
        });

    el().key("runering-root")
        .w_full()
        .h_full()
        .center()
        .hit()
        .fill(Color::TRANSPARENT)
        .on_pointer_move_local(|state: &mut AppState, p, _| {
            let dx = p.window_x - CANVAS_SIZE * 0.5;
            let dy = p.window_y - CANVAS_SIZE * 0.5;
            let hit = state.geometry.hit_test(dx, dy, SLICES.len());
            step_overlay_phase(&mut state.phase, OverlayEvent::PointerHit(hit));
        })
        .child(outer_ring)
}

fn app_spec() -> AppSpec<AppState> {
    AppSpec {
        scenes: &[
            ("summoned", |s| {
                s.phase = OverlayPhase::Summoned;
                s.status_note = "Summoned · 6 slices ready".to_owned();
            }),
            ("hovering", |s| {
                s.phase = OverlayPhase::HoveringSlice(1);
                s.status_note = "Hovering slice 1 (Convert)".to_owned();
            }),
            ("drop-target", |s| {
                s.phase = OverlayPhase::DropTargetActive;
                s.status_note = "Drop target active".to_owned();
            }),
            ("toast", |s| {
                s.phase = OverlayPhase::ToastFeedback(1);
                s.status_note = "Executed Convert (job #1)".to_owned();
            }),
        ],
        on_key: Some(on_key),
        ..AppSpec::new("RuneRing", (CANVAS_SIZE, CANVAS_SIZE), AppState::default, view)
    }
}

fn is_headless_invocation(args: &[String]) -> bool {
    args.iter().any(|a| {
        matches!(
            a.as_str(),
            "--snap"
                | "--tree"
                | "--script"
                | "--list-scenes"
                | "--list-windows"
                | "--trace"
                | "--strip"
                | "--video"
                | "--html"
                | "--desktop"
        )
    })
}

fn parse_summon_args(args: &[String]) -> Option<Vec<PathBuf>> {
    let pos = args.iter().position(|a| a == "--summon")?;
    let paths = args[pos + 1..]
        .iter()
        .take_while(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .collect();
    Some(paths)
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let bridge = WaylandBridge::new();

    // Single-instance CLI summon client mode: `runering-app --summon <paths...>`
    if let Some(paths) = parse_summon_args(&args) {
        let cursor = bridge.query_cursor().ok().flatten();
        let req = SummonRequest { paths, cursor };
        let socket = bridge.default_socket_path();
        match SummonIpc::send(&socket, &req) {
            Ok(()) => {
                println!("Sent summon request to {}", socket.display());
                return;
            }
            Err(err) => {
                eprintln!(
                    "No running RuneRing daemon at {} ({err})",
                    socket.display()
                );
                std::process::exit(1);
            }
        }
    }

    // Headless mode (--snap / --tree / --script / ...): no daemon socket, no Wayland compositor required.
    if is_headless_invocation(&args) {
        App::new(app_spec()).run();
        return;
    }

    // Live desktop mode: windowless host + transparent radial overlay + global shortcuts + Unix IPC.
    let handles = Arc::new(Mutex::new(OverlayHandles::default()));
    let mut app = App::new(app_spec())
        .app_id("dev.runering.app")
        .keep_running()
        .windowless()
        .global_shortcut_named(
            "alt+space",
            "runering-summon",
            "Summon RuneRing radial menu",
            on_global_summon,
        )
        .global_double_press(DoublePress::new(ShortcutModifier::Alt), on_global_summon);

    let mut overlay_state = AppState::default();
    overlay_state.handles = handles.clone();
    overlay_state.phase = OverlayPhase::Hidden;

    let overlay = app.overlay(
        OverlaySpec::new("RuneRing Overlay", (CANVAS_SIZE, CANVAS_SIZE), view)
            .options(OverlayOptions {
                display: DisplayTarget::UnderPointer,
                follow_pointer: false,
                input: OverlayInput::All,
                level: OverlayLevel::AboveOverlays,
                keys: KeyPolicy::OnDemand,
                prewarm: true,
                ..Default::default()
            })
            .on_key(on_key),
        overlay_state,
    );

    handles.lock().unwrap().ring = Some(overlay.clone());

    let socket_path = bridge.default_socket_path();
    let ipc_stop = match SummonIpc::bind(&socket_path) {
        Ok(ipc) => {
            let overlay_for_ipc = overlay.clone();
            let (stop, _join) = ipc.spawn_listener(move |req| {
                overlay_for_ipc.update(move |state, _| state.summon_with(req));
            });
            Some(stop)
        }
        Err(err) => {
            eprintln!("runering-app: summon IPC disabled ({err})");
            None
        }
    };

    app.run();

    if let Some(stop) = ipc_stop {
        stop.store(true, std::sync::atomic::Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::{Env, Mods, Runtime};

    #[test]
    fn drop_hover_drop_files_and_escape_drive_overlay_phase() {
        let mut rt = Runtime::new(
            AppState::default(),
            view,
            (CANVAS_SIZE, CANVAS_SIZE),
            Env {
                system_dark: true,
                scale: 1.0,
            },
        );
        rt.frame(0.0);
        assert_eq!(rt.state.phase, OverlayPhase::Summoned);

        let ring_center = rt.find("radial-ring").expect("radial-ring element");
        rt.drag_files(vec![PathBuf::from("/tmp/image.png")], Some(ring_center));
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.phase, OverlayPhase::DropTargetActive);

        rt.drop_files(vec![PathBuf::from("/tmp/image.png")], Some(ring_center));
        rt.frame(2.0 / 60.0);
        assert_eq!(rt.state.phase, OverlayPhase::Summoned);
        assert_eq!(rt.state.files, vec![PathBuf::from("/tmp/image.png")]);

        // Escape dismisses overlay cleanly.
        let handled = on_key(
            &mut rt.state,
            &KeyEvent {
                key: Key::Escape,
                mods: Mods::default(),
            },
            &mut Tx::default(),
        );
        assert!(handled);
        assert_eq!(rt.state.phase, OverlayPhase::Hidden);
    }
}
