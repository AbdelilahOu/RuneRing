import { For, createSignal, onCleanup, onMount } from "solid-js";

const DOC_SECTIONS = [
  { id: "install", label: "Installation" },
  { id: "navigation", label: "Radial Navigation" },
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
          <span class="eyebrow">Documentation</span>
          <h1>RuneRing Manual</h1>
          <p class="docs-lead">
            Everything you need to install, bind, customize, and extend RuneRing
            across Linux (Wayland/Hyprland/Omarchy), macOS, and Windows.
          </p>
        </header>

        <section id="install" class="docs-section">
          <h2>Installation</h2>
          <p>
            Download prebuilt binaries from{" "}
            <a
              href="https://github.com/AbdelilahOu/RuneRing/releases/latest"
              target="_blank"
              rel="noreferrer"
            >
              GitHub Releases
            </a>{" "}
            (Linux <code>.tar.gz</code>, macOS <code>RuneRing.app.zip</code>,
            Windows <code>.zip</code>) and verify with <code>SHA256SUMS.txt</code>,
            or build from source with the included installer:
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
            <code>runering.service</code>).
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
              <code>Convert</code>, <code>Resize</code>, <code>Trim</code>,{" "}
              <code>Speed</code>, or <code>Audio</code> transitions the ring
              into its options. Hover for a live preview underneath the wheel;
              click (or press <kbd>1</kbd>–<kbd>5</kbd>) to execute immediately.
            </li>
            <li>
              <strong>Stepped Back Navigation:</strong> Pressing <kbd>Esc</kbd>,{" "}
              <kbd>Backspace</kbd>, or clicking the center hub steps back one
              level at a time:{" "}
              <code>Panel → Sub-Ring → Context Ring → Starter Ring → Hide</code>.
            </li>
            <li>
              <strong>Quick Style Cycling:</strong> Press <kbd>S</kbd> to cycle
              styles (<code>Ring</code>, <code>Glass</code>, <code>Mono</code>)
              and <kbd>M</kbd> to cycle materials (<code>Clear</code>,{" "}
              <code>Frosted</code>, <code>Solid</code>).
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
            Add custom shell slices visually via <strong>Slice Editor</strong>{" "}
            or directly in <code>rings.toml</code> using <code>{"{path}"}</code>,{" "}
            <code>{"{dir}"}</code>, <code>{"{stem}"}</code>, and{" "}
            <code>{"{ext}"}</code> placeholders:
          </p>
          <CodeBlock
            label="rings.toml"
            code={`auto_check_updates = true
summon_shortcut = "super+r"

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
            All tools run 100% offline with zero uploads. Optional ONNX packs
            (<strong>Background Removal</strong>,{" "}
            <strong>PDF &amp; Image OCR</strong>, and{" "}
            <strong>Share Safely</strong>) can be downloaded on demand in{" "}
            <strong>Ring Settings → Local AI Packs</strong> with live streaming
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
