import { Show, createSignal, onCleanup, onMount } from "solid-js";
import AppIcon from "./components/AppIcon";
import DocsPage from "./components/DocsPage";
import FaqSection from "./components/FaqSection";
import Footer from "./components/Footer";
import HeroSection from "./components/HeroSection";
import HighlightsSection from "./components/HighlightsSection";
import LooksSection from "./components/LooksSection";
import Navbar from "./components/Navbar";
import RingPlayground from "./components/RingPlayground";
import RingsShowcase from "./components/RingsShowcase";
import { detectPlatform, useScrollReveals } from "./utils/reveal";

const RELEASES_URL = "https://github.com/AbdelilahOu/RuneRing/releases/latest";

function LandingPage(props: { onOpenDocs: () => void }) {
  const [copiedInstall, setCopiedInstall] = createSignal(false);
  const os = detectPlatform();

  useScrollReveals();

  const installCmd =
    "git clone https://github.com/AbdelilahOu/RuneRing.git && cd RuneRing && ./install.sh --rebuild";

  const copyInstall = () => {
    navigator.clipboard?.writeText(installCmd);
    setCopiedInstall(true);
    window.setTimeout(() => setCopiedInstall(false), 1800);
  };

  return (
    <>
      <HeroSection onOpenDocs={props.onOpenDocs} />

      {/* 3-Column Editorial Metrics Strip */}
      <section class="metrics-section" aria-label="Key highlights">
        <div class="container">
          <div class="metrics-grid" data-reveal>
            <div class="metric-cell">
              <span class="metric-value">6 Rings</span>
              <span class="metric-desc">
                Images, Video, Audio, PDF, Files, and a Starter ring tailored to
                whatever you hold.
              </span>
            </div>
            <div class="metric-cell">
              <span class="metric-value">0 Uploads</span>
              <span class="metric-desc">
                Every conversion, FFmpeg pipeline, PDF merge, and ONNX cutout
                runs strictly on your machine.
              </span>
            </div>
            <div class="metric-cell">
              <span class="metric-value">100% Native</span>
              <span class="metric-desc">
                Pure Rust + Rune GPU rendering with analytic spring physics,
                zero Electron overhead, and SQLite Undo.
              </span>
            </div>
          </div>
        </div>
      </section>

      <RingsShowcase />
      <HighlightsSection />
      <RingPlayground />
      <LooksSection />

      {/* Private & Native Trust Strip */}
      <section class="section" aria-label="Engineering principles">
        <div class="container">
          <div class="section-head" data-reveal>
            <span class="eyebrow">Engineered for Calm</span>
            <h2>
              Fast by architecture.
              <br />
              <span class="tone-muted">Private by default.</span>
            </h2>
          </div>

          <div class="trust-grid">
            <div class="trust-card" data-reveal>
              <h3>Off-UI-thread worker pool</h3>
              <p>
                Zero file I/O, image decoding, HTTP calls, or subprocess work
                ever touches the render thread — hover stays silky even while
                FFmpeg encodes in the background.
              </p>
            </div>
            <div class="trust-card" data-reveal data-reveal-delay="1">
              <h3>SHA-256 verified self-updater</h3>
              <p>
                Built-in GitHub Releases updater verifies every archive against{" "}
                <code>SHA256SUMS.txt</code>, streams live progress, and performs
                an atomic binary swap.
              </p>
            </div>
            <div class="trust-card" data-reveal data-reveal-delay="2">
              <h3>Declarative rings.toml</h3>
              <p>
                Customize visually inside the Slice Editor or version-control
                your shortcuts, styles, and custom shell commands in a clean
                plain-text config file.
              </p>
            </div>
          </div>
        </div>
      </section>

      {/* Cross-Platform Download Sheet */}
      <section id="download" class="section">
        <div class="container">
          <div class="download-sheet" data-reveal>
            <AppIcon uid="download" size={60} class="download-icon" />
            <h2>
              Ready to replace cluttered menus?
              <br />
              <span class="tone-muted">Free, native, and open source.</span>
            </h2>
            <p class="download-lead">
              Download SHA-256 verified releases for Linux, macOS, and Windows —
              with automatic in-app updates built in.
            </p>

            <div class="platform-grid">
              <a
                href={RELEASES_URL}
                target="_blank"
                rel="noreferrer"
                class={`platform-card ${os === "linux" ? "recommended" : ""}`}
                id="dl-linux"
              >
                <div class="platform-top">
                  <span class="platform-name">Linux (x86_64)</span>
                  <Show when={os === "linux"}>
                    <span class="platform-pill">Your OS</span>
                  </Show>
                </div>
                <span class="platform-sub">
                  Wayland · Hyprland · Omarchy · Arch PKGBUILD
                </span>
                <span class="platform-asset">runering-linux-x86_64.tar.gz</span>
              </a>

              <a
                href={RELEASES_URL}
                target="_blank"
                rel="noreferrer"
                class={`platform-card ${os === "macos" ? "recommended" : ""}`}
                id="dl-macos"
              >
                <div class="platform-top">
                  <span class="platform-name">macOS (Apple Silicon)</span>
                  <Show when={os === "macos"}>
                    <span class="platform-pill">Your OS</span>
                  </Show>
                </div>
                <span class="platform-sub">
                  Native NSGlassEffectView · Drag-Peek
                </span>
                <span class="platform-asset">runering-macos-arm64.zip</span>
              </a>

              <a
                href={RELEASES_URL}
                target="_blank"
                rel="noreferrer"
                class={`platform-card ${os === "windows" ? "recommended" : ""}`}
                id="dl-windows"
              >
                <div class="platform-top">
                  <span class="platform-name">Windows (x64)</span>
                  <Show when={os === "windows"}>
                    <span class="platform-pill">Your OS</span>
                  </Show>
                </div>
                <span class="platform-sub">
                  Desktop Acrylic · Startup Script
                </span>
                <span class="platform-asset">runering-windows-x86_64.zip</span>
              </a>
            </div>

            <div class="install-bar">
              <code>{installCmd}</code>
              <button
                type="button"
                class="copy-pill"
                id="copy-install-btn"
                onClick={copyInstall}
              >
                {copiedInstall() ? "Copied ✓" : "Copy command"}
              </button>
            </div>
          </div>
        </div>
      </section>

      <FaqSection />
    </>
  );
}

