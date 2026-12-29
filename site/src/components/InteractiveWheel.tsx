import { For, Show, createEffect, createMemo, createSignal } from "solid-js";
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

function sectorAnchor(
  index: number,
  total: number,
  frac = 0.53,
): [number, number] {
  const step = (Math.PI * 2) / total;
  const mid = -Math.PI / 2 + index * step;
  const r = INNER_R + (OUTER_R - INNER_R) * frac;
  return polar(r, mid);
}

export interface InteractiveWheelProps {
  uid: string;
  categoryId: RingCategoryId;
  style?: WheelStyle;
  compact?: boolean;
  externalHoverIdx?: number | null;
  accentColor?: string;
  onCategoryChange?: (next: RingCategoryId) => void;
  onActionToast?: (msg: string) => void;
}

export default function InteractiveWheel(props: InteractiveWheelProps) {
  const [localHoverIdx, setLocalHoverIdx] = createSignal<number | null>(0);
  const [activeSubRing, setActiveSubRing] = createSignal<{
    title: string;
    options: SubRingOption[];
  } | null>(null);
  const [toast, setToast] = createSignal<string | null>(null);
  const [subRingKey, setSubRingKey] = createSignal(0);
  let toastTimer: number | undefined;

  // Reset sub-ring when parent switches category
  createEffect(() => {
    void props.categoryId;
    setActiveSubRing(null);
    setLocalHoverIdx(0);
  });

  const style = () => props.style ?? "Glass";
  const accent = () => props.accentColor ?? "#0A84FF";

  const activeRing = createMemo(
    () => RINGS.find((r) => r.id === props.categoryId) ?? RINGS[0],
  );

  const items = createMemo<
    Array<{ id: string; label: string; sub?: string; hasSub?: boolean }>
  >(() => {
    const sub = activeSubRing();
    if (sub) {
      return sub.options.map((o) => ({
        id: o.id,
        label: o.label,
        sub: o.preview,
      }));
    }
    return activeRing().slices.map((s) => ({
      id: s.id,
      label: s.label,
      sub: s.description,
      hasSub: Boolean(s.subRing),
    }));
  });

  const hoveredIdx = () => {
    if (props.externalHoverIdx !== undefined) {
      const len = items().length;
      if (props.externalHoverIdx === null) return null;
      return ((props.externalHoverIdx % len) + len) % len;
    }
    return localHoverIdx();
  };

  const showToast = (msg: string) => {
    setToast(msg);
    props.onActionToast?.(msg);
    if (toastTimer) window.clearTimeout(toastTimer);
    toastTimer = window.setTimeout(() => setToast(null), 3600);
  };

  const handleClickSlice = (idx: number) => {
    const sub = activeSubRing();
    if (sub) {
      const opt = sub.options[idx];
      if (!opt) return;
      setActiveSubRing(null);
      setLocalHoverIdx(null);
      showToast(opt.resultToast);
      return;
    }

    const slice: RingSlice | undefined = activeRing().slices[idx];
    if (!slice) return;
    if (slice.subRing) {
      setActiveSubRing(slice.subRing);
      setSubRingKey((k) => k + 1);
      setLocalHoverIdx(1 < slice.subRing.options.length ? 1 : 0);
      setToast(null);
    } else if (slice.resultToast) {
      showToast(slice.resultToast);
    }
  };

  const handleCenterClick = () => {
    if (activeSubRing()) {
      setActiveSubRing(null);
      setSubRingKey((k) => k + 1);
      setLocalHoverIdx(0);
    } else if (props.categoryId !== "starter" && props.onCategoryChange) {
      props.onCategoryChange("starter");
      setLocalHoverIdx(0);
    }
  };

  const hubTitle = createMemo(() => {
    const idx = hoveredIdx();
    const list = items();
    if (idx !== null && list[idx]) {
      return list[idx].label;
    }
    if (activeSubRing()) return "← Back";
    return activeRing().name;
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
      return `${sub.title} · Click center hub to step back`;
    }
    if (idx !== null && activeRing().slices[idx]) {
      const s = activeRing().slices[idx];
      return s.subRing ? `${s.label} — click to open sub-ring` : s.description;
    }
    return `${activeRing().sampleFile} · ${activeRing().sampleSize}`;
  });

  const gapRad = createMemo(() => (style() === "Mono" ? 0.01 : 0.036));
  const glassGradId = () => `glass-bg-${props.uid}`;
  const accentGradId = () => `accent-slice-${props.uid}`;

  return (
    <div class="wheel-center-stage">
      <div class={`wheel-canvas-wrap ${props.compact ? "compact" : ""}`}>
        <div
          class={`wheel-aura ${style().toLowerCase()}`}
          aria-hidden="true"
        />
        <svg
          class={`wheel-svg ${subRingKey() > 0 ? "subring-enter" : ""}`}
          viewBox="0 0 384 384"
          role="img"
          aria-label={`Interactive RuneRing ${activeRing().name} radial wheel`}
          onMouseLeave={() => {
            if (props.externalHoverIdx === undefined) setLocalHoverIdx(null);
          }}
        >
          <defs>
            <radialGradient id={glassGradId()} cx="50%" cy="28%" r="72%">
              <stop offset="0%" stop-color="rgba(46, 50, 62, 0.88)" />
              <stop offset="65%" stop-color="rgba(22, 24, 30, 0.90)" />
              <stop offset="100%" stop-color="rgba(14, 15, 19, 0.95)" />
            </radialGradient>
            <linearGradient id={accentGradId()} x1="0" y1="0" x2="1" y2="1">
              <stop offset="0%" stop-color="#48ACFF" />
              <stop offset="52%" stop-color={accent()} />
              <stop offset="100%" stop-color="#005CE0" />
            </linearGradient>
          </defs>

          {/* Outer optical specular rim */}
          <circle
            cx={CX}
            cy={CY}
            r={OUTER_R + 2}
            fill="none"
            stroke={
              style() === "Glass"
                ? "rgba(255, 255, 255, 0.52)"
                : "rgba(19, 19, 22, 0.14)"
            }
            stroke-width="1.5"
          />

          {/* Interactive wedges */}
          <For each={items()}>
            {(item, idx) => {
              const isHovered = () => hoveredIdx() === idx();
              const path = () =>
                sectorPath(
                  idx(),
                  items().length,
                  INNER_R + 3,
                  OUTER_R,
                  gapRad(),
                );
              const [lx, ly] = sectorAnchor(idx(), items().length, 0.53);
              const [dx, dy] = sectorAnchor(idx(), items().length, 0.83);

              const fill = () => {
                if (isHovered()) {
                  return style() === "Mono"
                    ? "rgba(255, 255, 255, 0.24)"
                    : `url(#${accentGradId()})`;
                }
                if (style() === "Glass") return `url(#${glassGradId()})`;
                if (style() === "Mono") return "rgba(19, 19, 22, 0.95)";
                return "rgba(26, 28, 34, 0.92)";
              };

              return (
                <g
                  class={`wheel-slice ${isHovered() ? "hovered" : ""}`}
                  onMouseEnter={() => setLocalHoverIdx(idx())}
                  onClick={() => handleClickSlice(idx())}
                >
                  <path
                    d={path()}
                    fill={fill()}
                    stroke={
                      isHovered()
                        ? "rgba(255, 255, 255, 0.65)"
                        : "rgba(255, 255, 255, 0.12)"
                    }
                    stroke-width={isHovered() ? "1.4" : "0.9"}
                  />
                  <text
                    x={lx}
                    y={ly + 4}
                    text-anchor="middle"
                    class="wheel-slice-label"
                    fill={isHovered() ? "#FFFFFF" : "rgba(244, 244, 248, 0.88)"}
                    font-weight={isHovered() ? "600" : "500"}
                  >
                    {item.label}
                  </text>
                  <Show when={item.hasSub}>
                    <circle
                      cx={dx}
                      cy={dy}
                      r="2.4"
                      fill={
                        isHovered()
                          ? "rgba(255,255,255,0.9)"
                          : "rgba(96,176,255,0.7)"
                      }
                    />
                  </Show>
                </g>
              );
            }}
          </For>

          {/* Center hub (click to step back) */}
          <g
            class="wheel-hub"
            onMouseEnter={() => {
              if (props.externalHoverIdx === undefined) setLocalHoverIdx(null);
            }}
            onClick={handleCenterClick}
          >
            <circle
              cx={CX}
              cy={CY}
              r={INNER_R - 2}
              fill="rgba(14, 15, 19, 0.96)"
              stroke={
                activeSubRing()
                  ? "rgba(72, 172, 255, 0.85)"
                  : "rgba(255, 255, 255, 0.24)"
              }
              stroke-width="1.4"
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
              fill={style() === "Mono" ? "#A1A1AA" : "#70BEFF"}
            >
              {hubSub()}
            </text>
          </g>
        </svg>

        {/* Under-ring live preview caption or non-blocking Undo toast */}
        <div class="wheel-underbar">
          <Show
            when={toast()}
            fallback={
              <div class="under-pill">
                <span class="under-dot" />
                <span>{previewCaption()}</span>
              </div>
            }
          >
            {(msg) => (
              <div class="under-pill">
                <span class="under-dot green" />
                <span>{msg()}</span>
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
    </div>
  );
}
