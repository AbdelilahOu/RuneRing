import { For, Show, createSignal, onCleanup, onMount } from "solid-js";
import DocsPage from "./components/DocsPage";
import InteractiveWheel from "./components/InteractiveWheel";
import { RINGS, type RingCategoryId } from "./data/rings";

const GITHUB_URL = "https://github.com/AbdelilahOu/RuneRing";
const RELEASES_URL = "https://github.com/AbdelilahOu/RuneRing/releases/latest";

const FEATURES = [
  {
    tag: "Sub-Rings",
    title: "Zero action dialogs.",
    body: "Click Compress, Convert, Resize, Trim, or Speed and the wheel itself morphs into its options. Hover for a live preview caption underneath the ring, then click to run immediately.",
  },
  {
    tag: "Context Router",
    title: "6 tailored rings on drop.",
    body: "Drop images, video, audio, PDFs, or mixed folders and RuneRing automatically routes to the matching toolset — or summon empty for Clipboard History, Screenshot, and Color Picker.",
  },
  {
    tag: "Navigation",
    title: "Stepped back navigation.",
    body: "Press Escape, Backspace, or click the center hub to step cleanly backward: Panel → Sub-Ring → Context Ring → Starter Ring → Hide.",
  },
  {
    tag: "Shortcuts",
    title: "Keycap recorder with conflict checks.",
    body: "Record global shortcuts by pressing keys directly in Settings. On Hyprland and Omarchy, RuneRing checks live bindings to refuse taken keys and reloads bindings.lua automatically.",
  },
  {
    tag: "Local AI",
    title: "Offline AI tools & ONNX packs.",
    body: "Remove backgrounds, strip EXIF and redact sensitive regions with Share Safely, or run offline OCR on scanned PDFs — with streaming download progress for optional ONNX packs.",
  },
  {
    tag: "Safety",
    title: "Non-destructive with SQLite Undo.",
    body: "Zero file I/O or subprocess calls on the UI thread. Every action writes collision-safe sibling outputs and logs an Undo entry so one click reverts any change.",
  },
];

