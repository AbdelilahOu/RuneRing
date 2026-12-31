import { createSignal, onCleanup, onMount } from "solid-js";
import AppIcon from "./AppIcon";

const GITHUB_URL = "https://github.com/AbdelilahOu/RuneRing";
const RELEASES_URL = "https://github.com/AbdelilahOu/RuneRing/releases/latest";

function GitHubIcon() {
  return (
    <svg
      width="15"
      height="15"
      viewBox="0 0 24 24"
      fill="currentColor"
      aria-hidden="true"
    >
      <path d="M12 2C6.477 2 2 6.484 2 12.017c0 4.425 2.865 8.18 6.839 9.504.5.092.682-.217.682-.483 0-.237-.008-.868-.013-1.703-2.782.605-3.369-1.343-3.369-1.343-.454-1.158-1.11-1.466-1.11-1.466-.908-.62.069-.608.069-.608 1.003.07 1.53 1.032 1.53 1.032.892 1.53 2.341 1.088 2.91.832.092-.647.35-1.088.636-1.338-2.22-.253-4.555-1.113-4.555-4.951 0-1.093.39-1.988 1.029-2.688-.103-.253-.446-1.272.098-2.65 0 0 .84-.27 2.75 1.026A9.564 9.564 0 0112 6.844c.85.004 1.705.115 2.504.337 1.909-1.296 2.747-1.027 2.747-1.027.546 1.379.202 2.398.1 2.651.64.7 1.028 1.595 1.028 2.688 0 3.848-2.339 4.695-4.566 4.943.359.309.678.92.678 1.855 0 1.338-.012 2.419-.012 2.747 0 .268.18.58.688.482A10.019 10.019 0 0022 12.017C22 6.484 17.522 2 12 2z" />
    </svg>
  );
}

function StarIcon() {
  return (
    <svg
      width="12"
      height="12"
      viewBox="0 0 24 24"
      fill="currentColor"
      class="nav-star-icon"
      aria-hidden="true"
    >
      <path d="M12 2.6l2.92 5.91 6.53.95-4.72 4.6 1.11 6.5L12 17.49l-5.84 3.07 1.11-6.5-4.72-4.6 6.53-.95L12 2.6z" />
    </svg>
  );
}

export default function Navbar(props: {
  route: "home" | "docs";
  onNavigate: (next: "home" | "docs", hash?: string) => void;
}) {
  const [scrolled, setScrolled] = createSignal(false);

  onMount(() => {
    const onScroll = () => {
      setScrolled(window.scrollY > 36);
    };
    onScroll();
    window.addEventListener("scroll", onScroll, { passive: true });
    onCleanup(() => window.removeEventListener("scroll", onScroll));
  });

  const jumpToSection = (hash: string) => (e: MouseEvent) => {
    e.preventDefault();
    props.onNavigate("home", hash);
  };

  return (
    <div class={`nav-wrap ${scrolled() ? "scrolled" : ""}`}>
      <header class="navbar" id="site-navbar">
        <div class="nav-inner">
          <a
            href="/"
            class="brand"
            id="nav-brand"
            onClick={(e) => {
              e.preventDefault();
              props.onNavigate("home");
            }}
          >
            <AppIcon uid="nav" size={28} class="brand-icon" />
            <span class="brand-name">RuneRing</span>
            <span class="brand-version">v0.4</span>
          </a>

          <nav class="nav-links" aria-label="Primary navigation">
            <a href="/#rings" id="nav-rings" onClick={jumpToSection("#rings")}>
              Rings
            </a>
            <a
              href="/#studios"
              id="nav-studios"
              onClick={jumpToSection("#studios")}
            >
              Studios
            </a>
            <a
              href="/#highlights"
              id="nav-highlights"
              onClick={jumpToSection("#highlights")}
            >
              Highlights
            </a>
            <a
              href="/#playground"
              id="nav-try"
              onClick={jumpToSection("#playground")}
            >
              Try It
            </a>
            <a href="/#looks" id="nav-looks" onClick={jumpToSection("#looks")}>
              Looks
            </a>
            <a
              href="/docs"
              id="nav-docs"
              class={props.route === "docs" ? "active" : ""}
              onClick={(e) => {
                e.preventDefault();
                props.onNavigate("docs");
              }}
            >
              Docs
            </a>
          </nav>

          <div class="nav-actions">
            <a
              href={GITHUB_URL}
              target="_blank"
              rel="noreferrer"
              class="nav-github-btn"
              id="nav-github"
            >
              <GitHubIcon />
              <span>Star on GitHub</span>
              <StarIcon />
            </a>

            <a
              href={RELEASES_URL}
              target="_blank"
              rel="noreferrer"
              class="nav-cta-btn"
              id="nav-download"
            >
              Download
            </a>
          </div>
        </div>
      </header>
    </div>
  );
}
