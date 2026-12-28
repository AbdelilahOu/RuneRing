#![forbid(unsafe_code)]

use std::f32::consts::FRAC_PI_2;

use radial_overlay::geometry::{CANVAS_SIZE, HitResult, RadialGeometry};
use radial_overlay::styles::{
    AccentColor, FX_MARK_HIGHLIGHT, FX_MARK_UNDERLAY, RadialRenderParams, RingMaterial, RingStyle,
    SliceItem, build_fx_layers, build_radial_wheel_el, sample_slices,
};
use rune::compose::{Compositor, Frame};
use rune::{
    App, AppSpec, Cx, DisplayTarget, El, Key, KeyEvent, KeyPolicy, OverlayInput,
    OverlayLevel, OverlayOptions, OverlaySpec, Tx, WindowOptions, WindowSpec, el,
};
use rune_fx::{FxFrame, FxOptions, FxRenderer};
use rune_motion::{Animated, Spring};

/// Explicit modal state machine for the radial overlay (mirrors `runering-core` / `rune::machine`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OverlayPhase {
    Hidden,
    Summoned,
    HoveringSlice(usize),
    DropTargetActive,
    Executing(u64),
    ToastFeedback(u64),
}

pub struct RadialApp {
    pub phase: OverlayPhase,
    pub style: RingStyle,
    pub material: RingMaterial,
    pub accent: AccentColor,
    pub geometry: RadialGeometry,
    pub slices: Vec<SliceItem>,
    pub hovered_slice: Option<usize>,
    pub last_executed: Option<String>,
    pub job_seq: u64,
    pub now: f64,
    pub bloom: Animated<f32>,
    pub bulge: Animated<f32>,
    pub bulge_angle: Option<f32>,
}

impl RadialApp {
    fn new() -> Self {
        let slices = sample_slices();
        let initial_angle = RadialGeometry::sector_mid_angle(1, slices.len());
        Self {
            phase: OverlayPhase::HoveringSlice(1),
            style: RingStyle::Ring,
            material: RingMaterial::Frosted,
            accent: AccentColor::Amber,
            geometry: RadialGeometry::default(),
            slices,
            hovered_slice: Some(1),
            last_executed: None,
            job_seq: 0,
            now: 0.0,
            bloom: Animated::new(1.0),
            bulge: Animated::new(1.0),
            bulge_angle: initial_angle,
        }
    }

    fn summon_bloom(&mut self, now: f64) {
        self.phase = match self.hovered_slice {
            Some(i) => OverlayPhase::HoveringSlice(i),
            None => OverlayPhase::Summoned,
        };
        self.bloom.set(0.16);
        self.bloom.animate_to(1.0, Spring::new(0.42, 0.24), now);
    }

    fn set_hover(&mut self, slice: Option<usize>) {
        if self.hovered_slice == slice {
            return;
        }
        self.hovered_slice = slice;
        match slice {
            Some(idx) if idx < self.slices.len() => {
                self.phase = OverlayPhase::HoveringSlice(idx);
                self.bulge_angle = RadialGeometry::sector_mid_angle(idx, self.slices.len());
                self.bulge.animate_to(1.0, Spring::new(0.28, 0.22), self.now);
            }
            _ => {
                if matches!(self.phase, OverlayPhase::HoveringSlice(_)) {
                    self.phase = OverlayPhase::Summoned;
                }
                self.bulge.animate_to(0.0, Spring::new(0.32, 0.0), self.now);
            }
        }
    }

    fn trigger_slice(&mut self, idx: usize) {
        if let Some(slice) = self.slices.get(idx) {
            self.job_seq += 1;
            let job_id = self.job_seq;
            self.phase = OverlayPhase::Executing(job_id);
            self.hovered_slice = Some(idx);
            self.bulge_angle = RadialGeometry::sector_mid_angle(idx, self.slices.len());
            self.bulge.animate_to(1.0, Spring::new(0.24, 0.25), self.now);
            self.last_executed = Some(slice.title.to_owned());
            self.phase = OverlayPhase::ToastFeedback(job_id);
        }
    }

    fn dismiss(&mut self, tx: &mut Tx) {
        self.phase = OverlayPhase::Hidden;
        self.hovered_slice = None;
        self.bloom.animate_to(0.0, Spring::new(0.22, 0.0), self.now);
        if !rune::is_headless() {
            tx.quit();
        }
    }

    fn current_bloom(&self) -> f32 {
        self.bloom.sample(self.now).clamp(0.0, 1.25)
    }

    fn current_bulge(&self) -> f32 {
        self.bulge.sample(self.now).clamp(0.0, 1.35)
    }
}

