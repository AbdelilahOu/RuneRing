import { For, Match, Show, Switch, createMemo, createSignal } from "solid-js";

type StudioTabId = "pdf" | "crop" | "trim" | "speech";

const STUDIO_TABS: Array<{ id: StudioTabId; label: string }> = [
  { id: "pdf", label: "PDF Redact" },
  { id: "crop", label: "Crop Studio" },
  { id: "trim", label: "Trim Studio" },
  { id: "speech", label: "Dictation & AI" },
];

const CROP_PRESETS = [
  { id: "16:9", label: "16:9", dims: "1920 × 1080", inset: "14% 8%" },
  { id: "4:3", label: "4:3", dims: "1440 × 1080", inset: "10% 18%" },
  { id: "1:1", label: "1:1", dims: "1080 × 1080", inset: "10% 27%" },
  { id: "free", label: "Free", dims: "1620 × 940", inset: "18% 14%" },
] as const;

const WAVE_BARS = [
  24, 42, 68, 52, 88, 74, 38, 92, 64, 46, 82, 96, 58, 40, 76, 86, 50, 34, 70,
  60, 44, 78, 54, 32,
];

function PdfRedactStudioDemo() {
  const [style, setStyle] = createSignal<"solid" | "blur">("solid");
  const [redactedIds, setRedactedIds] = createSignal<string[]>([
    "name",
    "card",
    "email",
    "ssn",
  ]);
  const [history, setHistory] = createSignal<string[][]>([]);
  const [exported, setExported] = createSignal(false);

  const isRedacted = (id: string) => redactedIds().includes(id);

  const toggleRegion = (id: string) => {
    setExported(false);
    setHistory((h) => [...h.slice(-8), redactedIds()]);
    setRedactedIds((prev) =>
      prev.includes(id) ? prev.filter((x) => x !== id) : [...prev, id],
    );
  };

  const handleAutoDetect = () => {
    setExported(false);
    setHistory((h) => [...h.slice(-8), redactedIds()]);
    setRedactedIds(["name", "card", "email", "ssn"]);
  };

  const handleUndo = () => {
    const h = history();
    if (h.length === 0) return;
    const prev = h[h.length - 1];
    setHistory(h.slice(0, -1));
    setRedactedIds(prev);
    setExported(false);
  };

  return (
    <div class="studio-bento">
      <div class="studio-window">
        <div class="studio-chrome">
          <div class="studio-chrome-left">
            <span class="studio-dot" />
            <span>PDF Redaction Studio</span>
            <span class="studio-file-chip">quarterly_report.pdf · P1/4</span>
          </div>
          <div class="studio-chrome-tools">
            <button
              type="button"
              class={`studio-tool-btn ${style() === "solid" ? "active" : ""}`}
              onClick={() => setStyle("solid")}
            >
              Solid
            </button>
            <button
              type="button"
              class={`studio-tool-btn ${style() === "blur" ? "active" : ""}`}
              onClick={() => setStyle("blur")}
            >
              Blur
            </button>
            <button
              type="button"
              class="studio-tool-btn accent"
              onClick={handleAutoDetect}
            >
              AI PII Scan
            </button>
            <button
              type="button"
              class="studio-tool-btn"
              disabled={history().length === 0}
              onClick={handleUndo}
            >
              Undo
            </button>
          </div>
        </div>

        <div class="studio-pdf-canvas">
          <div class="studio-pdf-sheet">
            <div class="studio-pdf-header">
              <span class="studio-pdf-title">CONSULTING AGREEMENT · #2041</span>
              <span class="studio-pdf-meta">Click any highlighted PII to toggle</span>
            </div>

            <div class="studio-pdf-lines">
              <p>
                Prepared for{" "}
                <button
                  type="button"
                  class={`pii-box ${isRedacted("name") ? `redacted ${style()}` : "exposed"}`}
                  onClick={() => toggleRegion("name")}
                >
                  <span>Alex Rivera</span>
                </button>{" "}
                at Acme Systems LLC.
              </p>
              <p>
                Billing card{" "}
                <button
                  type="button"
                  class={`pii-box ${isRedacted("card") ? `redacted ${style()}` : "exposed"}`}
                  onClick={() => toggleRegion("card")}
                >
                  <span>4921 8830 0187 3303</span>
                </button>{" "}
                · Tax ID{" "}
                <button
                  type="button"
                  class={`pii-box ${isRedacted("ssn") ? `redacted ${style()}` : "exposed"}`}
                  onClick={() => toggleRegion("ssn")}
                >
                  <span>419-00-4821</span>
                </button>
              </p>
              <p>
                Send signed receipt to{" "}
                <button
                  type="button"
                  class={`pii-box ${isRedacted("email") ? `redacted ${style()}` : "exposed"}`}
                  onClick={() => toggleRegion("email")}
                >
                  <span>alex.rivera@acme.io</span>
                </button>{" "}
                within 14 days.
              </p>
            </div>
          </div>
        </div>

        <div class="studio-footer">
          <span class="studio-status-text">
            <Show
              when={exported()}
              fallback={
                <>
                  <strong>{redactedIds().length}</strong> PII regions marked ·
                  Rasterized export burns out underlying text
                </>
              }
            >
              <span class="studio-saved-badge">
                ✓ Saved quarterly_report_redacted.pdf ({redactedIds().length}{" "}
                burned)
              </span>
            </Show>
          </span>
          <button
            type="button"
            class="studio-export-btn"
            onClick={() => setExported(true)}
          >
            Export Rasterized PDF
          </button>
        </div>
      </div>

      <div class="studio-copy-panel">
        <span class="highlight-badge green">PDF Redaction Studio</span>
        <h3>
          Hide sensitive data.
          <br />
          <span class="tone-muted">Burned out for real.</span>
        </h3>
        <p>
          Open multi-page PDF previews straight from the wheel. Offline AI
          detects emails, cards, and IDs automatically, or drag custom boxes
          yourself — then click any region to un-redact or re-redact before
          export.
        </p>
        <ul class="studio-points">
          <li>Offline AI PII auto-detect + manual drag-to-redact boxes</li>
          <li>
            Switch between <strong>Solid</strong> ink bars and{" "}
            <strong>Blur</strong>, with <kbd>Ctrl+Z</kbd> undo
          </li>
          <li>
            Irreversible rasterized PDF export — original file kept safe with
            SQLite Undo
          </li>
        </ul>
      </div>
    </div>
  );
}

