import { For, Show, createMemo, createSignal } from "solid-js";
import {
  RINGS,
  type RingCategoryId,
  type RingSlice,
  type SubRingOption,
  type WheelStyle,
} from "../data/rings";

const CX = 192;
const CY = 192;
const OUTER_R = 148;
const INNER_R = 54;

function polar(r: number, angleRad: number): [number, number] {
  return [CX + r * Math.cos(angleRad), CY + r * Math.sin(angleRad)];
}

function sectorPath(
  index: number,
  total: number,
  innerR: number,
  outerR: number,
  gapRad: number,
): string {
  const step = (Math.PI * 2) / total;
  const start = -Math.PI / 2 - step / 2 + index * step + gapRad / 2;
  const end = start + step - gapRad;
  const largeArc = end - start > Math.PI ? 1 : 0;

  const [x1, y1] = polar(outerR, start);
  const [x2, y2] = polar(outerR, end);
  const [x3, y3] = polar(innerR, end);
  const [x4, y4] = polar(innerR, start);

  return [
    `M ${x1.toFixed(2)} ${y1.toFixed(2)}`,
    `A ${outerR} ${outerR} 0 ${largeArc} 1 ${x2.toFixed(2)} ${y2.toFixed(2)}`,
    `L ${x3.toFixed(2)} ${y3.toFixed(2)}`,
    `A ${innerR} ${innerR} 0 ${largeArc} 0 ${x4.toFixed(2)} ${y4.toFixed(2)}`,
    "Z",
  ].join(" ");
}

function sectorAnchor(index: number, total: number, frac = 0.54): [number, number] {
  const step = (Math.PI * 2) / total;
  const mid = -Math.PI / 2 + index * step;
  const r = INNER_R + (OUTER_R - INNER_R) * frac;
  return polar(r, mid);
}