export default function App() {
  const [route, setRoute] = createSignal<"home" | "docs">(
    window.location.pathname.startsWith("/docs") ? "docs" : "home",
  );
  const [showcaseRing, setShowcaseRing] = createSignal<RingCategoryId>("images");
  const [copiedInstall, setCopiedInstall] = createSignal(false);

  const navigate = (next: "home" | "docs") => {
    const path = next === "docs" ? "/docs" : "/";
    if (window.location.pathname !== path) {
      window.history.pushState({}, "", path);
    }
    setRoute(next);
    window.scrollTo({ top: 0, behavior: "smooth" });
  };

  onMount(() => {
    const onPop = () => {
      setRoute(window.location.pathname.startsWith("/docs") ? "docs" : "home");
    };
    window.addEventListener("popstate", onPop);
    onCleanup(() => window.removeEventListener("popstate", onPop));
  });

  const activeShowcase = () =>
    RINGS.find((r) => r.id === showcaseRing()) ?? RINGS[0];

  const installCmd =
    "git clone https://github.com/AbdelilahOu/RuneRing.git && cd RuneRing && ./install.sh --rebuild";

  const copyInstall = () => {
    navigator.clipboard?.writeText(installCmd);
    setCopiedInstall(true);
    window.setTimeout(() => setCopiedInstall(false), 1800);
  };

  return (
    <div class="app-shell">
      {/* Sticky Glass Header */}
      <header class="navbar">
        <div class="nav-inner">
          <a
            href="/"
            class="brand"
            onClick={(e) => {
              e.preventDefault();
              navigate("home");
            }}
          >
            <img
              src="/runering.svg"
              width="28"
              height="28"
              alt="RuneRing"
              class="brand-icon"
            />
            <span class="brand-name">RuneRing</span>
            <span class="brand-badge">v0.2</span>
          </a>

          <nav class="nav-links" aria-label="Primary">
            <Show when={route() === "home"}>
              <a href="#features">Features</a>
              <a href="#rings">6 Rings</a>
              <a href="#download">Download</a>
            </Show>
            <a
              href="/docs"
              class={route() === "docs" ? "active" : ""}
              onClick={(e) => {
                e.preventDefault();
                navigate("docs");
              }}
            >
              Docs
            </a>
            <a href={GITHUB_URL} target="_blank" rel="noreferrer">
              GitHub
            </a>
          </nav>

          <div class="nav-cta">
            <a
              href={RELEASES_URL}
              target="_blank"
              rel="noreferrer"
              class="btn-primary btn-sm"
            >
              Download
            </a>
          </div>
        </div>
      </header>

      <main>
        <Show
          when={route() === "home"}
          fallback={<DocsPage onNavigateHome={() => navigate("home")} />}
        >
          {/* Hero Section */}
          <section class="hero">
            <div class="hero-grid">
              <div class="hero-copy">
                <div class="hero-eyebrow">
                  <span class="eyebrow-dot" />
                  <span>Native Rust + Rune GPU Overlay</span>
                </div>
                <h1 class="hero-title">
                  Drop. Hover.
                  <br />
                  <span class="hero-accent">Done.</span>
                </h1>
                <p class="hero-sub">
                  A fast, native, GPU-rendered radial file &amp; action menu for{" "}
                  <strong>Linux (Wayland/Hyprland)</strong>,{" "}
                  <strong>macOS</strong>, and <strong>Windows</strong>. Summon a
                  circular wheel under your cursor, pick options in nested
                  sub-rings, and run offline tools with SQLite Undo.
                </p>

                <div class="hero-actions">
                  <a
                    href={RELEASES_URL}
                    target="_blank"
                    rel="noreferrer"
                    class="btn-primary"
                  >
                    Download for Free
                  </a>
                  <button
                    type="button"
                    class="btn-secondary"
                    onClick={() => navigate("docs")}
                  >
                    Read Documentation
                  </button>
                </div>

                <div class="hero-meta">
                  <div class="meta-item">
                    <kbd>Super</kbd>
                    <span>+</span>
                    <kbd>R</kbd>
                    <span class="meta-label">Instant summon</span>
                  </div>
                  <div class="meta-sep" />
                  <div class="meta-item">
                    <span class="meta-label">100% Offline · MIT / Apache-2.0</span>
                  </div>
                </div>
              </div>

              <div class="hero-demo">
                <InteractiveWheel />
              </div>
            </div>
          </section>

          {/* Bento Features Grid */}
          <section id="features" class="section">
            <div class="section-head">
              <span class="eyebrow">Engineered for Speed</span>
              <h2>Everything happens inside the ring.</h2>
              <p>
                No web converters, no Electron bloat, and no modal dialogs
                interrupting your flow. Built in pure Rust on Anomaly's Rune GPU
                renderer.
              </p>
            </div>

            <div class="bento-grid">
              <For each={FEATURES}>
                {(feat) => (
                  <div class="bento-card">
                    <span class="card-tag">{feat.tag}</span>
                    <h3>{feat.title}</h3>
                    <p>{feat.body}</p>
                  </div>
                )}
              </For>
            </div>
          </section>

          {/* 6 Context-Aware Rings Showcase */}
          <section id="rings" class="section">
            <div class="section-head">
              <span class="eyebrow">Context-Aware Tooling</span>
              <h2>Six specialized rings, zero uploads.</h2>
              <p>
                RuneRing inspects the files you drop or summon and presents only
                the actions that apply.
              </p>
            </div>

            <div class="showcase-card">
              <div class="showcase-tabs" role="tablist">
                <For each={RINGS}>
                  {(ring) => (
                    <button
                      type="button"
                      role="tab"
                      aria-selected={showcaseRing() === ring.id}
                      class={`showcase-tab ${showcaseRing() === ring.id ? "active" : ""}`}
                      onClick={() => setShowcaseRing(ring.id)}
                    >
                      <span>{ring.name}</span>
                      <span class="tab-count">{ring.slices.length}</span>
                    </button>
                  )}
                </For>
              </div>

              <div class="showcase-body">
                <div class="showcase-intro">
                  <h3>{activeShowcase().name} Ring</h3>
                  <p>{activeShowcase().tagline}</p>
                </div>
                <div class="tool-grid">
                  <For each={activeShowcase().slices}>
                    {(slice) => (
                      <div class="tool-item">
                        <div class="tool-item-top">
                          <span class="tool-name">{slice.label}</span>
                          <Show when={slice.subRing}>
                            <span class="subring-badge">Sub-Ring</span>
                          </Show>
                        </div>
                        <p class="tool-desc">{slice.description}</p>
                      </div>
                    )}
                  </For>
                </div>
              </div>
            </div>
          </section>

          {/* Cross-Platform Download Section */}
          <section id="download" class="section">
            <div class="download-card">
              <div class="download-head">
                <img
                  src="/runering.svg"
                  width="56"
                  height="56"
                  alt="RuneRing"
                  class="download-icon"
                />
                <h2>Ready to replace cluttered menus?</h2>
                <p>
                  Verified SHA-256 releases for Linux, macOS, and Windows — with
                  automatic in-app updates built in.
                </p>
              </div>

              <div class="platform-grid">
                <a
                  href={RELEASES_URL}
                  target="_blank"
                  rel="noreferrer"
                  class="platform-tile"
                >
                  <span class="platform-name">Linux (x86_64)</span>
                  <span class="platform-sub">
                    Wayland · Hyprland · Omarchy · Arch PKGBUILD
                  </span>
                  <span class="platform-asset">runering-linux-x86_64.tar.gz</span>
                </a>
                <a
                  href={RELEASES_URL}
                  target="_blank"
                  rel="noreferrer"
                  class="platform-tile"
                >
                  <span class="platform-name">macOS (Apple Silicon)</span>
                  <span class="platform-sub">
                    Native NSGlassEffectView · Drag-Peek
                  </span>
                  <span class="platform-asset">runering-macos-arm64.zip</span>
                </a>
                <a
                  href={RELEASES_URL}
                  target="_blank"
                  rel="noreferrer"
                  class="platform-tile"
                >
                  <span class="platform-name">Windows (x64)</span>
                  <span class="platform-sub">
                    Desktop Acrylic · Startup Script
                  </span>
                  <span class="platform-asset">runering-windows-x86_64.zip</span>
                </a>
              </div>

              <div class="install-oneliner">
                <code>{installCmd}</code>
                <button type="button" class="copy-btn" onClick={copyInstall}>
                  {copiedInstall() ? "Copied" : "Copy"}
                </button>
              </div>
            </div>
          </section>
        </Show>
      </main>

      <footer class="footer">
        <div class="footer-inner">
          <div class="footer-brand">
            <img src="/runering.svg" width="20" height="20" alt="RuneRing" />
            <span>RuneRing</span>
            <span class="footer-sep">·</span>
            <span class="footer-muted">Built in Rust with Rune</span>
          </div>
          <div class="footer-links">
            <a
              href="/docs"
              onClick={(e) => {
                e.preventDefault();
                navigate("docs");
              }}
            >
              Documentation
            </a>
            <a href={RELEASES_URL} target="_blank" rel="noreferrer">
              Releases
            </a>
            <a href={GITHUB_URL} target="_blank" rel="noreferrer">
              GitHub
            </a>
          </div>
        </div>
      </footer>
    </div>
  );
}