function ImageCropStudioDemo() {
  const [presetIdx, setPresetIdx] = createSignal(0);
  const [exported, setExported] = createSignal(false);

  const preset = () => CROP_PRESETS[presetIdx()];

  return (
    <div class="studio-bento">
      <div class="studio-window">
        <div class="studio-chrome">
          <div class="studio-chrome-left">
            <span class="studio-dot" />
            <span>Image Crop Studio</span>
            <span class="studio-file-chip">hero_shot.png</span>
          </div>
          <div class="studio-chrome-tools">
            <For each={CROP_PRESETS}>
              {(p, i) => (
                <button
                  type="button"
                  class={`studio-tool-btn ${presetIdx() === i() ? "active" : ""}`}
                  onClick={() => {
                    setPresetIdx(i());
                    setExported(false);
                  }}
                >
                  {p.label}
                </button>
              )}
            </For>
          </div>
        </div>

        <div class="studio-crop-canvas">
          <div class="studio-crop-backdrop" aria-hidden="true">
            <div class="crop-sun" />
            <div class="crop-hill hill-1" />
            <div class="crop-hill hill-2" />
          </div>
          <div
            class="studio-crop-frame"
            style={{ inset: preset().inset }}
          >
            <span class="crop-grid-v v1" />
            <span class="crop-grid-v v2" />
            <span class="crop-grid-h h1" />
            <span class="crop-grid-h h2" />
            <span class="crop-handle tl" />
            <span class="crop-handle tr" />
            <span class="crop-handle bl" />
            <span class="crop-handle br" />
            <span class="crop-dims-pill">{preset().dims}</span>
          </div>
        </div>

        <div class="studio-footer">
          <span class="studio-status-text">
            <Show
              when={exported()}
              fallback={
                <>
                  Aspect <strong>{preset().label}</strong> · Output{" "}
                  <code>{preset().dims}</code> (HEIC / AVIF / PNG / JXL)
                </>
              }
            >
              <span class="studio-saved-badge">
                ✓ Saved hero_shot_cropped.png ({preset().dims})
              </span>
            </Show>
          </span>
          <button
            type="button"
            class="studio-export-btn"
            onClick={() => setExported(true)}
          >
            Export Crop
          </button>
        </div>
      </div>

      <div class="studio-copy-panel">
        <span class="highlight-badge">Image Crop Studio</span>
        <h3>
          Frame clean crops.
          <br />
          <span class="tone-muted">Skip the heavy editor.</span>
        </h3>
        <p>
          Drop a PNG, JPEG, WebP, HEIC, AVIF, or JXL onto the wheel and launch
          the visual Crop Studio. Drag handles over the live image preview and
          export a crisp sibling file in one click.
        </p>
        <ul class="studio-points">
          <li>Interactive corner handles with rule-of-thirds guides</li>
          <li>Supports modern formats: HEIC/HEIF, AVIF, and JPEG XL</li>
          <li>Collision-safe sibling export backed by SQLite Undo</li>
        </ul>
      </div>
    </div>
  );
}

