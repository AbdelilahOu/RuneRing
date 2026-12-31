import { For, createMemo, createSignal } from "solid-js";
import { RINGS, type RingCategoryId } from "../data/rings";
import InteractiveWheel, { type WheelHoverInfo } from "./InteractiveWheel";

export default function RingPlayground() {
  const [categoryId, setCategoryId] = createSignal<RingCategoryId>("images");
  const [pointerSlice, setPointerSlice] = createSignal<number | null>(0);
  const [angleDeg, setAngleDeg] = createSignal<number>(0);
  const [hoverInfo, setHoverInfo] = createSignal<WheelHoverInfo | null>(null);

  let ringWrapRef: HTMLDivElement | undefined;

  const activeRing = createMemo(
    () => RINGS.find((r) => r.id === categoryId()) ?? RINGS[0],
  );

  const handlePointerMove = (e: PointerEvent) => {
    if (!ringWrapRef) return;
    const rect = ringWrapRef.getBoundingClientRect();
    const cx = rect.left + rect.width / 2;
    const cy = rect.top + rect.height / 2;
    const dx = e.clientX - cx;
    const dy = e.clientY - cy;
    const dist = Math.hypot(dx, dy);

    // Deadzone inside center hub so clicking back feels natural
    if (dist < 42) {
      setPointerSlice(null);
      return;
    }

    // Match runering-core atan2 radial sector math starting from top (-PI/2)
    let angle = Math.atan2(dy, dx) + Math.PI / 2;
    if (angle < 0) angle += Math.PI * 2;
    const total = hoverInfo()?.itemCount ?? activeRing().slices.length;
    const step = (Math.PI * 2) / total;
    const idx = Math.floor(((angle + step / 2) % (Math.PI * 2)) / step);

    setAngleDeg(Math.round((angle * 180) / Math.PI));
    setPointerSlice(idx);
  };

  const activeReadoutLabel = createMemo(() => {
    const info = hoverInfo();
    if (info?.activeLabel) return info.activeLabel;
    if (pointerSlice() !== null) {
      return activeRing().slices[pointerSlice()!]?.label ?? "Active";
    }
    return "Center Hub";
  });

  return (
    <section id="playground" class="playground-section">
      <div class="container">
        <div
          class="playground-strip"
          data-reveal
          onPointerMove={handlePointerMove}
        >
          <div class="playground-head">
            <span class="eyebrow">Interactive Playground</span>
            <h2>
              One ring for your desktop.
              <br />
              <span class="tone-muted">Move your cursor anywhere.</span>
            </h2>
            <p>
              Driven by the same <code>atan2</code> radial sector math as{" "}
              <code>runering-core</code>. Aim in any direction, click to enter a
              sub-ring, or click the center hub to step back.
            </p>

            <div
              class="segmented-track playground-tabs"
              role="tablist"
              aria-label="Playground ring context"
            >
              <For each={RINGS}>
                {(ring) => (
                  <button
                    type="button"
                    role="tab"
                    aria-selected={categoryId() === ring.id}
                    class={`seg-btn ${categoryId() === ring.id ? "active" : ""}`}
                    onClick={() => {
                      setCategoryId(ring.id);
                      setPointerSlice(0);
                    }}
                  >
                    {ring.name}
                  </button>
                )}
              </For>
            </div>
          </div>

          <div class="playground-ring-shell" ref={ringWrapRef}>
            <InteractiveWheel
              uid="playground"
              categoryId={categoryId()}
              style="Glass"
              externalHoverIdx={pointerSlice()}
              onCategoryChange={setCategoryId}
              onHoverChange={setHoverInfo}
            />

            <div class="playground-angle-readout">
              <span>atan2: {angleDeg()}°</span>
              <span>·</span>
              <span>
                {hoverInfo()?.subRingTitle
                  ? `${hoverInfo()!.subRingTitle} › ${activeReadoutLabel()}`
                  : activeReadoutLabel()}
              </span>
            </div>
          </div>
        </div>
      </div>
    </section>
  );
}
