use rune::machine::Effects;
use rune::{Align, Display, DisplayEvent, OverlayPlacement, ScreenEdge, Tx, WindowBackdrop};
use rune_motion::Spring;
use runering_core::{
    step_overlay_phase, OverlayEvent, OverlayPhase, RadialGeometry, RingMaterial, ScreenPosition,
};

use crate::app::state::{AppState, MachineEffect};
use crate::features::studios::IMAGE_STUDIO_SIZE;
use crate::features::ActivePanel;
use crate::ring::{
    CANVAS_SIZE, STANDALONE_TOAST_HEIGHT, STANDALONE_TOAST_WIDTH, TOAST_EXTRA_HEIGHT,
};

/// - `Clear | Frosted`:
///   - Windows: Desktop Acrylic (`WindowBackdrop::Acrylic`).
///   - macOS: `WindowBackdrop::None` so per-element `El::system_material(SystemMaterial::Glass)`
///     renders rounded/circular `NSGlassEffectView` without squaring off the transparent window.
///   - Linux / Wayland: `WindowBackdrop::Blur` (`ext_background_effect_v1` / KWin / Hyprland blur).
pub(crate) fn desired_window_backdrop(material: RingMaterial) -> WindowBackdrop {
    match material {
        RingMaterial::Solid => WindowBackdrop::None,
        RingMaterial::Clear | RingMaterial::Frosted => {
            #[cfg(target_os = "windows")]
            {
                WindowBackdrop::Acrylic
            }
            #[cfg(target_os = "macos")]
            {
                WindowBackdrop::None
            }
            #[cfg(not(any(target_os = "windows", target_os = "macos")))]
            {
                WindowBackdrop::Blur
            }
        }
    }
}

pub(crate) const SCREEN_ANCHOR_MARGIN: f32 = 24.0;
pub(crate) const FALLBACK_CENTER_TOP_MARGIN: f32 = 140.0;

pub(crate) fn hyprland_logical_monitor_height() -> Option<f32> {
    runering_bridge::hyprland_logical_monitor_height()
}

/// Compute the native overlay placement for the selected screen anchor.
pub(crate) fn overlay_placement_for(
    position: ScreenPosition,
    overlay_size: (f32, f32),
    display_logical_height: Option<f32>,
) -> OverlayPlacement {
    match position {
        ScreenPosition::TopLeft => OverlayPlacement::Edge {
            edge: ScreenEdge::Top,
            margin: SCREEN_ANCHOR_MARGIN,
            align: Align::Start,
            inset: SCREEN_ANCHOR_MARGIN,
        },
        ScreenPosition::TopRight => OverlayPlacement::Edge {
            edge: ScreenEdge::Top,
            margin: SCREEN_ANCHOR_MARGIN,
            align: Align::End,
            inset: SCREEN_ANCHOR_MARGIN,
        },
        ScreenPosition::BottomLeft => OverlayPlacement::Edge {
            edge: ScreenEdge::Bottom,
            margin: SCREEN_ANCHOR_MARGIN,
            align: Align::Start,
            inset: SCREEN_ANCHOR_MARGIN,
        },
        ScreenPosition::BottomRight => OverlayPlacement::Edge {
            edge: ScreenEdge::Bottom,
            margin: SCREEN_ANCHOR_MARGIN,
            align: Align::End,
            inset: SCREEN_ANCHOR_MARGIN,
        },
        ScreenPosition::Center => {
            let margin = match display_logical_height {
                Some(dh) if dh > overlay_size.1 => ((dh - overlay_size.1) * 0.5).max(16.0),
                Some(_) => 16.0,
                None => FALLBACK_CENTER_TOP_MARGIN,
            };
            OverlayPlacement::Edge {
                edge: ScreenEdge::Top,
                margin,
                align: Align::Center,
                inset: 0.0,
            }
        }
    }
}

pub(crate) fn on_displays(
    s: &mut AppState,
    _ev: &DisplayEvent,
    displays: &[Display],
    _tx: &mut Tx,
) {
    if let Some(hypr_h) = hyprland_logical_monitor_height() {
        s.display_logical_height = Some(hypr_h);
        s.sync_overlay_size();
        return;
    }
    let target = displays
        .iter()
        .find(|d| d.primary)
        .or_else(|| displays.first());
    if let Some(d) = target {
        let scale = (d.scale as f32).max(1.0);
        let (_, (_, work_h_px)) = d.work_area();
        let raw_h = if work_h_px > 0 { work_h_px } else { d.size.1 };
        let logical_h = raw_h as f32 / scale;
        if logical_h.is_finite() && logical_h > 0.0 {
            s.display_logical_height = Some(logical_h);
            s.sync_overlay_size();
        }
    }
}