function TrimStudioDemo() {
  const [mediaMode, setMediaMode] = createSignal<"video" | "audio">("video");
  const [startSec, setStartSec] = createSignal(8);
  const [endSec, setEndSec] = createSignal(36);
  const [exported, setExported] = createSignal(false);

  const totalSec = 60;
  const fmt = (s: number) => `00:${String(s).padStart(2, "0")}`;
  const duration = createMemo(() => Math.max(2, endSec() - startSec()));
  const leftPct = () => (startSec() / totalSec) * 100;
  const widthPct = () => (duration() / totalSec) * 100;

  return (
    <div class="studio-bento">
      <div class="studio-window">
        <div class="studio-chrome">
          <div class="studio-chrome-left">
            <span class="studio-dot" />
            <span>
              {mediaMode() === "video"
                ? "Video Trim Studio"
                : "Audio Trim Studio"}
            </span>
            <span class="studio-file-chip">
              {mediaMode() === "video" ? "product_demo.mp4" : "podcast_clip.wav"}
            </span>
          </div>
          <div class="studio-chrome-tools">
            <button
              type="button"
              class={`studio-tool-btn ${mediaMode() === "video" ? "active" : ""}`}
              onClick={() => {
                setMediaMode("video");
                setExported(false);
              }}
            >
              Video
            </button>
            <button
              type="button"
              class={`studio-tool-btn ${mediaMode() === "audio" ? "active" : ""}`}
              onClick={() => {
                setMediaMode("audio");
                setExported(false);
              }}
            >
              Audio
            </button>
          </div>
        </div>

        <div class="studio-trim-canvas">
          <div class="studio-trim-preview">
            <Show
              when={mediaMode() === "video"}
              fallback={
                <div class="studio-audio-wave" aria-hidden="true">
                  <For each={WAVE_BARS}>
                    {(h, idx) => {
                      const pct = (idx() / WAVE_BARS.length) * 100;
                      const inRange = () =>
                        pct >= leftPct() && pct <= leftPct() + widthPct();
                      return (
                        <span
                          class={`studio-wave-bar ${inRange() ? "in-range" : ""}`}
                          style={{ height: `${h}%` }}
                        />
                      );
                    }}
                  </For>
                </div>
              }
            >
              <div class="studio-filmstrip" aria-hidden="true">
                <For each={[0, 1, 2, 3, 4, 5]}>
                  {(f) => (
                    <div class={`film-frame f${f}`}>
                      <span>00:{String(f * 10).padStart(2, "0")}</span>
                    </div>
                  )}
                </For>
              </div>
            </Show>

            <div
              class="studio-trim-selection"
              style={{
                left: `${leftPct()}%`,
                width: `${widthPct()}%`,
              }}
            >
              <span class="trim-knob left" />
              <span class="trim-knob right" />
            </div>
          </div>

          <div class="studio-trim-sliders">
            <label class="trim-slider-field">
              <span>In: {fmt(startSec())}</span>
              <input
                type="range"
                min="0"
                max="52"
                value={startSec()}
                onInput={(e) => {
                  const v = Number(e.currentTarget.value);
                  setStartSec(Math.min(v, endSec() - 4));
                  setExported(false);
                }}
              />
            </label>
            <label class="trim-slider-field">
              <span>Out: {fmt(endSec())}</span>
              <input
                type="range"
                min="6"
                max="60"
                value={endSec()}
                onInput={(e) => {
                  const v = Number(e.currentTarget.value);
                  setEndSec(Math.max(v, startSec() + 4));
                  setExported(false);
                }}
              />
            </label>
          </div>
        </div>

        <div class="studio-footer">
          <span class="studio-status-text">
            <Show
              when={exported()}
              fallback={
                <>
                  Clip <strong>{duration()}s</strong> ({fmt(startSec())} →{" "}
                  {fmt(endSec())}) · Local FFmpeg
                </>
              }
            >
              <span class="studio-saved-badge">
                ✓ Saved{" "}
                {mediaMode() === "video"
                  ? "product_demo_trim.mp4"
                  : "podcast_clip_trim.wav"}{" "}
                ({duration()}s)
              </span>
            </Show>
          </span>
          <button
            type="button"
            class="studio-export-btn"
            onClick={() => setExported(true)}
          >
            Export Trim
          </button>
        </div>
      </div>

      <div class="studio-copy-panel">
        <span class="highlight-badge amber">Video &amp; Audio Trim Studios</span>
        <h3>
          Slide handles.
          <br />
          <span class="tone-muted">Cut clips in seconds.</span>
        </h3>
        <p>
          Preview video frames or audio waveforms inside a compact timeline
          studio. Drag start and end markers to isolate the exact segment you
          need without waiting for a full NLE to boot.
        </p>
        <ul class="studio-points">
          <li>Frame-strip previews for video &amp; waveform view for audio</li>
          <li>Draggable start &amp; end markers with live duration readout</li>
          <li>Off-thread FFmpeg export with collision-safe sibling output</li>
        </ul>
      </div>
    </div>
  );
}

