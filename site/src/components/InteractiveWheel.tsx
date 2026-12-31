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
const HUB_R = 54;
const PETAL_IN = 64;
const PETAL_OUT = 148;

function polar(
  cx: number,
  cy: number,
  r: number,
  angleRad: number,
): [number, number] {
  return [cx + r * Math.cos(angleRad), cy + r * Math.sin(angleRad)];
}

function pushFilletArc(
  pts: Array<[number, number]>,
  cx: number,
  cy: number,
  r: number,
  a0: number,
  a1: number,
  segs: number,
) {
  const steps = Math.max(2, segs);
  for (let i = 0; i <= steps; i++) {
    const t = i / steps;
    const a = a0 + (a1 - a0) * t;
    pts.push([cx + r * Math.cos(a), cy + r * Math.sin(a)]);
  }
}

/**
 * Builds a C1-continuous rounded annular wedge ("floating petal") matching
 * RuneRing's native GPU `rounded_sector_polygon` geometry: parallel radial
 * gaps between adjacent petals and circular corner fillets at all 4 vertices.
 */
export function roundedPetalPath(
  cx: number,
  cy: number,
  index: number,
  total: number,
  rIn: number,
  rOut: number,
  gapPx: number,
  cornerR: number,
): string {
  const step = (Math.PI * 2) / total;
  const a0 = -Math.PI / 2 - step / 2 + index * step;
  const a1 = a0 + step;
  const span = Math.max(0.05, a1 - a0);
  const thickness = Math.max(2, rOut - rIn);
  const halfGap = Math.max(0, gapPx * 0.5);

  let cr = Math.min(Math.max(1, cornerR), thickness * 0.42);
  const maxInnerD = (rIn + cr) * Math.sin(span * 0.46);
  if (halfGap + cr > maxInnerD) {
    cr = Math.max(1, Math.min(cr, maxInnerD - halfGap));
  }

  const d = halfGap + cr;
  const rOutC = Math.max(rIn + 0.5, rOut - cr);
  const rInC = Math.min(rOut - 0.5, rIn + cr);

  const outInset = Math.asin(Math.min(0.92, Math.max(0, d / rOutC)));
  const inInset = Math.asin(Math.min(0.92, Math.max(0, d / rInC)));

  let aOutL = a0 + outInset;
  let aOutR = a1 - outInset;
  if (aOutL > aOutR) {
    const mid = (a0 + a1) * 0.5;
    aOutL = mid;
    aOutR = mid;
  }

  let aInL = a0 + inInset;
  let aInR = a1 - inInset;
  if (aInL > aInR) {
    const mid = (a0 + a1) * 0.5;
    aInL = mid;
    aInR = mid;
  }

  const cOutL = polar(cx, cy, rOutC, aOutL);
  const cOutR = polar(cx, cy, rOutC, aOutR);
  const cInR = polar(cx, cy, rInC, aInR);
  const cInL = polar(cx, cy, rInC, aInL);

  const pts: Array<[number, number]> = [];
  pushFilletArc(pts, cOutL[0], cOutL[1], cr, a0 - Math.PI / 2, aOutL, 6);
  pushFilletArc(pts, cx, cy, rOut, aOutL, aOutR, 18);
  pushFilletArc(pts, cOutR[0], cOutR[1], cr, aOutR, a1 + Math.PI / 2, 6);
  pushFilletArc(pts, cInR[0], cInR[1], cr, a1 + Math.PI / 2, aInR + Math.PI, 6);
  pushFilletArc(pts, cx, cy, rIn, aInR, aInL, 10);
  pushFilletArc(
    pts,
    cInL[0],
    cInL[1],
    cr,
    aInL + Math.PI,
    a0 + 1.5 * Math.PI,
    6,
  );

  return (
    pts
      .map(
        ([x, y], i) =>
          `${i === 0 ? "M" : "L"} ${x.toFixed(2)} ${y.toFixed(2)}`,
      )
      .join(" ") + " Z"
  );
}

function petalAnchor(
  index: number,
  total: number,
  frac = 0.5,
): [number, number] {
  const step = (Math.PI * 2) / total;
  const mid = -Math.PI / 2 + index * step;
  const r = PETAL_IN + (PETAL_OUT - PETAL_IN) * frac;
  return polar(CX, CY, r, mid);
}

