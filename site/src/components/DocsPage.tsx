import { For, createSignal, onCleanup, onMount } from "solid-js";

const DOC_SECTIONS = [
  { id: "install", label: "Installation" },
  { id: "navigation", label: "Radial Navigation" },
  { id: "studios-doc", label: "Mini Visual Studios" },
  { id: "speech", label: "Dictation & Speech" },
  { id: "hyprland", label: "Hyprland & Omarchy" },
  { id: "config", label: "rings.toml Reference" },
  { id: "cli", label: "CLI & Launch Modes" },
  { id: "ai-updates", label: "Local AI & Auto-Updater" },
] as const;

function CodeBlock(props: { code: string; label?: string }) {
  const [copied, setCopied] = createSignal(false);

  const copy = () => {
    navigator.clipboard?.writeText(props.code);
    setCopied(true);
    window.setTimeout(() => setCopied(false), 1800);
  };

  return (
    <div class="code-block">
      <div class="code-block-header">
        <span class="code-label">{props.label ?? "shell"}</span>
        <button type="button" class="copy-pill" onClick={copy}>
          {copied() ? "Copied" : "Copy"}
        </button>
      </div>
      <pre>
        <code>{props.code}</code>
      </pre>
    </div>
  );
}

export default function DocsPage(props: { onNavigateHome: () => void }) {
  const [activeId, setActiveId] = createSignal<string>("install");

  const jumpToDocSection = (id: string) => (e: MouseEvent) => {
    e.preventDefault();
    setActiveId(id);
    window.history.replaceState({}, "", `/docs#${id}`);
    const el = document.getElementById(id);
    if (el) {
      el.scrollIntoView({ behavior: "smooth", block: "start" });
    }
  };

  onMount(() => {
    if (window.location.hash) {
      const initial = window.location.hash.replace(/^#/, "");
      const el = document.getElementById(initial);
      if (el) {
        setActiveId(initial);
        requestAnimationFrame(() =>
          el.scrollIntoView({ behavior: "smooth", block: "start" }),
        );
      }
    }

    if (typeof IntersectionObserver === "undefined") return;
    const observer = new IntersectionObserver(
      (entries) => {
        for (const entry of entries) {
          if (entry.isIntersecting && entry.target.id) {
            setActiveId(entry.target.id);
          }
        }
      },
      { rootMargin: "-15% 0px -65% 0px", threshold: 0.01 },
    );

    DOC_SECTIONS.forEach(({ id }) => {
      const el = document.getElementById(id);
      if (el) observer.observe(el);
    });

    onCleanup(() => observer.disconnect());
  });

  return (
    <div class="docs-shell">
      <aside class="docs-sidebar" aria-label="Documentation navigation">
        <div class="docs-sidebar-title">Documentation</div>
        <nav class="docs-nav">
          <For each={DOC_SECTIONS}>
            {(sec) => (
              <a
                href={`#${sec.id}`}
                id={`docs-nav-${sec.id}`}
                class={activeId() === sec.id ? "active" : ""}
                onClick={jumpToDocSection(sec.id)}
              >
                {sec.label}
              </a>
            )}
          </For>
        </nav>
        <button
          type="button"
          class="btn-paper docs-back-btn"
          onClick={props.onNavigateHome}
        >
          ← Back to Overview
        </button>
      </aside>

      <article class="docs-content">
        <header class="docs-header">
          <span class="eyebrow">Documentation · v0.4</span>
          <h1>RuneRing Manual</h1>
          <p class="docs-lead">
            Everything you need to install, bind, customize, and use RuneRing’s
            context rings, built-in Mini Visual Studios, and offline TinyASR
            speech tools across Linux, macOS, and Windows.
          </p>
        </header>

        <section id="install" class="docs-section">
          <h2>Installation</h2>
          <p>
            Download the native installer for your OS from{" "}
            <a
              href="https://github.com/AbdelilahOu/RuneRing/releases/latest"
              target="_blank"
              rel="noreferrer"
            >
              GitHub Releases
            </a>{" "}
            (Windows <code>Setup .exe</code>, macOS drag-to-Applications{" "}
            <code>.dmg</code>, or Linux <code>.AppImage</code> /{" "}
            <code>.deb</code> / <code>.rpm</code>), verified with{" "}
            <code>SHA256SUMS.txt</code>. Double-clicking RuneRing opens the
            ring immediately with no arguments needed. To uninstall, use{" "}
            <strong>Windows Settings → Apps</strong>, drag{" "}
            <code>RuneRing.app</code> to Trash on macOS, run{" "}
            <code>sudo apt remove runering</code>, or delete the{" "}
            <code>.AppImage</code>. You can also build from source:
          </p>
          <CodeBlock
            label="bash"
            code={`git clone https://github.com/AbdelilahOu/RuneRing.git
cd RuneRing
./install.sh --rebuild`}
          />
          <p>
            On Linux, <code>install.sh</code> installs the binary to{" "}
            <code>~/.local/bin/runering-app</code>, installs the app icon and
            FreeDesktop launcher entry, and configures the{" "}
            <code>systemd --user</code> background daemon (
            <code>runering.service</code>). Optional sidecars detected
            automatically on <code>PATH</code> include <code>ffmpeg</code>,{" "}
            <code>pdftoppm</code> (<code>poppler</code>), <code>qpdf</code>,{" "}
            <code>tesseract</code>, and <code>magick</code> /{" "}
            <code>heif-convert</code> / <code>sips</code> for HEIC, AVIF &amp;
            JXL decoding.
          </p>
        </section>

        <section id="navigation" class="docs-section">
          <h2>Radial Navigation &amp; Sub-Rings</h2>
          <p>
            RuneRing keeps every file action inside the wheel so you never fight
            pop-up dialogs:
          </p>
          <ul class="docs-list">
            <li>
              <strong>Nested Sub-Rings:</strong> Clicking <code>Compress</code>,{" "}
              <code>Convert</code>, <code>Resize</code>, <code>Speed</code>,{" "}
              <code>Audio</code>, or <code>Transcribe</code> transitions the
              ring into its options. Hover for a live preview underneath the
              wheel; click (or press <kbd>1</kbd>–<kbd>5</kbd>) to execute
              immediately.
            </li>
            <li>
              <strong>Stepped Back Navigation:</strong> Pressing <kbd>Esc</kbd>,{" "}
              <kbd>Backspace</kbd>, or clicking the center hub steps back one
              level at a time:{" "}
              <code>Studio / Panel → Sub-Ring → Context Ring → Starter Ring → Hide</code>.
            </li>
            <li>
              <strong>Quick Style Cycling:</strong> Press <kbd>S</kbd> to cycle
              styles (<code>Ring</code>, <code>Glass</code>, <code>Mono</code>)
              and <kbd>M</kbd> to cycle materials (<code>Clear</code>,{" "}
              <code>Frosted</code>, <code>Solid</code>).
            </li>
          </ul>
        </section>

        <section id="studios-doc" class="docs-section">
          <h2>Built-in Mini Visual Studios</h2>
          <p>
            For tasks that need direct visual control, RuneRing opens a compact
            GPU-rendered studio overlay with fractional-DPI centering and
            non-destructive sibling exports backed by SQLite Undo:
          </p>
          <ul class="docs-list">
            <li>
              <strong>Image Crop Studio:</strong> Open from the{" "}
              <code>Images</code> ring (supports PNG, JPEG, WebP, GIF, BMP,
              TIFF, plus <strong>HEIC/HEIF</strong>, <strong>AVIF</strong>, and{" "}
              <strong>JXL</strong>). Drag the crop region on a live preview and
              export a collision-safe sibling image.
            </li>
            <li>
              <strong>Video &amp; Audio Trim Studios:</strong> Open from the{" "}
              <code>Video</code> or <code>Audio</code> rings. Preview video
              frames or audio waveforms, drag start and end markers on the
              timeline, and export the trimmed clip via local{" "}
              <code>ffmpeg</code>.
            </li>
            <li>
              <strong>PDF Redaction Studio:</strong> Open from the{" "}
              <code>PDF</code> ring (requires <code>pdftoppm</code> for page
              previews). It includes multi-page navigation, offline{" "}
              <strong>AI PII detection</strong>, manual drag-to-redact boxes,
              click-to-unredact/re-redact, <code>Solid</code> or{" "}
              <code>Blur</code> styles, <kbd>Ctrl+Z</kbd> undo, and{" "}
              <strong>irreversible rasterized PDF export</strong> so hidden
              text is removed from the exported file.
            </li>
          </ul>
        </section>

        <section id="speech" class="docs-section">
          <h2>Offline Speech Transcription &amp; Live Dictation</h2>
          <p>
            Runs locally on vendored pure-Rust <strong>Telegram TinyASR</strong>{" "}
            (<code>en-ru-uk</code>) and <strong>Silero VAD</strong>, with no
            cloud calls or API keys:
          </p>
          <ul class="docs-list">
            <li>
              <strong>Live Dictation (Starter Ring → Dictate):</strong> Opens a
              gliding audio waveform pill, records from your microphone, and
              transcribes speech to your system clipboard when you stop.
            </li>
            <li>
              <strong>File Transcription (Video &amp; Audio → Transcribe):</strong>{" "}
              Opens a nested sub-ring with three export targets:{" "}
              <code>Copy</code> (clipboard), <code>.txt</code> (plain text), and{" "}
              <code>.srt</code> (timecoded subtitles).
            </li>
          </ul>
        </section>

        <section id="hyprland" class="docs-section">
          <h2>Hyprland &amp; Omarchy Setup</h2>
          <p>
            Open <strong>Ring Settings → SHORTCUT</strong> and click the keycap
            recorder to bind a shortcut live. On Omarchy, RuneRing checks{" "}
            <code>hyprctl binds -j</code> for conflicts first. If another
            action already uses that key (for example{" "}
            <code>Alt + Space → Toggle dictation</code>), it refuses the change
            and keeps your previous shortcut. If the key is free, it updates{" "}
            <code>~/.config/hypr/bindings.lua</code> and runs{" "}
            <code>hyprctl reload</code> automatically.
          </p>
          <CodeBlock
            label="~/.config/hypr/bindings.lua (Omarchy)"
            code={`-- RuneRing radial launcher
o.bind("SUPER + R", "RuneRing", "/home/$USER/.local/bin/runering-app --summon")`}
          />
          <CodeBlock
            label="~/.config/hypr/hyprland.conf (Plain Hyprland)"
            code={`bindd = SUPER, R, RuneRing, exec, runering-app --summon

# Native Dual Kawase blur behind RuneRing's glass overlay
layerrule = blur, runering
layerrule = ignorealpha 0.12, runering`}
          />
        </section>

        <section id="config" class="docs-section">
          <h2>Configuration (rings.toml)</h2>
          <p>RuneRing stores its declarative config at:</p>
          <ul class="docs-list">
            <li>
              <strong>Linux:</strong>{" "}
              <code>~/.config/runering/rings.toml</code>
            </li>
            <li>
              <strong>macOS:</strong>{" "}
              <code>~/Library/Application Support/RuneRing/rings.toml</code>
            </li>
            <li>
              <strong>Windows:</strong>{" "}
              <code>%APPDATA%\RuneRing\rings.toml</code>
            </li>
          </ul>
          <p>
            Configure screen anchor position (<code>Center</code>,{" "}
            <code>TopLeft</code>, <code>TopRight</code>, <code>BottomLeft</code>
            , <code>BottomRight</code>) and add custom shell slices visually via{" "}
            <strong>Slice Editor</strong> or directly in <code>rings.toml</code>{" "}
            using <code>{"{path}"}</code>, <code>{"{dir}"}</code>,{" "}
            <code>{"{stem}"}</code>, and <code>{"{ext}"}</code> placeholders:
          </p>
          <CodeBlock
            label="rings.toml"
            code={`auto_check_updates = true
summon_shortcut = "super+r"
position = "Center"

[look]
style = "Glass"
material = "Frosted"
accent = "White"

[[rings]]
category = "Files"
name = "Files"

[[rings.slices]]
id = "open-code"
label = "Open in Code"
icon = "terminal"
[rings.slices.kind]
ShellCommand = { cmd = "code", args = ["{path}"] }`}
          />
        </section>

        <section id="cli" class="docs-section">
          <h2>CLI &amp; Launch Modes</h2>
          <CodeBlock
            label="bash"
            code={`# Open immediately (summons running daemon or cold-starts one)
runering-app

# Summon with one or more files (auto-routes to Images / Video / Audio / PDF / Files)
runering-app --summon photo.png

# Start hidden in the system tray (used by systemd / login autostart)
runering-app --daemon`}
          />
        </section>

        <section id="ai-updates" class="docs-section">
          <h2>Local AI Packs &amp; Verified Auto-Updater</h2>
          <p>
            All tools run offline with no uploads. Optional local packs (
            <strong>Background Removal</strong>,{" "}
            <strong>PDF &amp; Image OCR</strong>, <strong>Share Safely</strong>,
            and <strong>TinyASR Speech + Silero VAD</strong>) download on demand
            in <strong>Ring Settings → Local AI Packs</strong> with live
            progress bars.
          </p>
          <p>
            The built-in updater checks GitHub Releases, verifies every archive
            against <code>SHA256SUMS.txt</code>, shows live download progress,
            and atomically swaps the binary (or opens the release page when
            managed by a system package manager).
          </p>
        </section>
      </article>
    </div>
  );
}
