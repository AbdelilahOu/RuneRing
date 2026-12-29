import { For, createMemo, createSignal } from "solid-js";
import {
  RINGS,
  type RingCategoryId,
  type WheelStyle,
} from "../data/rings";
import { detectPlatform } from "../utils/reveal";
import AppIcon from "./AppIcon";
import InteractiveWheel from "./InteractiveWheel";

const RELEASES_URL = "https://github.com/AbdelilahOu/RuneRing/releases/latest";

const PLATFORM_LABELS = {
  linux: "Download for Linux",
  macos: "Download for macOS",
  windows: "Download for Windows",
} as const;

const RING_EXT_BADGE: Record<RingCategoryId, string> = {
  images: "PNG",
  video: "MP4",
  audio: "WAV",
  pdf: "PDF",
  files: "DIR",
  starter: "APP",
};

export default function HeroSection(props: { onOpenDocs: () => void }) {
  const [categoryId, setCategoryId] = createSignal<RingCategoryId>("images");
  const [style, setStyle] = createSignal<WheelStyle>("Glass");
  const [lastResult, setLastResult] = createSignal("hero_shot_q75.jpg · -68%");

  const os = detectPlatform();
  const activeRing = createMemo(
    () => RINGS.find((r) => r.id === categoryId()) ?? RINGS[0],
  );

  return (
    <section class="hero-section">
      <div class="container">
        <div class="hero-header">
          <AppIcon uid="hero" size={68} class="hero-app-icon" />

          <h1 class="hero-title">
            One ring for every file.
            <br />
            <span class="tone-muted">Zero dialogs. Zero uploads.</span>
          </h1>

          <p class="hero-lede">
            Summon a GPU-rendered radial wheel under your cursor for{" "}
            <span class="inline-chip">photos</span>{" "}
            <span class="inline-chip">videos</span>{" "}
            <span class="inline-chip">PDFs</span>{" "}
            <span class="inline-chip">audio</span> and{" "}
            <span class="inline-chip">utilities</span>. Pick options inside
            nested sub-rings and run offline tools with SQLite Undo.
          </p>

          <div class="hero-cta-row">
            <a
              href={RELEASES_URL}
              target="_blank"
              rel="noreferrer"
              class="btn-obsidian"
              id="hero-download-btn"
            >
              <span>{PLATFORM_LABELS[os]}</span>
            </a>
            <button
              type="button"
              class="btn-paper"
              id="hero-docs-btn"
              onClick={props.onOpenDocs}
            >
              Read Documentation
            </button>
          </div>

          <div class="hero-footnote">
            <kbd>Super</kbd>
            <span>+</span>
            <kbd>R</kbd>
            <span>·</span>
            <span>
              <strong>Linux</strong>, <strong>macOS</strong> &amp;{" "}
              <strong>Windows</strong>
            </span>
            <span>·</span>
            <span>Pure Rust + Rune · Free &amp; Open Source</span>
          </div>
        </div>

        {/* Interactive Desktop Showcase Stage */}
        <div class="hero-stage-outer" id="hero-stage">
          <div class="desktop-chrome" aria-hidden="true">
            <div class="desktop-chrome-left">
              <span class="traffic-dots">
                <span />
                <span />
                <span />
              </span>
              <span>RuneRing Overlay</span>
            </div>
            <div class="desktop-chrome-center">
              <span>Dropped onto cursor</span>
              <span class="desktop-file-pill">
                <span class="file-ext-dot" />
                {activeRing().sampleFile}
              </span>
            </div>
            <div class="desktop-chrome-right">
              <span>GPU · 120fps</span>
            </div>
          </div>

          <div class="hero-stage-grid">
            {/* Left ambient desktop cue cards */}
            <div class="stage-side stage-side-left">
              <div class="floating-cue">
                <div class="cue-top">
                  <span class="cue-label">Context Router</span>
                  <span class="cue-status">{activeRing().name}</span>
                </div>
                <div class="cue-file-row">
                  <span
                    class={`cue-thumb ${
                      categoryId() === "pdf"
                        ? "pdf"
                        : categoryId() === "video"
                          ? "vid"
                          : ""
                    }`}
                  >
                    {RING_EXT_BADGE[categoryId()]}
                  </span>
                  <div class="cue-meta">
                    <span class="cue-name">{activeRing().sampleFile}</span>
                    <span class="cue-sub">{activeRing().sampleSize} · Ready</span>
                  </div>
                </div>
              </div>

              <div class="floating-cue">
                <div class="cue-top">
                  <span class="cue-label">Summon</span>
                  <span class="cue-status">Instant</span>
                </div>
                <div class="cue-keys">
                  <kbd class="cue-key-press">Super</kbd>
                  <span>+</span>
                  <kbd class="cue-key-press">R</kbd>
                  <span class="cue-sub">or drag file</span>
                </div>
              </div>
            </div>

            {/* Center real interactive GPU radial wheel */}
            <InteractiveWheel
              uid="hero"
              categoryId={categoryId()}
              style={style()}
              onCategoryChange={setCategoryId}
              onActionToast={(msg) => setLastResult(msg.replace(/^Saved /, ""))}
            />

            {/* Right ambient live savings & Undo cue cards */}
            <div class="stage-side stage-side-right">
              <div class="floating-cue">
                <div class="cue-top">
                  <span class="cue-label">Live Estimate</span>
                  <span class="cue-status green">-68%</span>
                </div>
                <div class="cue-meta">
                  <span class="cue-name">446 KB → ~142 KB</span>
                  <span class="cue-sub">Computed off UI thread</span>
                </div>
                <div class="cue-bar-track">
                  <div class="cue-bar-fill" />
                </div>
              </div>

              <div class="floating-cue">
                <div class="cue-top">
                  <span class="cue-label">SQLite Undo</span>
                  <span class="cue-status green">Safe</span>
                </div>
                <div class="cue-meta">
                  <span class="cue-name">{lastResult()}</span>
                  <span class="cue-sub">Non-destructive sibling saved</span>
                </div>
              </div>
            </div>
          </div>

          {/* Stage bottom dock: ring tabs + GPU style switcher */}
          <div class="stage-dock">
            <div
              class="segmented-track"
              role="tablist"
              aria-label="Hero wheel file context"
            >
              <For each={RINGS}>
                {(ring) => (
                  <button
                    type="button"
                    role="tab"
                    aria-selected={categoryId() === ring.id}
                    class={`seg-btn ${categoryId() === ring.id ? "active" : ""}`}
                    onClick={() => setCategoryId(ring.id)}
                  >
                    {ring.name}
                  </button>
                )}
              </For>
            </div>

            <span class="stage-hint">
              Click <strong>Compress</strong>, <strong>Convert</strong>, or{" "}
              <strong>Resize</strong> to open a sub-ring
            </span>

            <div
              class="segmented-track"
              role="group"
              aria-label="Hero wheel GPU style"
            >
              <For each={["Ring", "Glass", "Mono"] as WheelStyle[]}>
                {(s) => (
                  <button
                    type="button"
                    class={`seg-btn ${style() === s ? "active" : ""}`}
                    onClick={() => setStyle(s)}
                  >
                    {s}
                  </button>
                )}
              </For>
            </div>
          </div>
        </div>
      </div>
    </section>
  );
}