/** Crisp Lucide SVG inner paths (24x24 viewBox) matching `crates/runering-app/src/icons.rs`. */
const LUCIDE_PATHS: Record<string, string> = {
  compress:
    '<path d="m14 10 7-7"/><path d="M20 10h-6V4"/><path d="m3 21 7-7"/><path d="M4 14h6v6"/>',
  convert:
    '<path d="m17 2 4 4-4 4"/><path d="M3 11v-1a4 4 0 0 1 4-4h14"/><path d="m7 22-4-4 4-4"/><path d="M21 13v1a4 4 0 0 1-4 4H3"/>',
  resize:
    '<path d="M15 3h6v6"/><path d="m21 3-7 7"/><path d="m3 21 7-7"/><path d="M9 21H3v-6"/>',
  cutout:
    '<path d="m21.64 3.64-1.28-1.28a1.21 1.21 0 0 0-1.72 0L2.36 18.64a1.21 1.21 0 0 0 0 1.72l1.28 1.28a1.21 1.21 0 0 0 1.72 0L21.64 5.36a1.21 1.21 0 0 0 0-1.72"/><path d="m14 7 3 3"/><path d="M5 6v4"/><path d="M19 14v4"/><path d="M10 2v2"/><path d="M7 8H3"/><path d="M21 16h-4"/><path d="M11 3H9"/>',
  shield:
    '<path d="M20 13c0 5-3.5 7.5-7.66 8.95a1 1 0 0 1-.67-.01C7.5 20.5 4 18 4 13V6a1 1 0 0 1 1-1c2 0 4.5-1.2 6.24-2.72a1.17 1.17 0 0 1 1.52 0C14.51 3.81 17 5 19 5a1 1 0 0 1 1 1z"/><path d="m9 12 2 2 4-4"/>',
  qr:
    '<rect width="5" height="5" x="3" y="3" rx="1"/><rect width="5" height="5" x="16" y="3" rx="1"/><rect width="5" height="5" x="3" y="16" rx="1"/><path d="M21 16h-3a2 2 0 0 0-2 2v3"/><path d="M12 7v3a2 2 0 0 1-2 2H7"/><path d="M16 12h1"/><path d="M12 21v-1"/>',
  trim:
    '<circle cx="6" cy="6" r="3"/><path d="M8.12 8.12 12 12"/><path d="M20 4 8.12 15.88"/><circle cx="6" cy="18" r="3"/><path d="M14.8 14.8 20 20"/>',
  gif:
    '<rect width="18" height="18" x="3" y="3" rx="2"/><path d="M7 3v18"/><path d="M3 7.5h4"/><path d="M3 12h18"/><path d="M3 16.5h4"/><path d="M17 3v18"/><path d="M17 7.5h4"/><path d="M17 16.5h4"/>',
  audio:
    '<path d="M2 10v3"/><path d="M6 6v11"/><path d="M10 3v18"/><path d="M14 8v7"/><path d="M18 5v13"/><path d="M22 10v3"/>',
  speed: '<path d="m12 14 4-4"/><path d="M3.34 19a10 10 0 1 1 17.32 0"/>',
  copy:
    '<rect width="14" height="14" x="8" y="8" rx="2" ry="2"/><path d="M4 16c-1.1 0-2-.9-2-2V4c0-1.1.9-2 2-2h10c1.1 0 2 .9 2 2"/>',
  pdfMerge:
    '<path d="M6 22a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h8a2.4 2.4 0 0 1 1.704.706l3.588 3.588A2.4 2.4 0 0 1 20 8v12a2 2 0 0 1-2 2z"/><path d="M14 2v5a1 1 0 0 0 1 1h5"/><path d="M9 15h6"/><path d="M12 18v-6"/>',
  pdfImages:
    '<path d="m22 11-1.296-1.296a2.4 2.4 0 0 0-3.408 0L11 16"/><path d="M4 8a2 2 0 0 0-2 2v10a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2"/><circle cx="13" cy="7" r="1" fill="currentColor"/><rect x="8" y="2" width="14" height="14" rx="2"/>',
  pdfText:
    '<path d="M6 22a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h8a2.4 2.4 0 0 1 1.704.706l3.588 3.588A2.4 2.4 0 0 1 20 8v12a2 2 0 0 1-2 2z"/><path d="M14 2v5a1 1 0 0 0 1 1h5"/><path d="M10 9H8"/><path d="M16 13H8"/><path d="M16 17H8"/>',
  ocr:
    '<path d="M3 7V5a2 2 0 0 1 2-2h2"/><path d="M17 3h2a2 2 0 0 1 2 2v2"/><path d="M21 17v2a2 2 0 0 1-2 2h-2"/><path d="M7 21H5a2 2 0 0 1-2-2v-2"/><path d="M7 8h8"/><path d="M7 12h10"/><path d="M7 16h6"/>',
  move:
    '<path d="M2 13h8"/><path d="M2 9V5a2 2 0 0 1 2-2h3.9a2 2 0 0 1 1.69.9l.81 1.2a2 2 0 0 0 1.67.9H20a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2v-1"/><path d="m7 16 3-3-3-3"/>',
  zip:
    '<path d="M13.659 22H18a2 2 0 0 0 2-2V8a2.4 2.4 0 0 0-.706-1.706l-3.588-3.588A2.4 2.4 0 0 0 14 2H6a2 2 0 0 0-2 2v11.5"/><path d="M14 2v5a1 1 0 0 0 1 1h5"/><path d="M8 12v-1"/><path d="M8 18v-2"/><path d="M8 7V6"/><circle cx="8" cy="20" r="2"/>',
  pin:
    '<path d="M12 17v5"/><path d="M9 10.76a2 2 0 0 1-1.11 1.79l-1.78.9A2 2 0 0 0 5 15.24V16a1 1 0 0 0 1 1h12a1 1 0 0 0 1-1v-.76a2 2 0 0 0-1.11-1.79l-1.78-.9A2 2 0 0 1 15 10.76V7a1 1 0 0 1 1-1 2 2 0 0 0 0-4H8a2 2 0 0 0 0 4 1 1 0 0 1 1 1z"/>',
  rename:
    '<path d="M21.174 6.812a1 1 0 0 0-3.986-3.987L3.842 16.174a2 2 0 0 0-.5.83l-1.321 4.352a.5.5 0 0 0 .623.622l4.353-1.32a2 2 0 0 0 .83-.497z"/><path d="m15 5 4 4"/>',
  organize:
    '<rect width="7" height="7" x="3" y="3" rx="1"/><rect width="7" height="7" x="14" y="3" rx="1"/><rect width="7" height="7" x="14" y="14" rx="1"/><rect width="7" height="7" x="3" y="14" rx="1"/>',
  camera:
    '<path d="M13.997 4a2 2 0 0 1 1.76 1.05l.486.9A2 2 0 0 0 18.003 7H20a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V9a2 2 0 0 1 2-2h1.997a2 2 0 0 0 1.759-1.048l.489-.904A2 2 0 0 1 10.004 4z"/><circle cx="12" cy="13" r="3"/>',
  pipette:
    '<path d="m12 9-8.414 8.414A2 2 0 0 0 3 18.828v1.344a2 2 0 0 1-.586 1.414A2 2 0 0 1 3.828 21h1.344a2 2 0 0 0 1.414-.586L15 12"/><path d="m18 9 .4.4a1 1 0 1 1-3 3l-3.8-3.8a1 1 0 1 1 3-3l.4.4 3.4-3.4a1 1 0 1 1 3 3z"/><path d="m2 22 .414-.414"/>',
  clipboard:
    '<rect width="8" height="4" x="8" y="2" rx="1" ry="1"/><path d="M16 4h2a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2h2"/>',
  crop:
    '<path d="M6 2v14a2 2 0 0 0 2 2h14"/><path d="M18 22V8a2 2 0 0 0-2-2H2"/>',
  captions:
    '<rect width="18" height="14" x="3" y="5" rx="2" ry="2"/><path d="M7 15h4M15 15h2M7 11h2M13 11h4"/>',
  mic:
    '<path d="M12 2a3 3 0 0 0-3 3v7a3 3 0 0 0 6 0V5a3 3 0 0 0-3-3Z"/><path d="M19 10v2a7 7 0 0 1-14 0v-2"/><line x1="12" x2="12" y1="19" y2="22"/>',
  settings:
    '<path d="M9.671 4.136a2.34 2.34 0 0 1 4.659 0 2.34 2.34 0 0 0 3.319 1.915 2.34 2.34 0 0 1 2.33 4.033 2.34 2.34 0 0 0 0 3.831 2.34 2.34 0 0 1-2.33 4.033 2.34 2.34 0 0 0-3.319 1.915 2.34 2.34 0 0 1-4.659 0 2.34 2.34 0 0 0-3.32-1.915 2.34 2.34 0 0 1-2.33-4.033 2.34 2.34 0 0 0 0-3.831A2.34 2.34 0 0 1 6.35 6.051a2.34 2.34 0 0 0 3.319-1.915"/><circle cx="12" cy="12" r="3"/>',
  fallback: '<circle cx="12" cy="12" r="1"/><circle cx="12" cy="12" r="10"/>',
};