fn on_key(s: &mut RadialApp, event: &KeyEvent, tx: &mut Tx) -> bool {
    match &event.key {
        Key::Escape => {
            s.dismiss(tx);
            true
        }
        Key::Text(t) => match t.as_str() {
            "s" | "S" => {
                s.style = s.style.next();
                true
            }
            "m" | "M" => {
                s.material = s.material.next();
                true
            }
            "a" | "A" => {
                s.accent = s.accent.next();
                true
            }
            " " => {
                s.summon_bloom(s.now);
                true
            }
            d if d.len() == 1 && d.as_bytes()[0].is_ascii_digit() => {
                let digit = (d.as_bytes()[0] - b'0') as usize;
                if (1..=8).contains(&digit) {
                    s.trigger_slice(digit - 1);
                    return true;
                }
                false
            }
            _ => false,
        },
        _ => false,
    }
}

fn poll(s: &mut RadialApp, now: f64, _tx: &mut Tx) -> bool {
    s.now = now;
    !s.bloom.is_settled(now) || !s.bulge.is_settled(now)
}

fn view(s: &RadialApp, _cx: &mut Cx<RadialApp>) -> El {
    let bloom = s.current_bloom();
    let bulge = s.current_bulge();

    let status_line = match s.phase {
        OverlayPhase::ToastFeedback(_) => s.last_executed.as_deref(),
        _ => None,
    };

    let wheel = build_radial_wheel_el(&RadialRenderParams {
        geometry: s.geometry,
        style: s.style,
        material: s.material,
        accent: s.accent,
        slices: &s.slices,
        hovered: s.hovered_slice,
        bloom,
        bulge,
        bulge_angle: s.bulge_angle,
        status_line,
    });

    el()
        .key("radial-overlay-root")
        .w_full()
        .h_full()
        .center()
        .hit()
        .on_pointer_move_local(|s: &mut RadialApp, p, _tx| {
            let hit = s.geometry.hit_test_point(p.x, p.y, s.slices.len());
            match hit {
                HitResult::Slice(idx) => s.set_hover(Some(idx)),
                HitResult::CenterHub | HitResult::Outside => s.set_hover(None),
            }
        })
        .on_press(|s: &mut RadialApp, tx: &mut Tx| {
            if let Some(idx) = s.hovered_slice {
                s.trigger_slice(idx);
            } else {
                s.dismiss(tx);
            }
        })
        .child(wheel)
}

/// GPU compositor wiring `rune-fx` glow/aura layers into `El::effect` slots
/// while preserving transparent canvas output for both live overlays and headless `--snap`/`--strip`.
#[derive(Default)]
struct RadialCompositor {
    fx: Option<(rune::compose::DeviceKey, rune::wgpu::TextureFormat, FxRenderer)>,
    animating: bool,
}

impl Compositor<RadialApp> for RadialCompositor {
    fn animating(&self) -> bool {
        self.animating
    }

    fn release_gpu(&mut self) {
        self.fx = None;
    }

    fn render(&mut self, f: &mut Frame<'_, RadialApp>) {
        let device_key = f.device_key();
        let format = f.format;
        let (w, h) = f.size;
        let scale = f.rt.env().scale;
        let now = f.rt.t;
        let t = now as f32;

        // Read state for FX layers.
        let s = &f.rt.state;
        let bloom = s.bloom.sample(now).clamp(0.0, 1.25);
        let bulge = s.bulge.sample(now).clamp(0.0, 1.35);
        let (underlay, highlight) = build_fx_layers(
            s.geometry,
            s.style,
            s.accent,
            s.hovered_slice,
            s.slices.len(),
            bloom,
            bulge,
            s.bulge_angle,
            t,
        );
        let underlay_len = underlay.len();
        let mut all_layers = Vec::with_capacity(underlay.len() + highlight.len());
        all_layers.extend(underlay);
        all_layers.extend(highlight);

        let fx_ok = f
            .adapter()
            .is_none_or(|adapter| FxRenderer::supported(adapter, f.device).is_ok());

        let mut prepared_fx = false;
        if fx_ok && !all_layers.is_empty() {
            let needs_rebuild = self
                .fx
                .as_ref()
                .is_none_or(|(dk, fmt, _)| *dk != device_key || *fmt != format);
            if needs_rebuild {
                let mut renderer = FxRenderer::new(f.device, format, FxOptions { dither: true });
                renderer.set_srgb_blend(f.srgb_blend());
                self.fx = Some((device_key, format, renderer));
            }
            if let Some((_, _, fx)) = self.fx.as_mut() {
                fx.set_srgb_blend(f.srgb_blend());
                fx.prepare_with_encoder(
                    f.device,
                    f.queue,
                    f.encoder,
                    &FxFrame {
                        viewport: [w, h],
                        scale,
                        layers: &all_layers,
                        backdrop: None,
                        sources: &[],
                    },
                    &[],
                );
                prepared_fx = true;
            }
        }

        // Only keep the display link active while springs are in motion.
        self.animating = !f.rt.state.bloom.is_settled(now) || !f.rt.state.bulge.is_settled(now);

        f.prepare_ui();
        let clear = [0.0, 0.0, 0.0, 0.0];
        let fx_ref = self.fx.as_ref().map(|(_, _, r)| r);
        f.ui.draw_with(f.encoder, f.target, clear, &mut |pass, site| {
            if !prepared_fx {
                return;
            }
            let Some(fx) = fx_ref else { return };
            match site.mark {
                FX_MARK_UNDERLAY => {
                    for i in 0..underlay_len {
                        fx.draw_layer(pass, i);
                    }
                }
                FX_MARK_HIGHLIGHT => {
                    for i in underlay_len..all_layers.len() {
                        fx.draw_layer(pass, i);
                    }
                }
                _ => {}
            }
        });
    }
}