impl AppState {
    /// Computes the exact responsive overlay dimensions for the active view/panel.
    pub fn desired_overlay_size(&self) -> (f32, f32) {
        match self.active_panel {
            ActivePanel::None => {
                if self.dictation.is_some() {
                    (324.0, 56.0)
                } else if self.toast_only_mode && self.has_visible_toast() {
                    (STANDALONE_TOAST_WIDTH, STANDALONE_TOAST_HEIGHT)
                } else if self.has_visible_toast() || self.active_sub_ring.is_some() {
                    (CANVAS_SIZE, CANVAS_SIZE + TOAST_EXTRA_HEIGHT)
                } else {
                    (CANVAS_SIZE, CANVAS_SIZE)
                }
            }
            ActivePanel::Settings => (640.0, 448.0),
            ActivePanel::Clipboard => {
                let h = (180.0 + self.clipboard.entries().len().min(6) as f32 * 52.0)
                    .clamp(260.0, 480.0);
                (456.0, h)
            }
            ActivePanel::Shelf => self.shelf.desired_panel_size(),
            ActivePanel::PinBox => self.shelf.desired_dock_size(),
            ActivePanel::ToolParams => (436.0, 410.0),
            ActivePanel::AiPacks => (472.0, 440.0),
            ActivePanel::Studio => self.studio.as_ref().map_or(IMAGE_STUDIO_SIZE, |st| {
                st.panel_size_for_display(self.display_logical_height)
            }),
            ActivePanel::SliceEditor => {
                let h = (345.0
                    + self
                        .config
                        .slices_for(self.slice_editor.category)
                        .len()
                        .min(8) as f32
                        * 38.0)
                    .clamp(440.0, 620.0);
                (492.0, h)
            }
        }
    }

    pub fn desired_overlay_placement(&self) -> OverlayPlacement {
        // Settings and other modal sheets ALWAYS open dead-center on screen across all
        // platforms, independent of the radial ring's configured corner anchor.
        let effective_position = if self.active_panel != ActivePanel::None {
            ScreenPosition::Center
        } else {
            self.config.position
        };
        overlay_placement_for(
            effective_position,
            self.desired_overlay_size(),
            self.display_logical_height,
        )
    }

    pub(crate) fn sync_overlay_size(&self) {
        if let Ok(guard) = self.handles.lock() {
            if let Some(ring) = &guard.ring {
                ring.resize(self.desired_overlay_size());
                ring.set_placement(Some(self.desired_overlay_placement()));
            }
        }
    }

    pub(crate) fn sync_overlay_backdrop(&self) {
        let backdrop = desired_window_backdrop(self.look.material);
        let look = self.look;
        if let Ok(guard) = self.handles.lock() {
            if let Some(ring) = &guard.ring {
                ring.set_window_backdrop(backdrop);
            }
            if let Some(pin_dock) = &guard.pin_dock {
                pin_dock.set_window_backdrop(backdrop);
                pin_dock.update(move |dock, _| {
                    dock.look = look;
                });
            }
        }
    }

    pub(crate) fn set_active_panel(&mut self, next: ActivePanel, tx: Option<&mut Tx>) {
        let prev = self.active_panel;
        if prev == next {
            return;
        }
        self.active_panel = next;
        let crossing_surface = (prev == ActivePanel::None) != (next == ActivePanel::None);
        if crossing_surface && !self.headless {
            if let Ok(guard) = self.handles.lock() {
                if let Some(ring) = &guard.ring {
                    // Hide before resizing/repositioning so the compositor never flashes
                    // the previous surface buffer cropped or displaced at the new anchor.
                    ring.hide();
                    ring.resize(self.desired_overlay_size());
                    ring.set_placement(Some(self.desired_overlay_placement()));
                }
            }
            if next == ActivePanel::None {
                // Smooth, subtle spring settle-in when returning to the ring.
                self.bloom.set(0.84);
                self.bloom
                    .animate_to(1.0, Spring::new(0.20, 0.08), self.now);
            }
            let show_at = self.now + 0.028;
            self.pending_reshow_at = Some(show_at);
            if let Some(tx_ref) = tx {
                tx_ref.wake_at(show_at);
            } else if let Ok(guard) = self.handles.lock() {
                if let Some(ring) = &guard.ring {
                    ring.update(move |_, tx| tx.wake_at(show_at));
                }
            }
        } else {
            self.sync_overlay_size();
        }
    }

