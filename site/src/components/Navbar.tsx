import { Show, createSignal, onCleanup, onMount } from "solid-js";
import AppIcon from "./AppIcon";

const GITHUB_URL = "https://github.com/AbdelilahOu/RuneRing";
const RELEASES_URL = "https://github.com/AbdelilahOu/RuneRing/releases/latest";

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
            <span class="brand-version">v0.2</span>
          </a>

          <nav class="nav-links" aria-label="Primary navigation">
            <Show when={props.route === "home"}>
              <a href="#rings">Rings</a>
              <a href="#highlights">Highlights</a>
              <a href="#playground">Try It</a>
              <a href="#looks">Looks</a>
              <a href="#download">Download</a>
            </Show>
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
            <a href={GITHUB_URL} target="_blank" rel="noreferrer">
              GitHub
            </a>
          </nav>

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
      </header>
    </div>
  );
}
