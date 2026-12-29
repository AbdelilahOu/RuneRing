import { For, createSignal } from "solid-js";
import { FAQ_ITEMS } from "../data/rings";

export default function FaqSection() {
  const [openIdx, setOpenIdx] = createSignal<number | null>(0);

  const toggle = (idx: number) => {
    setOpenIdx((prev) => (prev === idx ? null : idx));
  };

  return (
    <section id="faq" class="section">
      <div class="container">
        <div class="section-head centered" data-reveal>
          <span class="eyebrow">Questions</span>
          <h2>
            Straight answers.
            <br />
            <span class="tone-muted">No fine print.</span>
          </h2>
        </div>

        <div class="faq-list" data-reveal data-reveal-delay="1">
          <For each={FAQ_ITEMS}>
            {(item, i) => {
              const isOpen = () => openIdx() === i();
              return (
                <div class={`faq-item ${isOpen() ? "open" : ""}`}>
                  <button
                    type="button"
                    class="faq-trigger"
                    id={`faq-btn-${i()}`}
                    aria-expanded={isOpen()}
                    onClick={() => toggle(i())}
                  >
                    <span>{item.q}</span>
                    <span class="faq-plus" aria-hidden="true">
                      +
                    </span>
                  </button>
                  <div class="faq-body-wrap">
                    <div class="faq-body">
                      <p>{item.a}</p>
                    </div>
                  </div>
                </div>
              );
            }}
          </For>
        </div>
      </div>
    </section>
  );
}