    /// Drives the explicit `rune::machine` transition + side effects.
    pub(crate) fn transition(&mut self, event: OverlayEvent, tx: Option<&mut Tx>) {
        let prev = self.phase;
        step_overlay_phase(&mut self.phase, event);
        let next = self.phase;

        let mut effects = Effects::none();
        match (prev, next, event) {
            (_, OverlayPhase::Hidden, OverlayEvent::Dismiss) => {
                self.hovered_slice = None;
                self.toast_attempt = None;
                self.active_toast = None;
                self.cancel_interactive_tool();
                effects.push(MachineEffect::AnimateBloom {
                    from: self.current_bloom(),
                    to: 0.0,
                });
                effects.push(MachineEffect::HideOverlay);
            }
            (_, OverlayPhase::Summoned, OverlayEvent::Summon) => {
                self.hovered_slice = None;
                self.toast_attempt = None;
                self.active_toast = None;
                self.cancel_interactive_tool();
                effects.push(MachineEffect::ShowOverlay);
                if prev == OverlayPhase::Hidden {
                    effects.push(MachineEffect::AnimateBloom {
                        from: 0.16,
                        to: 1.0,
                    });
                }
                effects.push(MachineEffect::AnimateBulge {
                    to: 0.0,
                    angle: None,
                });
            }
            (_, OverlayPhase::HoveringSlice(idx), _) => {
                if self.hovered_slice != Some(idx) {
                    self.hovered_slice = Some(idx);
                    let angle = RadialGeometry::sector_mid_angle(idx, self.active_slices().len());
                    effects.push(MachineEffect::AnimateBulge { to: 1.0, angle });
                    self.maybe_request_sub_ring_hover_estimate(idx);
                }
            }
            (_, OverlayPhase::Summoned, OverlayEvent::PointerHit(_))
            | (OverlayPhase::HoveringSlice(_), OverlayPhase::Summoned, _) => {
                if self.hovered_slice.is_some() {
                    self.hovered_slice = None;
                    effects.push(MachineEffect::AnimateBulge {
                        to: 0.0,
                        angle: None,
                    });
                }
            }
            (_, OverlayPhase::ToastFeedback(_), OverlayEvent::FinishExecution { .. }) => {
                let attempt = self.seq.next();
                let due = self.now + 4.5;
                self.toast_attempt = Some((attempt, due));
                effects.push(MachineEffect::ArmToastDismiss { attempt, due });
            }
            _ => {}
        }

        self.apply_effects(effects, tx);
        if prev != next {
            self.sync_overlay_size();
        }
    }

    pub(crate) fn apply_effects(
        &mut self,
        effects: Effects<MachineEffect>,
        mut tx: Option<&mut Tx>,
    ) {
        for eff in effects {
            match eff {
                MachineEffect::ShowOverlay => {
                    if let Ok(guard) = self.handles.lock() {
                        if let Some(ring) = &guard.ring {
                            ring.resize(self.desired_overlay_size());
                            ring.set_placement(Some(self.desired_overlay_placement()));
                            ring.show();
                            ring.request_keys();
                        }
                    }
                }
                MachineEffect::HideOverlay => {
                    if let Ok(guard) = self.handles.lock() {
                        if let Some(ring) = &guard.ring {
                            ring.hide();
                        }
                    }
                }
                MachineEffect::AnimateBloom { from, to } => {
                    self.bloom.set(from);
                    let spring = if to > from {
                        Spring::new(0.32, 0.14)
                    } else {
                        Spring::new(0.18, 0.0)
                    };
                    self.bloom.animate_to(to, spring, self.now);
                }
                MachineEffect::AnimateBulge { to, angle } => {
                    if let Some(a) = angle {
                        self.bulge_angle = Some(a);
                    }
                    let spring = if to > 0.5 {
                        Spring::new(0.24, 0.16)
                    } else {
                        Spring::new(0.24, 0.0)
                    };
                    self.bulge.animate_to(to, spring, self.now);
                }
                MachineEffect::ArmToastDismiss { due, .. } => {
                    if let Some(tx_ref) = tx.as_deref_mut() {
                        tx_ref.wake_at(due);
                    }
                }
            }
        }
    }
}