fn spec() -> AppSpec<RadialApp> {
    AppSpec {
        on_key: Some(on_key),
        poll: Some(poll),
        scenes: &[
            ("ring", |s| {
                s.style = RingStyle::Ring;
                s.material = RingMaterial::Frosted;
                s.accent = AccentColor::Amber;
                s.hovered_slice = Some(1);
                s.phase = OverlayPhase::HoveringSlice(1);
                s.bulge_angle = RadialGeometry::sector_mid_angle(1, s.slices.len());
                s.bloom.set(1.0);
                s.bulge.set(1.0);
            }),
            ("glass", |s| {
                s.style = RingStyle::Glass;
                s.material = RingMaterial::Frosted;
                s.accent = AccentColor::Ice;
                s.hovered_slice = Some(2);
                s.phase = OverlayPhase::HoveringSlice(2);
                s.bulge_angle = RadialGeometry::sector_mid_angle(2, s.slices.len());
                s.bloom.set(1.0);
                s.bulge.set(1.0);
            }),
            ("liquid", |s| {
                s.style = RingStyle::Liquid;
                s.material = RingMaterial::Solid;
                s.accent = AccentColor::Champagne;
                s.hovered_slice = Some(0);
                s.phase = OverlayPhase::HoveringSlice(0);
                s.bulge_angle = Some(-FRAC_PI_2 + std::f32::consts::FRAC_PI_8);
                s.bloom.set(1.0);
                s.bulge.set(1.0);
            }),
            ("bloom", |s| {
                s.style = RingStyle::Liquid;
                s.material = RingMaterial::Frosted;
                s.accent = AccentColor::Amber;
                s.hovered_slice = Some(1);
                s.phase = OverlayPhase::HoveringSlice(1);
                s.bulge_angle = RadialGeometry::sector_mid_angle(1, s.slices.len());
                s.bulge.set(0.0);
                s.bulge.animate_to(1.0, Spring::new(0.45, 0.20), 0.0);
                s.summon_bloom(0.0);
            }),
        ],
        ..AppSpec::new("RuneRing Radial Spike", (CANVAS_SIZE, CANVAS_SIZE), RadialApp::new, view)
    }
}

fn main() {
    if rune::is_headless() {
        App::new(spec())
            .compositor(RadialCompositor::default())
            .run();
        return;
    }

    let use_overlay = std::env::args().any(|a| a == "--overlay");
    if use_overlay {
        rune::run_windows(|_| {
            let mut app = App::new(spec()).windowless();
            let overlay = app.overlay(
                OverlaySpec::new("RuneRing Overlay", (CANVAS_SIZE, CANVAS_SIZE), view)
                    .options(OverlayOptions {
                        display: DisplayTarget::UnderPointer,
                        follow_pointer: false,
                        input: OverlayInput::All,
                        keys: KeyPolicy::OnDemand,
                        level: OverlayLevel::AboveOverlays,
                        prewarm: true,
                        ..Default::default()
                    })
                    .on_key(on_key),
                RadialApp::new(),
            );
            overlay.show();
            overlay.request_keys();
            vec![WindowSpec::from_app("radial-overlay", app)
                .options(WindowOptions::default().transparent(true))]
        });
    } else {
        rune::run_windows(|_| {
            let app = App::new(spec()).compositor(RadialCompositor::default());
            let opts = WindowOptions::default()
                .borderless(true)
                .transparent(true)
                .always_on_top(true)
                .resizable(false);
            vec![WindowSpec::from_app("radial-overlay", app).options(opts)]
        });
    }
}