export default function InteractiveWheel() {
  const [categoryId, setCategoryId] = createSignal<RingCategoryId>("images");
  const [style, setStyle] = createSignal<WheelStyle>("Glass");
  const [hoveredIdx, setHoveredIdx] = createSignal<number | null>(0);
  const [activeSubRing, setActiveSubRing] = createSignal<{
    title: string;
    options: SubRingOption[];
  } | null>(null);
  const [toast, setToast] = createSignal<string | null>(null);
  let toastTimer: number | undefined;

  const activeRing = createMemo(
    () => RINGS.find((r) => r.id === categoryId()) ?? RINGS[0],
  );

  const items = createMemo<Array<{ id: string; label: string; sub?: string }>>(() => {
    const sub = activeSubRing();
    if (sub) {
      return sub.options.map((o) => ({ id: o.id, label: o.label, sub: o.preview }));
    }
    return activeRing().slices.map((s) => ({
      id: s.id,
      label: s.label,
      sub: s.description,
    }));
  });

  const showToast = (msg: string) => {
    setToast(msg);
    if (toastTimer) window.clearTimeout(toastTimer);
    toastTimer = window.setTimeout(() => setToast(null), 3200);
  };

  const handleSelectCategory = (id: RingCategoryId) => {
    setCategoryId(id);
    setActiveSubRing(null);
    setHoveredIdx(0);
    setToast(null);
  };

  const handleClickSlice = (idx: number) => {
    const sub = activeSubRing();
    if (sub) {
      const opt = sub.options[idx];
      if (!opt) return;
      setActiveSubRing(null);
      setHoveredIdx(null);
      showToast(opt.resultToast);
      return;
    }

    const slice: RingSlice | undefined = activeRing().slices[idx];
    if (!slice) return;
    if (slice.subRing) {
      setActiveSubRing(slice.subRing);
      setHoveredIdx(1 < slice.subRing.options.length ? 1 : 0);
      setToast(null);
    } else if (slice.resultToast) {
      showToast(slice.resultToast);
    }
  };

  const handleCenterClick = () => {
    if (activeSubRing()) {
      setActiveSubRing(null);
      setHoveredIdx(null);
    } else if (categoryId() !== "starter") {
      setCategoryId("starter");
      setHoveredIdx(null);
    }
  };

  const hubTitle = createMemo(() => {
    const idx = hoveredIdx();
    const list = items();
    if (idx !== null && list[idx]) {
      return list[idx].label;
    }
    if (activeSubRing()) return "← Back";
    if (categoryId() !== "starter") return activeRing().name;
    return "Starter";
  });

  const hubSub = createMemo(() => {
    const sub = activeSubRing();
    if (sub) return sub.title;
    return `${activeRing().name} · ${style()}`;
  });

  const previewCaption = createMemo(() => {
    const sub = activeSubRing();
    const idx = hoveredIdx();
    if (sub) {
      if (idx !== null && sub.options[idx]) {
        return sub.options[idx].preview;
      }
      return `${sub.title} · Click center to go back`;
    }
    if (idx !== null && activeRing().slices[idx]) {
      const s = activeRing().slices[idx];
      return s.subRing ? `${s.label} — click to open sub-ring` : s.description;
    }
    return `Dropped ${activeRing().sampleFile}`;
  });

  const gapRad = createMemo(() => (style() === "Mono" ? 0.008 : 0.032));

  return (
    <div class="wheel-stage">
      {/* Context switcher pills */}
      <div class="wheel-controls" role="tablist" aria-label="Ring file context">
        <For each={RINGS}>
          {(ring) => (
            <button
              type="button"
              role="tab"
              aria-selected={categoryId() === ring.id}
              class={`pill-tab ${categoryId() === ring.id ? "active" : ""}`}
              onClick={() => handleSelectCategory(ring.id)}
            >
              {ring.name}
            </button>
          )}
        </For>
      </div>

      {/* Live interactive SVG wheel */}
      <div class="wheel-canvas-wrap">
        <div class={`wheel-ambient ${style().toLowerCase()}`} aria-hidden="true" />
        <svg
          class="wheel-svg"
          viewBox="0 0 384 384"
          role="img"
          aria-label={`Interactive RuneRing ${activeRing().name} wheel`}
          onMouseLeave={() => setHoveredIdx(null)}
        >
          <defs>
            <radialGradient id="demo-glass-bg" cx="50%" cy="35%" r="70%">
              <stop offset="0%" stop-color="rgba(255,255,255,0.12)" />
              <stop offset="65%" stop-color="rgba(28,28,30,0.82)" />
              <stop offset="100%" stop-color="rgba(18,18,20,0.92)" />
            </radialGradient>
            <linearGradient id="demo-blue-slice" x1="0" y1="0" x2="1" y2="1">
              <stop offset="0%" stop-color="#38A1FF" />
              <stop offset="55%" stop-color="#0A84FF" />
              <stop offset="100%" stop-color="#0066E8" />
            </linearGradient>
          </defs>

          {/* Outer optical rim */}
          <circle
            cx={CX}
            cy={CY}
            r={OUTER_R + 1.5}
            fill="none"
            stroke={
              style() === "Glass"
                ? "rgba(255,255,255,0.22)"
                : "rgba(255,255,255,0.12)"
            }
            stroke-width="1.25"
          />

          {/* Interactive slices */}
          <For each={items()}>
            {(item, idx) => {
              const isHovered = () => hoveredIdx() === idx();
              const path = () =>
                sectorPath(
                  idx(),
                  items().length,
                  INNER_R + 2,
                  OUTER_R,
                  gapRad(),
                );
              const [lx, ly] = sectorAnchor(idx(), items().length, 0.52);

              const fill = () => {
                if (isHovered()) {
                  return style() === "Mono"
                    ? "rgba(255,255,255,0.18)"
                    : "url(#demo-blue-slice)";
                }
                if (style() === "Glass") return "url(#demo-glass-bg)";
                if (style() === "Mono") return "rgba(22,22,24,0.94)";
                return "rgba(28,28,30,0.88)";
              };

              return (
                <g
                  class={`wheel-slice ${isHovered() ? "hovered" : ""}`}
                  onMouseEnter={() => setHoveredIdx(idx())}
                  onClick={() => handleClickSlice(idx())}
                >
                  <path
                    d={path()}
                    fill={fill()}
                    stroke={
                      isHovered()
                        ? style() === "Mono"
                          ? "rgba(255,255,255,0.45)"
                          : "rgba(120,190,255,0.75)"
                        : "rgba(255,255,255,0.08)"
                    }
                    stroke-width={isHovered() ? "1.3" : "0.8"}
                  />
                  <text
                    x={lx}
                    y={ly + 4}
                    text-anchor="middle"
                    class="wheel-slice-label"
                    fill={isHovered() ? "#FFFFFF" : "#D4D4D8"}
                    font-weight={isHovered() ? "600" : "500"}
                  >
                    {item.label}
                  </text>
                </g>
              );
            }}
          </For>

          {/* Center hub (click to step back) */}
          <g
            class="wheel-hub"
            onMouseEnter={() => setHoveredIdx(null)}
            onClick={handleCenterClick}
          >
            <circle
              cx={CX}
              cy={CY}
              r={INNER_R - 2}
              fill="rgba(16,16,19,0.94)"
              stroke={
                activeSubRing()
                  ? "rgba(10,132,255,0.65)"
                  : "rgba(255,255,255,0.20)"
              }
              stroke-width="1.25"
            />
            <text
              x={CX}
              y={CY - 3}
              text-anchor="middle"
              class="wheel-hub-title"
            >
              {hubTitle()}
            </text>
            <text
              x={CX}
              y={CY + 14}
              text-anchor="middle"
              class="wheel-hub-sub"
              fill={style() === "Mono" ? "#A1A1AA" : "#60B0FF"}
            >
              {hubSub()}
            </text>
          </g>
        </svg>

        {/* Under-ring live preview or non-blocking toast */}
        <div class="wheel-underbar">
          <Show
            when={toast()}
            fallback={
              <div class="under-pill preview">
                <span class="under-dot" />
                <span class="under-text">{previewCaption()}</span>
              </div>
            }
          >
            {(msg) => (
              <div class="under-pill toast">
                <span class="under-dot green" />
                <span class="under-text">{msg()}</span>
                <button
                  type="button"
                  class="under-btn"
                  onClick={() => setToast(null)}
                >
                  Undo
                </button>
              </div>
            )}
          </Show>
        </div>
      </div>

      {/* Style selector */}
      <div class="wheel-footer-bar">
        <span class="wheel-hint">
          Try clicking <strong>Compress</strong>, <strong>Convert</strong>, or{" "}
          <strong>Resize</strong> to enter a sub-ring
        </span>
        <div class="style-switcher" role="group" aria-label="Wheel visual style">
          <For each={["Ring", "Glass", "Mono"] as WheelStyle[]}>
            {(s) => (
              <button
                type="button"
                class={`style-btn ${style() === s ? "active" : ""}`}
                onClick={() => setStyle(s)}
              >
                {s}
              </button>
            )}
          </For>
        </div>
      </div>
    </div>
  );
}