function scrollToTarget(hash: string) {
  const id = hash.replace(/^#/, "");
  const target = document.getElementById(id);
  if (!target) return;

  // Reveal all elements inside and above the destination immediately so no blank frames appear
  const targetTop = target.getBoundingClientRect().top + window.scrollY;
  document.querySelectorAll<HTMLElement>("[data-reveal]").forEach((el) => {
    const elTop = el.getBoundingClientRect().top + window.scrollY;
    if (elTop <= targetTop + window.innerHeight) {
      el.classList.add("is-visible");
    }
  });

  target.scrollIntoView({ behavior: "smooth", block: "start" });
}

export default function App() {
  const [route, setRoute] = createSignal<"home" | "docs">(
    window.location.pathname.startsWith("/docs") ? "docs" : "home",
  );
  let lastPathname = window.location.pathname;

  const navigate = (next: "home" | "docs", hash?: string) => {
    const targetPath = next === "docs" ? "/docs" : "/";
    const fullUrl = next === "docs" ? "/docs" : `/${hash ?? ""}`;
    const routeChanged = route() !== next;

    if (window.location.pathname + window.location.hash !== fullUrl) {
      window.history.pushState({}, "", fullUrl);
    }
    lastPathname = targetPath;

    if (routeChanged) {
      setRoute(next);
    }

    if (hash) {
      // Wait one frame if switching views so the landing DOM is mounted
      const runScroll = () => scrollToTarget(hash);
      if (routeChanged) {
        requestAnimationFrame(() => requestAnimationFrame(runScroll));
      } else {
        runScroll();
      }
      return;
    }

    requestAnimationFrame(() => {
      window.scrollTo({ top: 0, behavior: "instant" as ScrollBehavior });
    });
  };

  onMount(() => {
    // Handle initial load with a hash (e.g., /#rings)
    if (route() === "home" && window.location.hash) {
      requestAnimationFrame(() => scrollToTarget(window.location.hash));
    }

    const onPop = () => {
      const nextPath = window.location.pathname;
      const nextRoute: "home" | "docs" = nextPath.startsWith("/docs")
        ? "docs"
        : "home";
      const pathChanged = nextPath !== lastPathname;
      lastPathname = nextPath;

      setRoute(nextRoute);

      if (window.location.hash) {
        requestAnimationFrame(() => scrollToTarget(window.location.hash));
      } else if (pathChanged) {
        window.scrollTo({ top: 0, behavior: "instant" as ScrollBehavior });
      }
    };
    window.addEventListener("popstate", onPop);
    onCleanup(() => window.removeEventListener("popstate", onPop));
  });

  return (
    <div class="app-shell">
      <Navbar route={route()} onNavigate={navigate} />

      <main>
        <Show
          when={route() === "home"}
          fallback={<DocsPage onNavigateHome={() => navigate("home")} />}
        >
          <LandingPage onOpenDocs={() => navigate("docs")} />
        </Show>
      </main>

      <Footer onNavigate={navigate} />
    </div>
  );
}
