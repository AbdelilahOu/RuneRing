import AppIcon from "./AppIcon";

const GITHUB_URL = "https://github.com/AbdelilahOu/RuneRing";
const RELEASES_URL = "https://github.com/AbdelilahOu/RuneRing/releases/latest";

export default function Footer(props: {
  onNavigate: (next: "home" | "docs", hash?: string) => void;
}) {
  const jump = (hash: string) => (e: MouseEvent) => {
    e.preventDefault();
    props.onNavigate("home", hash);
  };

  return (
    <footer class="site-footer">
      <div class="container">
        <div class="footer-grid">
          <div class="footer-brand-col">
            <a
              href="/"
              class="footer-brand-row"
              onClick={(e) => {
                e.preventDefault();
                props.onNavigate("home");
              }}
            >
              <AppIcon uid="footer" size={26} class="brand-icon" />
              <span>RuneRing</span>
            </a>
            <p>
              A native, GPU-rendered radial file &amp; action menu built in Rust
              with Anomaly’s Rune framework.
            </p>
            <span class="footer-license-pill">MIT / Apache-2.0 · 100% Offline</span>
          </div>

          <div class="footer-col">
            <h4>Product</h4>
            <ul>
              <li>
                <a href="/#rings" onClick={jump("#rings")}>
                  Six Context Rings
                </a>
              </li>
              <li>
                <a href="/#studios" onClick={jump("#studios")}>
                  Mini Visual Studios
                </a>
              </li>
              <li>
                <a href="/#highlights" onClick={jump("#highlights")}>
                  Highlights
                </a>
              </li>
              <li>
                <a href="/#playground" onClick={jump("#playground")}>
                  Interactive Playground
                </a>
              </li>
              <li>
                <a href="/#looks" onClick={jump("#looks")}>
                  Styles &amp; Materials
                </a>
              </li>
            </ul>
          </div>

          <div class="footer-col">
            <h4>Platforms</h4>
            <ul>
              <li>
                <a href="/#download" onClick={jump("#download")}>
                  Linux · Wayland &amp; Hyprland
                </a>
              </li>
              <li>
                <a href="/#download" onClick={jump("#download")}>
                  macOS · Apple Silicon
                </a>
              </li>
              <li>
                <a href="/#download" onClick={jump("#download")}>
                  Windows · x64 Acrylic
                </a>
              </li>
              <li>
                <a href={RELEASES_URL} target="_blank" rel="noreferrer">
                  SHA-256 Verified Releases
                </a>
              </li>
            </ul>
          </div>

          <div class="footer-col">
            <h4>Resources</h4>
            <ul>
              <li>
                <a
                  href="/docs"
                  onClick={(e) => {
                    e.preventDefault();
                    props.onNavigate("docs");
                  }}
                >
                  Documentation
                </a>
              </li>
              <li>
                <a href={GITHUB_URL} target="_blank" rel="noreferrer">
                  GitHub Repository
                </a>
              </li>
              <li>
                <a href={`${GITHUB_URL}/issues`} target="_blank" rel="noreferrer">
                  Issues &amp; Roadmap
                </a>
              </li>
              <li>
                <a href="/#faq" onClick={jump("#faq")}>
                  FAQ
                </a>
              </li>
            </ul>
          </div>
        </div>

        <div class="footer-bottom-meta">
          <span>RuneRing · Inspired by Luma Ring, built in Rust with Rune.</span>
          <span>Offline · No telemetry · SQLite Undo</span>
        </div>
      </div>

      <div class="footer-wordmark-wrap" aria-hidden="true">
        <span class="footer-wordmark">RuneRing</span>
      </div>
    </footer>
  );
}
