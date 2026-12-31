import { For, createSignal } from "solid-js";

function CheckIcon() {
  return (
    <span class="check-circle" aria-hidden="true">
      <svg width="11" height="11" viewBox="0 0 12 12" fill="none">
        <path
          d="M2.2 6.3L4.8 8.9L9.8 3.4"
          stroke="currentColor"
          stroke-width="1.8"
          stroke-linecap="round"
          stroke-linejoin="round"
        />
      </svg>
    </span>
  );
}

const SUBRING_PRESETS = [
  { label: "60%", tag: "Compact", size: "~94 KB", delta: "-79%" },
  { label: "75%", tag: "Balanced", size: "~142 KB", delta: "-68%" },
  { label: "85%", tag: "Crisp", size: "~208 KB", delta: "-53%" },
  { label: "95%", tag: "Archive", size: "~318 KB", delta: "-28%" },
];

export default function HighlightsSection() {
  const [presetIdx, setPresetIdx] = createSignal(1);
  const [shortcutMode, setShortcutMode] = createSignal<"conflict" | "saved">(
    "conflict",
  );
  const [reverted, setReverted] = createSignal(false);

  const activePreset = () => SUBRING_PRESETS[presetIdx()];

  return (
    <section id="highlights" class="section">
      <div class="container">
        <div class="section-head" data-reveal>
          <span class="eyebrow">Highlights</span>
          <h2>
            Built for daily file work.
            <br />
            <span class="tone-muted">Quick, local, and reversible.</span>
          </h2>
          <p>
            Written in Rust on Anomaly’s Rune GPU renderer so every interaction
            stays responsive and nothing leaves your machine.
          </p>
        </div>

        <div class="highlights-list">
          {/* 1. Nested Radial Sub-Rings */}
          <div class="highlight-row" data-reveal>
            <div class="highlight-copy">
              <span class="highlight-badge">Nested Sub-Rings</span>
              <h3>
                Stay inside the wheel.
                <br />
                <span class="tone-muted">Skip the pop-up dialogs.</span>
              </h3>
              <ul class="highlight-bullets">
                <li>
                  <CheckIcon />
                  <span>
                    Clicking Compress, Convert, Resize, Trim, or Speed turns the
                    wheel into that tool’s options.
                  </span>
                </li>
                <li>
                  <CheckIcon />
                  <span>
                    Hovering shows a live off-thread size estimate underneath
                    the ring. Click or press <kbd>1</kbd>–<kbd>5</kbd> to run.
                  </span>
                </li>
                <li>
                  <CheckIcon />
                  <span>
                    Press <kbd>Esc</kbd> or click the center hub to step back
                    one level at a time.
                  </span>
                </li>
              </ul>
              <div class="workflow-trail">
                <span>Click Compress</span>
                <span class="trail-sep">›</span>
                <span class="trail-pill">Hover 75%</span>
                <span class="trail-sep">›</span>
                <span>Saved -68%</span>
              </div>
            </div>

            <div class="highlight-visual">
              <div class="settings-sheet-head">
                <span>Compress Sub-Ring · hero_shot.png (446 KB)</span>
                <span>Click a preset</span>
              </div>
              <div class="subring-demo-grid">
                <For each={SUBRING_PRESETS}>
                  {(preset, i) => (
                    <button
                      type="button"
                      class={`subring-opt-btn ${presetIdx() === i() ? "active" : ""}`}
                      onClick={() => setPresetIdx(i())}
                    >
                      <span class="subring-opt-val">{preset.label}</span>
                      <span class="subring-opt-sub">{preset.tag}</span>
                    </button>
                  )}
                </For>
              </div>
              <div class="subring-preview-bar">
                <span>
                  {activePreset().label} · {activePreset().size} (
                  {activePreset().delta})
                </span>
                <span style={{ color: "#30d158", "font-weight": 600 }}>
                  Ready
                </span>
              </div>
              <div class="ui-compress-track">
                <div
                  class="ui-compress-fill"
                  style={{
                    animation: "none",
                    transition: "width 0.35s cubic-bezier(0.22, 1, 0.36, 1)",
                    width:
                      presetIdx() === 0
                        ? "21%"
                        : presetIdx() === 1
                          ? "32%"
                          : presetIdx() === 2
                            ? "47%"
                            : "72%",
                  }}
                />
              </div>
            </div>
          </div>

          {/* 2. Keycap Shortcut Recorder & Live Conflict Guard */}
          <div class="highlight-row reverse" data-reveal>
            <div class="highlight-copy">
              <span class="highlight-badge neutral">Shortcut Recorder</span>
              <h3>
                Press your keys.
                <br />
                <span class="tone-muted">Never break a binding.</span>
              </h3>
              <ul class="highlight-bullets">
                <li>
                  <CheckIcon />
                  <span>
                    Record your global summon shortcut directly inside Ring
                    Settings using live keycaps.
                  </span>
                </li>
                <li>
                  <CheckIcon />
                  <span>
                    On Hyprland &amp; Omarchy, RuneRing checks{" "}
                    <code>hyprctl binds -j</code> first and refuses taken
                    combinations automatically.
                  </span>
                </li>
                <li>
                  <CheckIcon />
                  <span>
                    When free, it updates <code>~/.config/hypr/bindings.lua</code>{" "}
                    and reloads Hyprland with zero manual editing.
                  </span>
                </li>
              </ul>
              <div class="workflow-trail">
                <span>Ring Settings</span>
                <span class="trail-sep">›</span>
                <kbd>Super</kbd>
                <span>+</span>
                <kbd>R</kbd>
                <span class="trail-sep">›</span>
                <span class="trail-pill">hyprctl reload</span>
              </div>
            </div>

            <div class="highlight-visual">
              <div class="settings-sheet">
                <div class="settings-sheet-head">
                  <span>Ring Settings · SHORTCUT</span>
                  <div class="segmented-track on-white">
                    <button
                      type="button"
                      class={`seg-btn ${shortcutMode() === "conflict" ? "active" : ""}`}
                      onClick={() => setShortcutMode("conflict")}
                    >
                      Taken Key
                    </button>
                    <button
                      type="button"
                      class={`seg-btn ${shortcutMode() === "saved" ? "active" : ""}`}
                      onClick={() => setShortcutMode("saved")}
                    >
                      Free Key
                    </button>
                  </div>
                </div>

                <div
                  class={`shortcut-row ${shortcutMode() === "conflict" ? "conflict" : "ok"}`}
                >
                  <div style={{ display: "flex", gap: "6px", "align-items": "center" }}>
                    <kbd>{shortcutMode() === "conflict" ? "Alt" : "Super"}</kbd>
                    <span>+</span>
                    <kbd>{shortcutMode() === "conflict" ? "Space" : "R"}</kbd>
                  </div>
                  <span
                    class={`shortcut-status-tag ${shortcutMode() === "conflict" ? "err" : "good"}`}
                  >
                    {shortcutMode() === "conflict"
                      ? "Conflict: Toggle dictation"
                      : "Saved & reloaded ✓"}
                  </span>
                </div>

                <div class="shortcut-row">
                  <span style={{ "font-size": "13px", color: "var(--muted)" }}>
                    {shortcutMode() === "conflict"
                      ? "Previous shortcut kept safely intact."
                      : "Updated ~/.config/hypr/bindings.lua"}
                  </span>
                  <span
                    style={{
                      "font-family": "var(--mono)",
                      "font-size": "11.5px",
                      color: "var(--ink)",
                    }}
                  >
                    hyprctl binds -j
                  </span>
                </div>
              </div>
            </div>
          </div>

          {/* 3. Offline Local AI, Speech & Redaction */}
          <div class="highlight-row" data-reveal>
            <div class="highlight-copy">
              <span class="highlight-badge green">Offline Local AI</span>
              <h3>
                Speech, cutouts, OCR &amp; redaction.
                <br />
                <span class="tone-muted">All processed locally.</span>
              </h3>
              <ul class="highlight-bullets">
                <li>
                  <CheckIcon />
                  <span>
                    Dictate live from the Starter Ring or transcribe Audio &amp;
                    Video to clipboard, <code>.txt</code>, or <code>.srt</code>{" "}
                    using local <strong>TinyASR</strong> and{" "}
                    <strong>Silero VAD</strong>.
                  </span>
                </li>
                <li>
                  <CheckIcon />
                  <span>
                    PDF Redaction Studio and Share Safely auto-detect sensitive
                    PII, strip EXIF/GPS metadata, and burn out redacted regions
                    offline.
                  </span>
                </li>
                <li>
                  <CheckIcon />
                  <span>
                    Optional packs for Background Removal, OCR, Share Safely,
                    and TinyASR download on demand with no cloud API keys.
                  </span>
                </li>
              </ul>
              <div class="workflow-trail">
                <span>Drop PDF or audio</span>
                <span class="trail-sep">›</span>
                <kbd>Super</kbd>
                <span>+</span>
                <kbd>R</kbd>
                <span class="trail-sep">›</span>
                <span class="trail-pill">Redact / Transcribe</span>
              </div>
            </div>

            <div class="highlight-visual">
              <div class="chat-redact-card">
                <div class="chat-bubble">
                  Cabin address is{" "}
                  <span class="ui-redact-secret">24 Elm Street, Portland</span>{" "}
                  — call me on{" "}
                  <span class="ui-redact-secret">+1 415 555 0132</span>
                </div>
                <div class="chat-bubble out">
                  Sure, use card{" "}
                  <span class="ui-redact-secret">4921 8830 0187 3303</span>
                </div>
                <div class="onnx-pack-bar">
                  <div class="onnx-pack-head">
                    <span>Local Packs · TinyASR, OCR &amp; Cutout</span>
                    <span style={{ color: "var(--green)" }}>100% Local</span>
                  </div>
                  <div class="onnx-track">
                    <div class="onnx-fill" />
                  </div>
                </div>
              </div>
            </div>
          </div>

          {/* 4. Non-Destructive SQLite Undo & Floating File Shelf */}
          <div class="highlight-row reverse" data-reveal>
            <div class="highlight-copy">
              <span class="highlight-badge amber">SQLite Undo &amp; Shelf</span>
              <h3>
                Every action reversible.
                <br />
                <span class="tone-muted">Pin files anywhere.</span>
              </h3>
              <ul class="highlight-bullets">
                <li>
                  <CheckIcon />
                  <span>
                    File I/O and subprocesses run on background workers while
                    active jobs show a loading arc inside the ring.
                  </span>
                </li>
                <li>
                  <CheckIcon />
                  <span>
                    Every move, organize, or export writes collision-safe
                    outputs backed by a local SQLite Undo log.
                  </span>
                </li>
                <li>
                  <CheckIcon />
                  <span>
                    Pin files to the floating File Shelf and drag them straight
                    out into any window or browser tab.
                  </span>
                </li>
              </ul>
              <div class="workflow-trail">
                <span>Organize folder</span>
                <span class="trail-sep">›</span>
                <span class="trail-pill">SQLite Log</span>
                <span class="trail-sep">›</span>
                <span>1-Click Undo</span>
              </div>
            </div>

            <div class="highlight-visual">
              <div class="shelf-card">
                <div class="settings-sheet-head">
                  <span>Floating File Shelf · SQLite Undo</span>
                  <span>Try clicking Undo</span>
                </div>
                <div
                  class={`shelf-file-item ${reverted() ? "reverted" : ""}`}
                >
                  <div class="shelf-file-info">
                    <div class="shelf-file-name">
                      quarterly_report_compressed.pdf
                    </div>
                    <div style={{ "font-size": "12px", color: "var(--muted)" }}>
                      {reverted()
                        ? "Removed sibling · Original untouched"
                        : "Saved beside source (-62%) · Pinned to Shelf"}
                    </div>
                  </div>
                  <span class="ui-file-chip accent">
                    {reverted() ? "Reverted" : "1.8 MB"}
                  </span>
                </div>

                <div class="undo-action-bar">
                  <span>
                    {reverted()
                      ? "Reverted cleanly via SQLite Undo"
                      : "Action logged · Collision-safe sibling"}
                  </span>
                  <button
                    type="button"
                    class="undo-toggle-btn"
                    id="highlight-undo-toggle"
                    onClick={() => setReverted((v) => !v)}
                  >
                    {reverted() ? "Run Again" : "Undo"}
                  </button>
                </div>
              </div>
            </div>
          </div>
        </div>
      </div>
    </section>
  );
}