function SpeechDictationStudioDemo() {
  const [recording, setRecording] = createSignal(true);
  const [format, setFormat] = createSignal<"copy" | "txt" | "srt">("srt");

  return (
    <div class="studio-bento">
      <div class="studio-window">
        <div class="studio-chrome">
          <div class="studio-chrome-left">
            <span class="studio-dot" />
            <span>Offline Speech · TinyASR + Silero VAD</span>
          </div>
          <div class="studio-chrome-tools">
            <button
              type="button"
              class={`studio-tool-btn ${format() === "copy" ? "active" : ""}`}
              onClick={() => setFormat("copy")}
            >
              Copy
            </button>
            <button
              type="button"
              class={`studio-tool-btn ${format() === "txt" ? "active" : ""}`}
              onClick={() => setFormat("txt")}
            >
              .txt
            </button>
            <button
              type="button"
              class={`studio-tool-btn ${format() === "srt" ? "active" : ""}`}
              onClick={() => setFormat("srt")}
            >
              .srt
            </button>
          </div>
        </div>

        <div class="studio-speech-canvas">
          {/* WhatsApp/Hex-inspired smooth gliding audio waveform pill */}
          <div class="dictation-pill-stage">
            <div
              class={`dictation-pill ${recording() ? "is-live" : "is-stopped"}`}
            >
              <span class="dictation-rec-dot" aria-hidden="true" />
              <div class="dictation-gliding-bars" aria-hidden="true">
                <For each={[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13]}>
                  {(i) => (
                    <span
                      style={{
                        "animation-delay": `${(i * 0.08).toFixed(2)}s`,
                      }}
                    />
                  )}
                </For>
              </div>
              <span class="dictation-timer">
                {recording() ? "0:04" : "Copied ✓"}
              </span>
              <button
                type="button"
                class="dictation-toggle-btn"
                onClick={() => setRecording((v) => !v)}
              >
                {recording() ? "Stop" : "Dictate"}
              </button>
            </div>
          </div>

          <div class="transcript-output-box">
            <div class="transcript-output-head">
              <span>
                {format() === "copy"
                  ? "Clipboard Output"
                  : format() === "txt"
                    ? "podcast_clip.txt"
                    : "product_demo.srt"}
              </span>
              <span class="transcript-local-tag">100% Local · Zero Cloud</span>
            </div>
            <pre class="transcript-pre">
              {format() === "srt"
                ? `1\n00:00:00,400 --> 00:00:03,120\nDrop any video or voice memo onto the ring.\n\n2\n00:00:03,240 --> 00:00:06,050\nTinyASR transcribes locally with zero uploads.`
                : `Drop any video or voice memo onto the ring. TinyASR transcribes locally with zero uploads — ready to paste or save as subtitles.`}
            </pre>
          </div>
        </div>

        <div class="studio-footer">
          <span class="studio-status-text">
            Pure-Rust <strong>TinyASR</strong> (<code>en-ru-uk</code>) +{" "}
            <strong>Silero VAD</strong>
          </span>
          <span class="studio-saved-badge">No API keys · Offline</span>
        </div>
      </div>

      <div class="studio-copy-panel">
        <span class="highlight-badge green">Offline Speech &amp; Dictation</span>
        <h3>
          Speak or transcribe.
          <br />
          <span class="tone-muted">Not a byte leaves disk.</span>
        </h3>
        <p>
          Trigger <strong>Dictate</strong> from the Starter Ring to record with
          a smooth gliding waveform pill and copy speech straight to your
          clipboard — or run <strong>Transcribe</strong> on any Audio or Video
          file to export Copy, <code>.txt</code>, or <code>.srt</code>{" "}
          subtitles.
        </p>
        <ul class="studio-points">
          <li>Gliding waveform pill for live microphone dictation</li>
          <li>
            Audio &amp; Video file transcription to <strong>Clipboard</strong>,{" "}
            <code>.txt</code>, or <code>.srt</code>
          </li>
          <li>
            Powered by local <strong>Telegram TinyASR</strong> &amp;{" "}
            <strong>Silero VAD</strong>
          </li>
        </ul>
      </div>
    </div>
  );
}

