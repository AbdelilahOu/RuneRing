import { For, createSignal } from "solid-js";
import type { WheelMaterial, WheelStyle } from "../data/rings";
import { roundedPetalPath } from "./InteractiveWheel";

const ACCENTS = [
  { id: "blue", name: "Blue", hex: "#0A84FF" },
  { id: "ice", name: "Ice", hex: "#7DD3FC" },
  { id: "white", name: "White", hex: "#F5F5F7" },
  { id: "emerald", name: "Mint", hex: "#30D158" },
] as const;

function MiniPetalRing(props: {
  label: string;
  activeIdx: number;
  accentHex: string;
  styleMode?: WheelStyle;
  materialMode?: WheelMaterial;
}) {
  const cx = 80;
  const cy = 80;
  const petals = [0, 1, 2, 3];
  const baseFill = () => {
    if (props.materialMode === "Clear") return "rgba(28, 30, 36, 0.42)";
    if (props.materialMode === "Solid") return "rgba(22, 22, 26, 0.96)";
    if (props.styleMode === "Mono") return "rgba(20, 20, 24, 0.95)";
    if (props.styleMode === "Glass") return "rgba(32, 35, 44, 0.78)";
    return "rgba(26, 28, 34, 0.90)";
  };

  return (
    <svg
      width="160"
      height="160"
      viewBox="0 0 160 160"
      aria-label={`${props.label} ring preview`}
    >
      <For each={petals}>
        {(i) => {
          const active = () => i === props.activeIdx;
          const d = roundedPetalPath(cx, cy, i, 4, 30, 68, 6, 9);
          return (
            <path
              d={d}
              fill={
                active()
                  ? props.styleMode === "Mono"
                    ? "rgba(52, 52, 58, 0.96)"
                    : props.accentHex
                  : baseFill()
              }
              fill-opacity={
                active()
                  ? props.styleMode === "Mono"
                    ? 1
                    : 0.72
                  : 1
              }
              stroke={
                active()
                  ? props.styleMode === "Mono"
                    ? "rgba(245, 245, 247, 0.85)"
                    : "rgba(255, 255, 255, 0.78)"
                  : "rgba(255, 255, 255, 0.22)"
              }
              stroke-width={active() ? "1.4" : "1"}
            />
          );
        }}
      </For>
      <circle
        cx={cx}
        cy={cy}
        r={24}
        fill={
          props.materialMode === "Clear"
            ? "rgba(18, 19, 24, 0.56)"
            : "rgba(16, 17, 21, 0.94)"
        }
        stroke="rgba(255, 255, 255, 0.26)"
        stroke-width="1.2"
      />
      <text
        x={cx}
        y={cy + 4}
        text-anchor="middle"
        fill="#F5F5F7"
        font-size="11"
        font-weight="600"
      >
        {props.label}
      </text>
    </svg>
  );
}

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
            Uses native OS compositor blur: Dual Kawase on Wayland,
            SystemMaterial Glass on macOS, and Desktop Acrylic on Windows. Press{" "}
            <kbd>S</kbd> or <kbd>M</kbd> to cycle styles live.
          </p>
        </div>

        <div class="looks-grid">
          {/* Card 1: 3 GPU Styles */}
          <div class="look-card" data-reveal>
            <div class="look-stage">
              <MiniPetalRing
                label={style()}
                activeIdx={0}
                accentHex="#0A84FF"
                styleMode={style()}
              />
            </div>

            <div class="look-copy">
              <h3>Three GPU styles</h3>
              <p>
                Switch cleanly between crisp <strong>Ring</strong>, translucent{" "}
                <strong>Glass</strong>, and ultra-minimal <strong>Mono</strong>.
              </p>
            </div>

            <div
              class="segmented-track on-white"
              role="radiogroup"
              aria-label="GPU styles"
            >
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
              <MiniPetalRing
                label={material()}
                activeIdx={1}
                accentHex="#38A1FF"
                materialMode={material()}
              />
            </div>

            <div class="look-copy">
              <h3>Three native materials</h3>
              <p>
                Pair any style with <strong>Clear</strong>,{" "}
                <strong>Frosted</strong>, or <strong>Solid</strong> compositor
                backdrops.
              </p>
            </div>

            <div
              class="segmented-track on-white"
              role="radiogroup"
              aria-label="Ring materials"
            >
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
              <MiniPetalRing
                label={activeAccent().name}
                activeIdx={3}
                accentHex={activeAccent().hex}
                styleMode="Glass"
              />
            </div>

            <div class="look-copy">
              <h3>Custom accents</h3>
              <p>
                Choose built-in presets or pass any custom{" "}
                <code>#RRGGBBAA</code> hex accent in <code>rings.toml</code>.
              </p>
            </div>

            <div
              class="accent-dots-row"
              role="radiogroup"
              aria-label="Ring accents"
            >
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
