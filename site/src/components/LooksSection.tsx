import { For, createSignal } from "solid-js";
import type { WheelMaterial, WheelStyle } from "../data/rings";

const ACCENTS = [
  { id: "blue", name: "Blue", hex: "#0A84FF" },
  { id: "ice", name: "Ice", hex: "#7DD3FC" },
  { id: "white", name: "White", hex: "#F5F5F7" },
  { id: "emerald", name: "Mint", hex: "#30D158" },
] as const;

export default function LooksSection() {
  const [style, setStyle] = createSignal<WheelStyle>("Glass");
  const [material, setMaterial] = createSignal<WheelMaterial>("Frosted");
  const [accentIdx, setAccentIdx] = createSignal(0);

  const activeAccent = () => ACCENTS[accentIdx()];

  return (
    <section id="looks" class="section">
      <div class="container">
        <div class="section-head centered" data-reveal>
          <span class="eyebrow">Make It Yours</span>
          <h2>
            Native GPU glass.
            <br />
            <span class="tone-muted">Tuned to your desktop.</span>
          </h2>
          <p>
            Powered by native OS compositor blur — Dual Kawase on Wayland,
            SystemMaterial Glass on macOS, and Desktop Acrylic on Windows. Press{" "}
            <kbd>S</kbd> or <kbd>M</kbd> to cycle styles live.
          </p>
        </div>

        <div class="looks-grid">
          {/* Card 1: 3 GPU Styles */}
          <div class="look-card" data-reveal>
            <div class="look-stage">
              <div class={`look-ring-sample style-${style().toLowerCase()}`}>
                <div
                  class="look-ring-wedge"
                  style={{
                    background:
                      style() === "Mono"
                        ? "conic-gradient(from -45deg, rgba(255,255,255,0.28) 0deg 90deg, transparent 90deg 360deg)"
                        : "conic-gradient(from -45deg, rgba(10,132,255,0.88) 0deg 90deg, transparent 90deg 360deg)",
                  }}
                />
                <div class="look-ring-hub">{style()}</div>
              </div>
            </div>

            <div class="look-copy">
              <h3>Three GPU styles</h3>
              <p>
                Switch cleanly between crisp <strong>Ring</strong>, translucent{" "}
                <strong>Glass</strong>, and ultra-minimal <strong>Mono</strong>.
              </p>
            </div>

            <div class="segmented-track on-white" role="radiogroup" aria-label="GPU styles">
              <For each={["Ring", "Glass", "Mono"] as WheelStyle[]}>
                {(s) => (
                  <button
                    type="button"
                    role="radio"
                    aria-checked={style() === s}
                    class={`seg-btn ${style() === s ? "active" : ""}`}
                    onClick={() => setStyle(s)}
                  >
                    {s}
                  </button>
                )}
              </For>
            </div>
          </div>

          {/* Card 2: 3 Native Materials */}
          <div class="look-card" data-reveal data-reveal-delay="1">
            <div class="look-stage dark-backdrop">
              <div class={`look-ring-sample mat-${material().toLowerCase()}`}>
                <div
                  class="look-ring-wedge"
                  style={{
                    background:
                      "conic-gradient(from 45deg, rgba(56,161,255,0.75) 0deg 90deg, transparent 90deg 360deg)",
                  }}
                />
                <div class="look-ring-hub">{material()}</div>
              </div>
            </div>

            <div class="look-copy">
              <h3>Three native materials</h3>
              <p>
                Pair any style with <strong>Clear</strong>,{" "}
                <strong>Frosted</strong>, or <strong>Solid</strong> compositor
                backdrops.
              </p>
            </div>

            <div class="segmented-track on-white" role="radiogroup" aria-label="Ring materials">
              <For each={["Clear", "Frosted", "Solid"] as WheelMaterial[]}>
                {(m) => (
                  <button
                    type="button"
                    role="radio"
                    aria-checked={material() === m}
                    class={`seg-btn ${material() === m ? "active" : ""}`}
                    onClick={() => setMaterial(m)}
                  >
                    {m}
                  </button>
                )}
              </For>
            </div>
          </div>

          {/* Card 3: Adaptive Accents */}
          <div class="look-card" data-reveal data-reveal-delay="2">
            <div class="look-stage dark-backdrop">
              <div class="look-ring-sample style-glass">
                <div
                  class="look-ring-wedge"
                  style={{
                    background: `conic-gradient(from -90deg, ${activeAccent().hex} 0deg 90deg, transparent 90deg 360deg)`,
                  }}
                />
                <div
                  class="look-ring-hub"
                  style={{ "border-color": activeAccent().hex }}
                >
                  {activeAccent().name}
                </div>
              </div>
            </div>

            <div class="look-copy">
              <h3>Custom accents</h3>
              <p>
                Choose built-in presets or pass any custom{" "}
                <code>#RRGGBBAA</code> hex accent in <code>rings.toml</code>.
              </p>
            </div>

            <div class="accent-dots-row" role="radiogroup" aria-label="Ring accents">
              <For each={ACCENTS}>
                {(acc, i) => (
                  <button
                    type="button"
                    role="radio"
                    aria-checked={accentIdx() === i()}
                    class={`accent-dot-btn ${accentIdx() === i() ? "active" : ""}`}
                    onClick={() => setAccentIdx(i())}
                  >
                    <span
                      class="color-swatch"
                      style={{ background: acc.hex }}
                    />
                    <span>{acc.name}</span>
                  </button>
                )}
              </For>
            </div>
          </div>
        </div>
      </div>
    </section>
  );
}