export default function StudiosSection() {
  const [activeTab, setActiveTab] = createSignal<StudioTabId>("pdf");

  return (
    <section id="studios" class="section studios-section">
      <div class="container">
        <div class="section-head centered" data-reveal>
          <span class="eyebrow">New in v0.4 · Mini Visual Studios</span>
          <h2>
            Visual studios inside the overlay.
            <br />
            <span class="tone-muted">Crop, trim, redact &amp; dictate.</span>
          </h2>
          <p>
            When a single click isn’t enough, RuneRing opens a focused mini
            studio right on your desktop — with live previews, AI PII detection,
            and offline speech transcription.
          </p>
        </div>

        <div class="rings-tab-bar" data-reveal data-reveal-delay="1">
          <div
            class="segmented-track on-white studio-tabs"
            role="tablist"
            aria-label="Built-in Mini Studios"
          >
            <For each={STUDIO_TABS}>
              {(tab) => (
                <button
                  type="button"
                  role="tab"
                  id={`studio-tab-${tab.id}`}
                  aria-selected={activeTab() === tab.id}
                  class={`seg-btn ${activeTab() === tab.id ? "active" : ""}`}
                  onClick={() => setActiveTab(tab.id)}
                >
                  {tab.label}
                </button>
              )}
            </For>
          </div>
        </div>

        <div data-reveal data-reveal-delay="2">
          <Switch>
            <Match when={activeTab() === "pdf"}>
              <PdfRedactStudioDemo />
            </Match>
            <Match when={activeTab() === "crop"}>
              <ImageCropStudioDemo />
            </Match>
            <Match when={activeTab() === "trim"}>
              <TrimStudioDemo />
            </Match>
            <Match when={activeTab() === "speech"}>
              <SpeechDictationStudioDemo />
            </Match>
          </Switch>
        </div>
      </div>
    </section>
  );
}
