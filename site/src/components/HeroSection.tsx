import { For, Show, createEffect, createMemo, createSignal } from "solid-js";
import {
  RINGS,
  type EstimateInfo,
  type RingCategoryId,
  type WheelStyle,
} from "../data/rings";
import { detectPlatform } from "../utils/reveal";
import AppIcon from "./AppIcon";
import InteractiveWheel, {
  type WheelActionEvent,
  type WheelHoverInfo,
} from "./InteractiveWheel";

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

const RING_THUMB_CLASS: Record<RingCategoryId, string> = {
  images: "",
  video: "vid",
  audio: "aud",
  pdf: "pdf",
  files: "dir",
  starter: "app",
};

interface UndoCardState {
  status: "ready" | "saved" | "undone" | "revealed";
  title: string;
  sub: string;
  canUndo: boolean;
  lastEstimate?: EstimateInfo;
}

export default function HeroSection(props: { onOpenDocs: () => void }) {
  const [categoryId, setCategoryId] = createSignal<RingCategoryId>("images");
  const [style, setStyle] = createSignal<WheelStyle>("Glass");
  const [hoverInfo, setHoverInfo] = createSignal<WheelHoverInfo | null>(null);

  const os = detectPlatform();
  const activeRing = createMemo(
    () => RINGS.find((r) => r.id === categoryId()) ?? RINGS[0],
  );

  const [undoCard, setUndoCard] = createSignal<UndoCardState>({
    status: "ready",
    title: RINGS[0].defaultUndoResult,
    sub: RINGS[0].defaultUndoSub,
    canUndo: false,
  });

  // Keep the Undo card and hover state synced whenever the active ring tab changes
  createEffect(() => {
    const ring = activeRing();
    setHoverInfo(null);
    setUndoCard({
      status: "ready",
      title: ring.defaultUndoResult,
      sub: ring.defaultUndoSub,
      canUndo: false,
    });
  });

  const handleActionResult = (event: WheelActionEvent) => {
    const cleanTitle = event.message.replace(/^(Saved|Created|Merged into) /, "");
    if (event.type === "executed") {
      setUndoCard({
        status: "saved",
        title: cleanTitle,
        sub:
          event.actionKind === "file"
            ? "Non-destructive sibling saved"
            : event.actionKind === "clipboard"
              ? "Copied to system clipboard"
              : "Opened local overlay panel",
        canUndo: event.actionKind === "file",
        lastEstimate: event.estimate,
      });
    } else if (event.type === "undone") {
      setUndoCard({
        status: "undone",
        title: "Reverted via SQLite Undo",
        sub: `${activeRing().sampleFile} untouched`,
        canUndo: false,
      });
    } else if (event.type === "revealed") {
      setUndoCard((prev) => ({
        ...prev,
        status: "revealed",
        sub: `Revealed beside ${activeRing().sampleFile}`,
      }));
    }
  };

  const handleCardUndo = () => {
    setUndoCard({
      status: "undone",
      title: "Reverted via SQLite Undo",
      sub: `${activeRing().sampleFile} untouched`,
      canUndo: false,
    });
  };

  const liveEstimate = createMemo<EstimateInfo>(() => {
    const info = hoverInfo();
    if (info?.subOption?.estimate) return info.subOption.estimate;
    if (info?.slice?.estimate) return info.slice.estimate;
    const executed = undoCard().lastEstimate;
    if (executed && undoCard().status === "saved") return executed;
    return activeRing().defaultEstimate;
  });

  const subRingSliceNames = createMemo(() =>
    activeRing()
      .slices.filter((s) => Boolean(s.subRing))
      .map((s) => s.label),
  );

  const contextStatusSub = createMemo(() => {
    const info = hoverInfo();
    if (info?.subRingTitle) {
      return `${activeRing().sampleSize} · ${info.subRingTitle}`;
    }
    const status = undoCard().status;
    if (status === "saved") return `${activeRing().sampleSize} · Saved`;
    if (status === "undone") return `${activeRing().sampleSize} · Reverted`;
    return `${activeRing().sampleSize} · Ready`;
  });

  const undoBadge = createMemo(() => {
    switch (undoCard().status) {
      case "saved":
        return { text: "Logged", cls: "green" };
      case "undone":
        return { text: "Undone", cls: "amber" };
      case "revealed":
        return { text: "Revealed", cls: "" };
      default:
        return { text: "Safe", cls: "green" };
    }
  });

  return (
    <section class="hero-section">
      <div class="container">
        <div class="hero-header">
          <AppIcon uid="hero" size={68} class="hero-app-icon" />

          <h1 class="hero-title">
            Your desktop’s Swiss Army ring.
            <br />
            <span class="tone-muted">Fast, local, and reversible.</span>
          </h1>

          <p class="hero-lede">
            Open a GPU-rendered radial wheel under your cursor for{" "}
            <span class="inline-chip">photos</span>{" "}
            <span class="inline-chip">videos</span>{" "}
            <span class="inline-chip">PDFs</span>{" "}
            <span class="inline-chip">audio</span> and{" "}
            <span class="inline-chip">utilities</span>. Pick options inside
            nested sub-rings and run local tools with SQLite Undo.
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
              <span>
                {hoverInfo()?.subRingTitle
                  ? `Sub-ring · ${hoverInfo()!.subRingTitle}`
                  : "Dropped onto cursor"}
              </span>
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
                  <span class={`cue-thumb ${RING_THUMB_CLASS[categoryId()]}`}>
                    {RING_EXT_BADGE[categoryId()]}
                  </span>
                  <div class="cue-meta">
                    <span class="cue-name">{activeRing().sampleFile}</span>
                    <span class="cue-sub">{contextStatusSub()}</span>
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
                </div>
                <span class="cue-sub" style={{ "margin-top": "6px", display: "block" }}>
                  {activeRing().triggerHint}
                </span>
              </div>
            </div>

            {/* Center real interactive GPU radial wheel */}
            <InteractiveWheel
              uid="hero"
              categoryId={categoryId()}
              style={style()}
              onCategoryChange={setCategoryId}
              onHoverChange={setHoverInfo}
              onActionResult={handleActionResult}
            />

            {/* Right reactive live estimate & SQLite Undo cue cards */}
            <div class="stage-side stage-side-right">
              <div class="floating-cue">
                <div class="cue-top">
                  <span class="cue-label">{liveEstimate().label}</span>
                  <span
                    class={`cue-status ${liveEstimate().badgeTone ?? "green"}`}
                  >
                    {liveEstimate().badge}
                  </span>
                </div>
                <div class="cue-meta">
                  <span class="cue-name">{liveEstimate().headline}</span>
                  <span class="cue-sub">{liveEstimate().sub}</span>
                </div>
                <div class="cue-bar-track">
                  <div
                    class={`cue-bar-fill ${
                      liveEstimate().badgeTone === "green" ? "green" : ""
                    }`}
                    style={{ width: `${liveEstimate().barPercent}%` }}
                  />
                </div>
              </div>

              <div class="floating-cue">
                <div class="cue-top">
                  <span class="cue-label">SQLite Undo</span>
                  <span class={`cue-status ${undoBadge().cls}`}>
                    {undoBadge().text}
                  </span>
                </div>
                <div class="cue-meta">
                  <span class="cue-name">{undoCard().title}</span>
                  <span class="cue-sub">{undoCard().sub}</span>
                </div>
                <Show when={undoCard().canUndo}>
                  <div class="cue-undo-footer">
                    <span class="cue-sub">Logged locally</span>
                    <button
                      type="button"
                      class="cue-undo-btn"
                      onClick={handleCardUndo}
                    >
                      Undo
                    </button>
                  </div>
                </Show>
              </div>
            </div>
          </div>

          {/* Stage bottom dock: ring tabs + dynamic hint + GPU style switcher */}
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
              <Show
                when={hoverInfo()?.subRingTitle}
                fallback={
                  <Show
                    when={subRingSliceNames().length > 0}
                    fallback={
                      <>
                        Click any <strong>{activeRing().name}</strong> slice to
                        run locally with Undo
                      </>
                    }
                  >
                    <>
                      Click{" "}
                      <For each={subRingSliceNames()}>
                        {(name, idx) => (
                          <>
                            <Show when={idx() > 0}>
                              {idx() === subRingSliceNames().length - 1
                                ? subRingSliceNames().length > 2
                                  ? ", or "
                                  : " or "
                                : ", "}
                            </Show>
                            <strong>{name}</strong>
                          </>
                        )}
                      </For>{" "}
                      to open a sub-ring
                    </>
                  </Show>
                }
              >
                {(subTitle) => (
                  <>
                    <strong>{subTitle()}</strong> · Pick a preset or click
                    center hub
                  </>
                )}
              </Show>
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
