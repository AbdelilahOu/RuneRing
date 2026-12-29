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
          <span class="eyebrow">FAQ</span>
          <h2>
            Common questions.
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
                      <svg
                        width="14"
                        height="14"
                        viewBox="0 0 14 14"
                        fill="none"
                      >
                        <path
                          d="M7 2.5V11.5M2.5 7H11.5"
                          stroke="currentColor"
                          stroke-width="1.75"
                          stroke-linecap="round"
                        />
                      </svg>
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
