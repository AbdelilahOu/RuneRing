#![forbid(unsafe_code)]
#![cfg_attr(all(target_os = "windows", not(test)), windows_subsystem = "windows")]

mod app;
mod dispatch;
mod features;
mod ring;
mod ui;

use std::sync::{Arc, Mutex};

use rune::{
    App, DisplayTarget, DoublePress, KeyPolicy, OverlayInput, OverlayLevel, OverlayOptions,
    OverlaySpec, ShortcutModifier, Tray, TrayEvent, TraySpec,
};
use runering_bridge::{default_bridge, SummonIpc, SummonRequest};
use runering_core::{normalize_shortcut, route_files, OverlayPhase};

use crate::app::events::{on_global_summon, on_key, poll, view};
use crate::app::overlay::{desired_window_backdrop, on_displays};
use crate::app::scenes::{app_spec, parse_launch_mode, tray_icon, tray_menu, LaunchMode};
use crate::app::state::{set_live_overlay_handle, AppState, OverlayHandles};
use crate::ring::{RadialCompositor, CANVAS_SIZE};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let bridge = default_bridge();

    let initial_summon = match parse_launch_mode(&args) {
        LaunchMode::PrintVersion => {
            println!("runering-app {}", env!("CARGO_PKG_VERSION"));
            return;
        }
        LaunchMode::PrintHelp => {
            println!(
                "RuneRing {} — Native radial file & action menu\n\n\
                 Usage:\n  \
                   runering-app [FILES...]        Open the ring immediately (default)\n  \
                   runering-app --summon [FILES]  Summon the ring (reuses running daemon)\n  \
                   runering-app --daemon          Start quietly in the system tray\n  \
                   runering-app --version         Print version and exit\n  \
                   runering-app --help            Print this help message",
                env!("CARGO_PKG_VERSION")
            );
            return;
        }
        // Headless mode (--snap / --tree / --strip / ...): no daemon socket, no tray, no compositor required.
        LaunchMode::Headless => {
            App::new(app_spec())
                .compositor(RadialCompositor::default())
                .run();
            return;
        }
        // Background daemon mode (`--daemon` / `--background`): start hidden in the tray.
        LaunchMode::Daemon => None,
        // Interactive launch (no args / launcher click) or `--summon`: forward to an existing
        // daemon if one is running; otherwise start the daemon and immediately open the ring.
        LaunchMode::Interactive { paths } => {
            let cursor = bridge.query_cursor().ok().flatten();
            let req = SummonRequest { paths, cursor };
            let socket = bridge.default_socket_path();
            if SummonIpc::send(&socket, &req).is_ok() {
                println!("Sent summon request to {}", socket.display());
                return;
            }
            Some(req)
        }
    };

    // Live desktop mode: windowless tray daemon + transparent radial overlay + global shortcuts + IPC.
    let handles = Arc::new(Mutex::new(OverlayHandles::default()));
    let mut overlay_state = AppState::default();
    if let Some(warn) = &overlay_state.config_warning {
        eprintln!("runering-app: {warn}");
    }
    let shortcut = normalize_shortcut(&overlay_state.config.summon_shortcut)
        .unwrap_or_else(|| "alt+space".to_owned());
    overlay_state.handles = handles.clone();
    overlay_state.display_logical_height = app::overlay::hyprland_logical_monitor_height();
    overlay_state.phase = OverlayPhase::Hidden;
    overlay_state.hovered_slice = None;
    overlay_state.bloom.set(0.0);
    if let Some(req) = &initial_summon {
        overlay_state.files = req.paths.clone();
        overlay_state.last_cursor = req.cursor;
        overlay_state.category = route_files(&req.paths);
    }

    let mut app = App::new(app_spec())
        .app_id("dev.runering.app")
        .keep_running()
        .windowless()
        .global_shortcut_named(
            &shortcut,
            "runering-summon",
            "Summon RuneRing radial menu",
            on_global_summon,
        )
        .global_double_press(DoublePress::new(ShortcutModifier::Alt), on_global_summon);

    let initial_backdrop = desired_window_backdrop(overlay_state.look.material);
    let initial_placement = overlay_state.desired_overlay_placement();
    let pin_dock_state = crate::features::files::shelf::PinDockState::new(
        overlay_state.look,
        overlay_state.workers.clone(),
    );
    let overlay = app.overlay(
        OverlaySpec::new("runering", (CANVAS_SIZE, CANVAS_SIZE), view)
            .options(OverlayOptions {
                display: DisplayTarget::UnderPointer,
                placement: Some(initial_placement),
                follow_pointer: false,
                input: OverlayInput::All,
                level: OverlayLevel::AboveOverlays,
                keys: KeyPolicy::OnDemand,
                prewarm: true,
                ..Default::default()
            })
            .window_backdrop(initial_backdrop)
            .modifier_keys()
            .on_displays(on_displays)
            .on_key(on_key)
            .poll(poll)
            .compositor(RadialCompositor::default()),
        overlay_state,
    );

    let pin_dock = app.overlay(
        OverlaySpec::new(
            "runering-pins",
            crate::features::files::shelf::PIN_BOX_COLLAPSED_SIZE,
            crate::features::files::shelf::pin_dock_view,
        )
        .options(OverlayOptions {
            display: DisplayTarget::Primary,
            placement: Some(rune::OverlayPlacement::Edge {
                edge: rune::ScreenEdge::Right,
                margin: 16.0,
                align: rune::Align::Center,
                inset: 0.0,
            }),
            follow_pointer: false,
            input: OverlayInput::All,
            level: OverlayLevel::AboveOverlays,
            keys: KeyPolicy::None,
            prewarm: true,
            ..Default::default()
        })
        .window_backdrop(initial_backdrop)
        .poll(crate::features::files::shelf::pin_dock_poll),
        pin_dock_state,
    );
    let pin_dock_self = pin_dock.clone();
    pin_dock.update(move |dock, _| {
        dock.dock_handle = Some(pin_dock_self);
    });

    {
        let mut guard = handles.lock().unwrap();
        guard.ring = Some(overlay.clone());
        guard.pin_dock = Some(pin_dock.clone());
    }
    set_live_overlay_handle(overlay.clone());
    let handles_for_app = handles.clone();
    app.handle().update(move |state, _| {
        state.handles = handles_for_app;
    });

    // Trigger one background update check on live startup if enabled in rings.toml.
    overlay.update(|state, _tx| {
        if !state.headless && state.config.auto_check_updates {
            state.start_update_check();
        }
    });

    // Interactive launches (double-clicking the app, Start Menu, or `--summon` cold start)
    // open the ring immediately on the very first frame without requiring CLI arguments.
    if let Some(req) = initial_summon {
        overlay.update(move |state, tx| {
            state.summon_with(req, Some(tx));
        });
        overlay.show();
        overlay.request_keys();
    }

    // System tray icon & menu (live mode only).
    let app_handle = app.handle();
    let overlay_for_tray = overlay.clone();
    let pin_dock_for_tray = pin_dock.clone();
    let tray = match Tray::new(
        TraySpec::new("dev.runering.app", "RuneRing", tray_icon())
            .tooltip("RuneRing — Radial File & Action Menu")
            .menu(tray_menu()),
        move |event| match event {
            TrayEvent::Activate { .. } => {
                overlay_for_tray.update(|state, tx| {
                    state.summon_with(
                        SummonRequest {
                            paths: Vec::new(),
                            cursor: None,
                        },
                        Some(tx),
                    );
                });
            }
            TrayEvent::Menu(id) => match id.as_str() {
                "show" => {
                    overlay_for_tray.update(|state, tx| {
                        state.summon_with(
                            SummonRequest {
                                paths: Vec::new(),
                                cursor: None,
                            },
                            Some(tx),
                        );
                    });
                }
                "pin-box" => {
                    pin_dock_for_tray.update(|dock, _| {
                        dock.show_drop_box();
                    });
                }
                "cycle-style" => {
                    overlay_for_tray.update(|state, _| state.cycle_style());
                }
                "quit" => app_handle.quit(),
                _ => {}
            },
            _ => {}
        },
    ) {
        Ok(tray) => Some(tray),
        Err(err) => {
            eprintln!("runering-app: system tray unavailable ({err})");
            None
        }
    };

    let socket_path = bridge.default_socket_path();
    let ipc_stop = match SummonIpc::bind(&socket_path) {
        Ok(ipc) => {
            let overlay_for_ipc = overlay.clone();
            let (stop, _join) = ipc.spawn_listener(move |req| {
                overlay_for_ipc.update(move |state, tx| state.summon_with(req, Some(tx)));
            });
            Some(stop)
        }
        Err(err) => {
            eprintln!("runering-app: summon IPC disabled ({err})");
            None
        }
    };

    app.run();

    drop(tray);
    if let Some(stop) = ipc_stop {
        stop.store(true, std::sync::atomic::Ordering::Relaxed);
    }
}