function iconKeyForSlice(sliceId: string): string {
  switch (sliceId) {
    case "img-compress":
    case "vid-compress":
    case "pdf-compress":
      return "compress";
    case "img-convert":
    case "aud-convert":
      return "convert";
    case "img-resize":
      return "resize";
    case "img-crop":
      return "crop";
    case "img-remove-bg":
      return "cutout";
    case "img-share-safely":
    case "pdf-redact":
      return "shield";
    case "img-qr":
      return "qr";
    case "vid-trim":
    case "aud-trim":
    case "pdf-split":
      return "trim";
    case "vid-transcribe":
    case "aud-transcribe":
      return "captions";
    case "vid-gif":
      return "gif";
    case "vid-audio":
      return "audio";
    case "vid-speed":
    case "aud-speed":
      return "speed";
    case "aud-copy":
    case "file-copy":
      return "copy";
    case "pdf-merge":
      return "pdfMerge";
    case "pdf-images":
      return "pdfImages";
    case "pdf-text":
      return "pdfText";
    case "pdf-ocr":
      return "ocr";
    case "file-move":
      return "move";
    case "file-zip":
      return "zip";
    case "file-shelf":
      return "pin";
    case "file-rename":
      return "rename";
    case "file-organize":
      return "organize";
    case "st-dictate":
      return "mic";
    case "st-screenshot":
      return "camera";
    case "st-color":
      return "pipette";
    case "st-clipboard":
      return "clipboard";
    case "st-settings":
      return "settings";
    default:
      return "fallback";
  }
}

