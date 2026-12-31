import {
  For,
  Match,
  Show,
  Switch,
  createEffect,
  createMemo,
  createSignal,
} from "solid-js";
import { RINGS, type RingCategoryId } from "../data/rings";
import InteractiveWheel, {
  type WheelActionEvent,
  type WheelHoverInfo,
} from "./InteractiveWheel";

function RingMicroDemos(props: {
  ringId: RingCategoryId;
  hoverInfo: WheelHoverInfo | null;
  lastAction: WheelActionEvent | null;
}) {
  const activeSliceId = () => props.hoverInfo?.slice?.id ?? null;
  const isCardActive = (sliceIds: string[]) => {
    const id = activeSliceId();
    if (id && sliceIds.includes(id)) return true;
    const last = props.lastAction;
    if (last && last.type === "executed" && sliceIds.includes(last.sliceId)) {
      return true;
    }
    return false;
  };

  const liveEst = () =>
    props.hoverInfo?.subOption?.estimate ?? props.hoverInfo?.slice?.estimate;

  return (
    <div class="rings-demos-stack">
      <Switch>
        <Match when={props.ringId === "images"}>
          <div
            class={`mini-demo-card ${
              isCardActive(["img-compress", "img-resize"]) ? "is-active" : ""
            }`}
          >
            <div class="mini-demo-visual">
              <div class="ui-compress-wrap">
                <div class="ui-compress-top">
                  <span class="ui-compress-old">hero_shot.png · 446 KB</span>
                  <span class="ui-compress-new">
                    {activeSliceId() === "img-compress" && liveEst()
                      ? `${liveEst()!.headline.split("→ ")[1] ?? "~142 KB"} (${liveEst()!.badge})`
                      : "~142 KB (-68%)"}
                  </span>
                </div>
                <div class="ui-compress-track">
                  <div
                    class="ui-compress-fill"
                    style={
                      activeSliceId() === "img-compress" && liveEst()
                        ? {
                            animation: "none",
                            width: `${liveEst()!.barPercent}%`,
                            transition:
                              "width 0.35s cubic-bezier(0.22, 1, 0.36, 1)",
                          }
                        : undefined
                    }
                  />
                </div>
              </div>
            </div>
            <div class="mini-demo-copy">
              <h3>Compress with live size estimates</h3>
              <p>
                Hover 60%, 75%, 85%, or 95% inside the sub-ring to preview exact
                byte savings off the UI thread before saving.
              </p>
            </div>
          </div>

          <div
            class={`mini-demo-card ${
              isCardActive(["img-crop", "img-convert"]) ? "is-active" : ""
            }`}
          >
            <div class="mini-demo-visual">
              <div class="ui-morph-row">
                <span class="ui-file-chip">HEIC / AVIF / PNG</span>
                <span class="ui-arrow-flow" aria-hidden="true" />
                <span class="ui-file-chip accent">
                  {activeSliceId() === "img-crop"
                    ? "Crop Studio · 16:9"
                    : activeSliceId() === "img-convert" &&
                        props.hoverInfo?.subOption
                      ? `${props.hoverInfo.subOption.label} · Sibling`
                      : "WebP · Lossy"}
                </span>
              </div>
            </div>
            <div class="mini-demo-copy">
              <h3>Crop Studio &amp; modern formats</h3>
              <p>
                Open the visual Crop Studio to drag handles, or convert PNG,
                JPEG, HEIC, AVIF, and JXL into compact siblings without
                overwriting originals.
              </p>
            </div>
          </div>

          <div
            class={`mini-demo-card ${
              isCardActive(["img-share-safely", "img-remove-bg", "img-qr"])
                ? "is-active"
                : ""
            }`}
          >
            <div class="mini-demo-visual">
              <div class="ui-redact-card">
                <div class="ui-redact-lines">
                  <span>
                    Card <span class="ui-redact-secret">4921 8830 0187 3303</span>
                  </span>
                  <span>
                    GPS <span class="ui-redact-secret">37.7749° N, EXIF stripped</span>
                  </span>
                </div>
                <span class="ui-file-chip green">Safe Copy</span>
              </div>
            </div>
            <div class="mini-demo-copy">
              <h3>Share Safely &amp; local cutouts</h3>
              <p>
                Strip EXIF metadata, blur sensitive regions, or remove photo
                backgrounds offline with optional ONNX packs.
              </p>
            </div>
          </div>
        </Match>

        <Match when={props.ringId === "video"}>
          <div
            class={`mini-demo-card ${
              isCardActive(["vid-compress"]) ? "is-active" : ""
            }`}
          >
            <div class="mini-demo-visual">
              <div class="ui-compress-wrap">
                <div class="ui-compress-top">
                  <span class="ui-compress-old">product_demo.mp4 · 1.2 GB</span>
                  <span class="ui-compress-new">
                    {activeSliceId() === "vid-compress" && liveEst()
                      ? `${liveEst()!.headline.split("→ ")[1] ?? "~212 MB"} (${liveEst()!.badge})`
                      : "CRF 28 · 212 MB"}
                  </span>
                </div>
                <div class="ui-compress-track">
                  <div
                    class="ui-compress-fill"
                    style={
                      activeSliceId() === "vid-compress" && liveEst()
                        ? {
                            animation: "none",
                            width: `${liveEst()!.barPercent}%`,
                            transition:
                              "width 0.35s cubic-bezier(0.22, 1, 0.36, 1)",
                          }
                        : undefined
                    }
                  />
                </div>
              </div>
            </div>
            <div class="mini-demo-copy">
              <h3>H.264 CRF compression presets</h3>
              <p>
                Pick Small, Balanced, High, or Best right in the sub-ring.
                FFmpeg runs locally off the UI thread.
              </p>
            </div>
          </div>

          <div
            class={`mini-demo-card ${
              isCardActive(["vid-trim", "vid-speed"]) ? "is-active" : ""
            }`}
          >
            <div class="mini-demo-visual">
              <div class="ui-trim-bar">
                <div class="ui-trim-track">
                  <div class="ui-trim-window" />
                </div>
                <div class="ui-trim-times">
                  <span>00:00</span>
                  <span>00:15</span>
                  <span>00:30</span>
                  <span>01:00</span>
                </div>
              </div>
            </div>
            <div class="mini-demo-copy">
              <h3>Visual Trim Studio &amp; speed</h3>
              <p>
                Preview frames and drag start/end markers in the built-in Trim
                Studio, or retime footage from 0.5× up to 2.0× locally.
              </p>
            </div>
          </div>

          <div
            class={`mini-demo-card ${
              isCardActive(["vid-transcribe", "vid-gif", "vid-audio"])
                ? "is-active"
                : ""
            }`}
          >
            <div class="mini-demo-visual">
              <div class="ui-morph-row">
                <span class="ui-file-chip">demo.mp4</span>
                <span class="ui-arrow-flow" aria-hidden="true" />
                <span class="ui-file-chip green">
                  {activeSliceId() === "vid-transcribe" &&
                  props.hoverInfo?.subOption
                    ? `TinyASR · ${props.hoverInfo.subOption.label}`
                    : activeSliceId() === "vid-audio" &&
                        props.hoverInfo?.subOption
                      ? `demo.${props.hoverInfo.subOption.id}`
                      : "demo.srt · Offline"}
                </span>
              </div>
            </div>
            <div class="mini-demo-copy">
              <h3>Offline Transcription &amp; two-pass GIFs</h3>
              <p>
                Transcribe speech locally with TinyASR to clipboard,{" "}
                <code>.txt</code>, or <code>.srt</code> subtitles — or export
                palettegen GIFs and audio tracks.
              </p>
            </div>
          </div>
        </Match>

        <Match when={props.ringId === "audio"}>
          <div
            class={`mini-demo-card ${
              isCardActive(["aud-transcribe"]) ? "is-active" : ""
            }`}
          >
            <div class="mini-demo-visual">
              <div class="ui-morph-row">
                <span class="ui-file-chip">podcast_clip.wav</span>
                <span class="ui-arrow-flow" aria-hidden="true" />
                <span class="ui-file-chip green">
                  {activeSliceId() === "aud-transcribe" &&
                  props.hoverInfo?.subOption
                    ? `TinyASR · ${props.hoverInfo.subOption.label}`
                    : "Copy · .txt · .srt"}
                </span>
              </div>
            </div>
            <div class="mini-demo-copy">
              <h3>Offline TinyASR transcription</h3>
              <p>
                Turn voice memos and interviews into clipboard text,{" "}
                <code>.txt</code>, or timecoded <code>.srt</code> subtitles with
                local TinyASR + Silero VAD.
              </p>
            </div>
          </div>

          <div
            class={`mini-demo-card ${
              isCardActive(["aud-convert", "aud-speed"]) ? "is-active" : ""
            }`}
          >
            <div class="mini-demo-visual">
              <div class="ui-eq-bars" aria-hidden="true">
                <span />
                <span />
                <span />
                <span />
                <span />
                <span />
                <span />
              </div>
              <span class="ui-file-chip accent">
                {activeSliceId() === "aud-convert" && props.hoverInfo?.subOption
                  ? `${props.hoverInfo.subOption.label} · ${props.hoverInfo.subOption.estimate?.badge ?? "Ready"}`
                  : activeSliceId() === "aud-speed" &&
                      props.hoverInfo?.subOption
                    ? `${props.hoverInfo.subOption.label} · Pitch-safe`
                    : "MP3 · M4A · WAV · FLAC"}
              </span>
            </div>
            <div class="mini-demo-copy">
              <h3>Transcode &amp; pitch-safe tempo</h3>
              <p>
                Switch between compact M4A voice notes and lossless FLAC stems,
                or retime playback from 0.75× to 2.0× cleanly.
              </p>
            </div>
          </div>

          <div
            class={`mini-demo-card ${
              isCardActive(["aud-trim", "aud-copy"]) ? "is-active" : ""
            }`}
          >
            <div class="mini-demo-visual">
              <div class="ui-trim-bar">
                <div class="ui-trim-track">
                  <div class="ui-trim-window" />
                </div>
                <div class="ui-trim-times">
                  <span>00:00</span>
                  <span>00:15</span>
                  <span>00:30</span>
                </div>
              </div>
            </div>
            <div class="mini-demo-copy">
              <h3>Visual Audio Trim Studio</h3>
              <p>
                Drag start and end markers on a waveform timeline to snip clean
                audio clips without opening a heavy DAW.
              </p>
            </div>
          </div>
        </Match>

        <Match when={props.ringId === "pdf"}>
          <div
            class={`mini-demo-card ${
              isCardActive(["pdf-redact"]) ? "is-active" : ""
            }`}
          >
            <div class="mini-demo-visual">
              <div class="ui-redact-card">
                <div class="ui-redact-lines">
                  <span>
                    Card <span class="ui-redact-secret">4921 8830 0187 3303</span>
                  </span>
                  <span>
                    Email <span class="ui-redact-secret">alex.rivera@acme.io</span>
                  </span>
                </div>
                <span class="ui-file-chip green">Rasterized PDF</span>
              </div>
            </div>
            <div class="mini-demo-copy">
              <h3>PDF Redaction Studio</h3>
              <p>
                Multi-page preview with offline AI PII auto-detect, manual drag
                boxes, Solid/Blur styles, click-to-unredact, and irreversible
                rasterized export.
              </p>
            </div>
          </div>

          <div
            class={`mini-demo-card ${
              isCardActive(["pdf-ocr"]) ? "is-active" : ""
            }`}
          >
            <div class="mini-demo-visual">
              <div class="ui-ocr-box">
                <div class="ui-ocr-beam" aria-hidden="true" />
                <div>Invoice #2041 · Total $4,200.00</div>
                <div>Extracted locally → report_ocr.txt</div>
              </div>
            </div>
            <div class="mini-demo-copy">
              <h3>Offline OCR &amp; text scan</h3>
              <p>
                Pull embedded text immediately or run local ONNX / Tesseract OCR
                on scanned contracts and receipts.
              </p>
            </div>
          </div>

          <div
            class={`mini-demo-card ${
              isCardActive(["pdf-merge", "pdf-split", "pdf-compress", "pdf-images"])
                ? "is-active"
                : ""
            }`}
          >
            <div class="mini-demo-visual">
              <div class="ui-pdf-merge">
                <div class="pdf-stack" aria-hidden="true">
                  <span class="pdf-doc p1">PDF</span>
                  <span class="pdf-doc p2">PDF</span>
                  <span class="pdf-doc p3">PDF</span>
                </div>
                <span class="ui-file-chip accent">Merge · Compress · PNG</span>
              </div>
            </div>
            <div class="mini-demo-copy">
              <h3>Pure-Rust merge, split &amp; compress</h3>
              <p>
                Combine dropped PDFs, stream-compress with lopdf, lock with qpdf
                passwords, or render every page to crisp PNGs.
              </p>
            </div>
          </div>
        </Match>

        <Match when={props.ringId === "files"}>
          <div
            class={`mini-demo-card ${
              isCardActive(["file-move", "file-rename", "file-organize"])
                ? "is-active"
                : ""
            }`}
          >
            <div class="mini-demo-visual">
              <div class="ui-morph-row">
                <span class="ui-file-chip">Moved → ~/Docs</span>
                <span class="ui-file-chip green">Put back · Undo</span>
              </div>
            </div>
            <div class="mini-demo-copy">
              <h3>Move, rename &amp; organize with Undo</h3>
              <p>
                Native folder picker and instant folder sorting by type, every
                step logged to SQLite so Undo puts files right back.
              </p>
            </div>
          </div>

          <div
            class={`mini-demo-card ${
              isCardActive(["file-shelf", "file-zip"]) ? "is-active" : ""
            }`}
          >
            <div class="mini-demo-visual">
              <div class="ui-morph-row">
                <span class="ui-file-chip accent">3 pinned files</span>
                <span class="ui-arrow-flow" aria-hidden="true" />
                <span class="ui-file-chip">Drag out to any app</span>
              </div>
            </div>
            <div class="mini-demo-copy">
              <h3>Floating File Shelf</h3>
              <p>
                Park files on a lightweight floating shelf and drag them out
                into Slack, email, or a browser tab whenever ready.
              </p>
            </div>
          </div>

          <div
            class={`mini-demo-card ${
              isCardActive(["file-copy"]) ? "is-active" : ""
            }`}
          >
            <div class="mini-demo-visual">
              <div class="ui-morph-row">
                <span class="ui-file-chip">code {"{path}"}</span>
                <span class="ui-file-chip accent">rings.toml</span>
              </div>
            </div>
            <div class="mini-demo-copy">
              <h3>Custom shell, app &amp; URL slices</h3>
              <p>
                Bind your own commands with {"{path}"}, {"{dir}"}, {"{stem}"},
                and {"{ext}"} visually in the Slice Editor.
              </p>
            </div>
          </div>
        </Match>

        <Match when={props.ringId === "starter"}>
          <div
            class={`mini-demo-card ${
              isCardActive(["st-dictate"]) ? "is-active" : ""
            }`}
          >
            <div class="mini-demo-visual">
              <div class="ui-morph-row">
                <div class="ui-eq-bars" aria-hidden="true">
                  <span />
                  <span />
                  <span />
                  <span />
                  <span />
                  <span />
                  <span />
                </div>
                <span class="ui-file-chip green">TinyASR · Copied</span>
              </div>
            </div>
            <div class="mini-demo-copy">
              <h3>Live Offline Dictation</h3>
              <p>
                Record from your mic with a smooth gliding waveform pill and
                transcribe speech straight to your clipboard — zero cloud calls.
              </p>
            </div>
          </div>

          <div
            class={`mini-demo-card ${
              isCardActive(["st-clipboard", "st-screenshot", "st-color"])
                ? "is-active"
                : ""
            }`}
          >
            <div class="mini-demo-visual">
              <div class="ui-morph-row">
                <span class="ui-file-chip accent">#0A84FF</span>
                <span class="ui-file-chip">Region · 1280×720</span>
                <span class="ui-file-chip green">History</span>
              </div>
            </div>
            <div class="mini-demo-copy">
              <h3>Clipboard, Screenshot &amp; Color Picker</h3>
              <p>
                Search auto-watched clipboard history, capture screen regions,
                or sample any pixel hex straight to your clipboard.
              </p>
            </div>
          </div>

          <div
            class={`mini-demo-card ${
              isCardActive(["st-settings"]) ? "is-active" : ""
            }`}
          >
            <div class="mini-demo-visual">
              <div class="ui-morph-row">
                <div style={{ display: "flex", gap: "6px", "align-items": "center" }}>
                  <kbd>Super</kbd>
                  <span>+</span>
                  <kbd>R</kbd>
                </div>
                <span class="ui-file-chip green">5 Anchors · Packs</span>
              </div>
            </div>
            <div class="mini-demo-copy">
              <h3>Settings, Slice Editor &amp; AI Packs</h3>
              <p>
                Switch styles and 5 screen anchor positions live, record
                shortcuts with conflict detection, and manage offline AI packs.
              </p>
            </div>
          </div>
        </Match>
      </Switch>
    </div>
  );
}