export interface WheelHoverInfo {
  slice: RingSlice | null;
  subRingTitle: string | null;
  subOption: SubRingOption | null;
  itemCount: number;
  activeLabel: string | null;
}

export interface WheelActionEvent {
  type: "executed" | "undone" | "revealed";
  categoryId: RingCategoryId;
  sliceId: string;
  sliceLabel: string;
  optionLabel?: string;
  message: string;
  actionKind: "file" | "clipboard" | "panel";
  estimate?: import("../data/rings").EstimateInfo;
}

interface ToastState {
  status: "done" | "undone" | "revealed";
  message: string;
  actionKind: "file" | "clipboard" | "panel";
  sliceId: string;
  sliceLabel: string;
  optionLabel?: string;
  estimate?: import("../data/rings").EstimateInfo;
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
  onHoverChange?: (info: WheelHoverInfo) => void;
  onActionResult?: (event: WheelActionEvent) => void;
}

export default function InteractiveWheel(props: InteractiveWheelProps) {
  const [localHoverIdx, setLocalHoverIdx] = createSignal<number | null>(0);
  const [activeSubRing, setActiveSubRing] = createSignal<{
    parentSlice: RingSlice;
    title: string;
    options: SubRingOption[];
  } | null>(null);
  const [toast, setToast] = createSignal<ToastState | null>(null);
  const [subRingKey, setSubRingKey] = createSignal(0);
  let toastTimer: number | undefined;
  let toastPaused = false;

  const clearToastTimer = () => {
    if (toastTimer) {
      window.clearTimeout(toastTimer);
      toastTimer = undefined;
    }
  };

  const scheduleToastDismiss = (ms: number) => {
    clearToastTimer();
    if (toastPaused) return;
    toastTimer = window.setTimeout(() => {
      setToast(null);
    }, ms);
  };

  // Reset sub-ring & toast when parent switches category
  createEffect(() => {
    void props.categoryId;
    setActiveSubRing(null);
    setLocalHoverIdx(0);
    setToast(null);
    clearToastTimer();
  });

  const style = () => props.style ?? "Glass";
  const accent = () => props.accentColor ?? "#0A84FF";

  const activeRing = createMemo(
    () => RINGS.find((r) => r.id === props.categoryId) ?? RINGS[0],
  );

  const items = createMemo<
    Array<{
      id: string;
      label: string;
      sub?: string;
      hasSub?: boolean;
      iconOnly: boolean;
    }>
  >(() => {
    const sub = activeSubRing();
    if (sub) {
      return sub.options.map((o) => ({
        id: o.id,
        label: o.label,
        sub: o.preview,
        iconOnly: false,
      }));
    }
    return activeRing().slices.map((s) => ({
      id: s.id,
      label: s.label,
      sub: s.description,
      hasSub: Boolean(s.subRing),
      iconOnly: true,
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

  // Emit reactive hover state to parent components
  createEffect(() => {
    const cb = props.onHoverChange;
    if (!cb) return;
    const sub = activeSubRing();
    const idx = hoveredIdx();
    const list = items();
    if (sub) {
      const opt = idx !== null ? (sub.options[idx] ?? null) : null;
      cb({
        slice: sub.parentSlice,
        subRingTitle: sub.title,
        subOption: opt,
        itemCount: list.length,
        activeLabel: opt ? opt.label : `← ${sub.title}`,
      });
    } else {
      const slice = idx !== null ? (activeRing().slices[idx] ?? null) : null;
      cb({
        slice,
        subRingTitle: null,
        subOption: null,
        itemCount: list.length,
        activeLabel: slice ? slice.label : null,
      });
    }
  });

  const triggerToast = (next: ToastState, durationMs = 4800) => {
    setToast(next);
    if (next.status === "done") {
      props.onActionToast?.(next.message);
      props.onActionResult?.({
        type: "executed",
        categoryId: props.categoryId,
        sliceId: next.sliceId,
        sliceLabel: next.sliceLabel,
        optionLabel: next.optionLabel,
        message: next.message,
        actionKind: next.actionKind,
        estimate: next.estimate,
      });
    }
    scheduleToastDismiss(durationMs);
  };

  const handleUndoToast = () => {
    const current = toast();
    if (!current) return;
    props.onActionResult?.({
      type: "undone",
      categoryId: props.categoryId,
      sliceId: current.sliceId,
      sliceLabel: current.sliceLabel,
      optionLabel: current.optionLabel,
      message: current.message,
      actionKind: current.actionKind,
      estimate: current.estimate,
    });
    setToast({
      ...current,
      status: "undone",
      message: "Undone · Original file untouched",
    });
    scheduleToastDismiss(2400);
  };

  const handleRevealToast = () => {
    const current = toast();
    if (!current) return;
    props.onActionResult?.({
      type: "revealed",
      categoryId: props.categoryId,
      sliceId: current.sliceId,
      sliceLabel: current.sliceLabel,
      optionLabel: current.optionLabel,
      message: current.message,
      actionKind: current.actionKind,
      estimate: current.estimate,
    });
    setToast({
      ...current,
      status: "revealed",
      message: `Revealed beside ${activeRing().sampleFile}`,
    });
    scheduleToastDismiss(2600);
  };

  const handleClickSlice = (idx: number) => {
    const sub = activeSubRing();
    if (sub) {
      const opt = sub.options[idx];
      if (!opt) return;
      setActiveSubRing(null);
      setLocalHoverIdx(null);
      triggerToast({
        status: "done",
        message: opt.resultToast,
        actionKind: opt.actionKind ?? "file",
        sliceId: sub.parentSlice.id,
        sliceLabel: sub.parentSlice.label,
        optionLabel: opt.label,
        estimate: opt.estimate ?? sub.parentSlice.estimate,
      });
      return;
    }

    const slice: RingSlice | undefined = activeRing().slices[idx];
    if (!slice) return;
    if (slice.subRing) {
      setActiveSubRing({
        parentSlice: slice,
        title: slice.subRing.title,
        options: slice.subRing.options,
      });
      setSubRingKey((k) => k + 1);
      setLocalHoverIdx(1 < slice.subRing.options.length ? 1 : 0);
      setToast(null);
      clearToastTimer();
    } else if (slice.resultToast) {
      triggerToast({
        status: "done",
        message: slice.resultToast,
        actionKind: slice.actionKind ?? "file",
        sliceId: slice.id,
        sliceLabel: slice.label,
        estimate: slice.estimate,
      });
    }
  };

  const handleStepBack = () => {
    setActiveSubRing(null);
    setSubRingKey((k) => k + 1);
    setLocalHoverIdx(0);
  };

  const handleCenterClick = () => {
    if (activeSubRing()) {
      handleStepBack();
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
    return activeRing().name;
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

  const petalGapPx = createMemo(() => (items().length >= 7 ? 8.5 : 11));
  const petalCornerR = createMemo(() => (items().length >= 7 ? 11 : 15));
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
              <stop offset="65%" stop-color="rgba(24, 26, 32, 0.90)" />
              <stop offset="100%" stop-color="rgba(16, 17, 21, 0.95)" />
            </radialGradient>
            <linearGradient id={accentGradId()} x1="0" y1="0" x2="1" y2="1">
              <stop offset="0%" stop-color="#48ACFF" />
              <stop offset="52%" stop-color={accent()} />
              <stop offset="100%" stop-color="#005CE0" />
            </linearGradient>
          </defs>

          {/* Floating rounded-corner petals with real radial & angular gaps */}
          <For each={items()}>
            {(item, idx) => {
              const isHovered = () => hoveredIdx() === idx();
              const path = () =>
                roundedPetalPath(
                  CX,
                  CY,
                  idx(),
                  items().length,
                  PETAL_IN,
                  PETAL_OUT,
                  petalGapPx(),
                  petalCornerR(),
                );
              const [lx, ly] = petalAnchor(idx(), items().length, 0.5);
              const [dx, dy] = petalAnchor(idx(), items().length, 0.84);
              const iconSize = 24;

              const fill = () => {
                if (isHovered()) {
                  return style() === "Mono"
                    ? "rgba(44, 44, 48, 0.96)"
                    : `url(#${accentGradId()})`;
                }
                if (style() === "Glass") return `url(#${glassGradId()})`;
                if (style() === "Mono") return "rgba(18, 18, 21, 0.95)";
                return "rgba(26, 28, 34, 0.92)";
              };

              const stroke = () => {
                if (isHovered()) {
                  return style() === "Mono"
                    ? "rgba(245, 245, 247, 0.86)"
                    : "rgba(255, 255, 255, 0.72)";
                }
                return style() === "Glass"
                  ? "rgba(255, 255, 255, 0.24)"
                  : "rgba(255, 255, 255, 0.14)";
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
                    stroke={stroke()}
                    stroke-width={isHovered() ? "1.6" : "1.05"}
                  />

                  <Show
                    when={item.iconOnly}
                    fallback={
                      <text
                        x={lx}
                        y={ly + 4}
                        text-anchor="middle"
                        class="wheel-slice-label"
                        fill={
                          isHovered() ? "#FFFFFF" : "rgba(244, 244, 248, 0.9)"
                        }
                        font-weight={isHovered() ? "600" : "500"}
                      >
                        {item.label}
                      </text>
                    }
                  >
                    <g
                      transform={`translate(${(lx - iconSize / 2).toFixed(1)}, ${(ly - iconSize / 2).toFixed(1)})`}
                      fill="none"
                      stroke={
                        isHovered() ? "#FFFFFF" : "rgba(244, 244, 248, 0.90)"
                      }
                      stroke-width="1.85"
                      stroke-linecap="round"
                      stroke-linejoin="round"
                      innerHTML={
                        LUCIDE_PATHS[iconKeyForSlice(item.id)] ??
                        LUCIDE_PATHS.fallback
                      }
                    />
                  </Show>

                  <Show when={item.hasSub}>
                    <circle
                      cx={dx}
                      cy={dy}
                      r="2.2"
                      fill={
                        isHovered()
                          ? "rgba(255,255,255,0.92)"
                          : "rgba(96,176,255,0.72)"
                      }
                    />
                  </Show>
                </g>
              );
            }}
          </For>

          {/* Detached center circle (click to step back) */}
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
              r={HUB_R}
              fill="rgba(16, 17, 21, 0.94)"
              stroke={
                activeSubRing()
                  ? "rgba(72, 172, 255, 0.85)"
                  : "rgba(255, 255, 255, 0.24)"
              }
              stroke-width="1.35"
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

        {/* Under-ring live preview caption or non-blocking styled Undo/Reveal toast */}
        <div class="wheel-underbar">
          <Show
            when={toast()}
            fallback={
              <div class="wheel-preview-pill">
                <span class="preview-dot" style={{ background: accent() }} />
                <span class="preview-text">{previewCaption()}</span>
                <Show when={activeSubRing()}>
                  <button
                    type="button"
                    class="preview-back-btn"
                    onClick={handleStepBack}
                  >
                    ← Back
                  </button>
                </Show>
              </div>
            }
          >
            {(current) => (
              <div
                class={`wheel-toast-pill status-${current().status}`}
                role="status"
                aria-live="polite"
                onMouseEnter={() => {
                  toastPaused = true;
                  clearToastTimer();
                }}
                onMouseLeave={() => {
                  toastPaused = false;
                  scheduleToastDismiss(2600);
                }}
              >
                <span
                  class={`toast-check status-${current().status}`}
                  aria-hidden="true"
                >
                  <Show
                    when={current().status === "done"}
                    fallback={
                      <Show
                        when={current().status === "undone"}
                        fallback={
                          <svg
                            width="12"
                            height="12"
                            viewBox="0 0 24 24"
                            fill="none"
                            stroke="currentColor"
                            stroke-width="2.4"
                            stroke-linecap="round"
                            stroke-linejoin="round"
                          >
                            <path d="M22 19a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h5l2 3h9a2 2 0 0 1 2 2z" />
                          </svg>
                        }
                      >
                        <svg
                          width="12"
                          height="12"
                          viewBox="0 0 24 24"
                          fill="none"
                          stroke="currentColor"
                          stroke-width="2.5"
                          stroke-linecap="round"
                          stroke-linejoin="round"
                        >
                          <path d="M3 7v6h6" />
                          <path d="M21 17a9 9 0 0 0-9-9 9 9 0 0 0-6 2.3L3 13" />
                        </svg>
                      </Show>
                    }
                  >
                    <svg
                      width="12"
                      height="12"
                      viewBox="0 0 24 24"
                      fill="none"
                      stroke="currentColor"
                      stroke-width="2.8"
                      stroke-linecap="round"
                      stroke-linejoin="round"
                    >
                      <polyline points="20 6 9 17 4 12" />
                    </svg>
                  </Show>
                </span>
                <span class="toast-msg">{current().message}</span>
                <Show when={current().status === "done"}>
                  <div class="toast-actions">
                    <Show when={current().actionKind === "file"}>
                      <button
                        type="button"
                        class="toast-action-btn reveal"
                        onClick={handleRevealToast}
                      >
                        Reveal
                      </button>
                      <button
                        type="button"
                        class="toast-action-btn undo"
                        onClick={handleUndoToast}
                      >
                        Undo
                      </button>
                    </Show>
                    <Show when={current().actionKind !== "file"}>
                      <button
                        type="button"
                        class="toast-action-btn reveal"
                        onClick={() => setToast(null)}
                      >
                        Dismiss
                      </button>
                    </Show>
                  </div>
                </Show>
              </div>
            )}
          </Show>
        </div>
      </div>
    </div>
  );
}