export default function RingsShowcase() {
  const [selectedId, setSelectedId] = createSignal<RingCategoryId>("images");
  const [hoverInfo, setHoverInfo] = createSignal<WheelHoverInfo | null>(null);
  const [lastAction, setLastAction] = createSignal<WheelActionEvent | null>(
    null,
  );

  const activeRing = createMemo(
    () => RINGS.find((r) => r.id === selectedId()) ?? RINGS[0],
  );

  createEffect(() => {
    void selectedId();
    setHoverInfo(null);
    setLastAction(null);
  });

  return (
    <section id="rings" class="section">
      <div class="container">
        <div class="section-head centered" data-reveal>
          <span class="eyebrow">Context Router</span>
          <h2>
            A ring for every file.
            <br />
            <span class="tone-muted">It knows what you’re holding.</span>
          </h2>
          <p>
            Drop images, videos, audio, PDFs, or folders, or open it empty for
            daily utilities. RuneRing shows only the tools that apply.
          </p>
        </div>

        <div class="rings-tab-bar" data-reveal data-reveal-delay="1">
          <div
            class="segmented-track on-white"
            role="tablist"
            aria-label="Context-aware rings"
          >
            <For each={RINGS}>
              {(ring) => (
                <button
                  type="button"
                  role="tab"
                  id={`rings-tab-${ring.id}`}
                  aria-selected={selectedId() === ring.id}
                  class={`seg-btn ${selectedId() === ring.id ? "active" : ""}`}
                  onClick={() => setSelectedId(ring.id)}
                >
                  {ring.name}
                </button>
              )}
            </For>
          </div>
        </div>

        <div class="rings-bento" data-reveal data-reveal-delay="2">
          {/* Left Tall Interactive Ring Card */}
          <div class="rings-wheel-card">
            <div class="rings-card-top">
              <div class="rings-trigger-pill">
                <kbd>Super</kbd>
                <span>+</span>
                <kbd>R</kbd>
                <span>{activeRing().triggerHint}</span>
              </div>
              <span class="rings-file-badge">
                <span>{activeRing().sampleFile}</span>
                <span class="rings-file-size">{activeRing().sampleSize}</span>
              </span>
            </div>

            <InteractiveWheel
              uid="bento"
              categoryId={selectedId()}
              style="Glass"
              compact
              onCategoryChange={setSelectedId}
              onHoverChange={setHoverInfo}
              onActionResult={setLastAction}
            />

            <p class="rings-card-caption">
              <Show when={lastAction()} fallback={activeRing().tagline}>
                {(act) =>
                  act().type === "undone"
                    ? `Undone · ${activeRing().sampleFile} kept intact.`
                    : act().type === "revealed"
                      ? `Revealed output beside ${activeRing().sampleFile}.`
                      : `${act().message} — logged to SQLite Undo.`
                }
              </Show>
            </p>
          </div>

          {/* Right Animated Micro-UI Stack synced with the ring */}
          <RingMicroDemos
            ringId={selectedId()}
            hoverInfo={hoverInfo()}
            lastAction={lastAction()}
          />
        </div>

        {/* Also in this ring 4-column micro-grid */}
        <div class="also-in-ring" data-reveal data-reveal-delay="3">
          <div class="also-title">Also in the {activeRing().name} ring</div>
          <div class="also-grid">
            <For each={activeRing().alsoInRing}>
              {(tool) => (
                <div class="also-item">
                  <span class="also-name">{tool.name}</span>
                  <span class="also-detail">{tool.detail}</span>
                </div>
              )}
            </For>
          </div>
        </div>
      </div>
    </section>
  );
}
