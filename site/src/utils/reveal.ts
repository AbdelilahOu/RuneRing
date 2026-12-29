import { onCleanup, onMount } from "solid-js";

/**
 * Lightweight IntersectionObserver that reveals `[data-reveal]` elements
 * smoothly as they approach the viewport, with instant visibility for
 * elements already in or above the current scroll fold.
 */
export function useScrollReveals() {
  onMount(() => {
    const targets = Array.from(
      document.querySelectorAll<HTMLElement>("[data-reveal]"),
    );
    if (targets.length === 0) return;

    const prefersReduced = window.matchMedia(
      "(prefers-reduced-motion: reduce)",
    ).matches;

    if (prefersReduced || typeof IntersectionObserver === "undefined") {
      targets.forEach((el) => el.classList.add("is-visible"));
      return;
    }

    const revealIfInRange = (el: HTMLElement) => {
      const rect = el.getBoundingClientRect();
      if (rect.top < window.innerHeight + 120) {
        el.classList.add("is-visible");
        return true;
      }
      return false;
    };

    const observer = new IntersectionObserver(
      (entries) => {
        for (const entry of entries) {
          if (entry.isIntersecting) {
            entry.target.classList.add("is-visible");
            observer.unobserve(entry.target);
          }
        }
      },
      { rootMargin: "0px 0px 120px 0px", threshold: 0.01 },
    );

    targets.forEach((el) => {
      if (!revealIfInRange(el)) {
        observer.observe(el);
      }
    });

    onCleanup(() => observer.disconnect());
  });
}

export type PlatformId = "linux" | "macos" | "windows";

export function detectPlatform(): PlatformId {
  if (typeof navigator === "undefined") return "linux";
  const ua = `${navigator.userAgent} ${navigator.platform}`.toLowerCase();
  if (ua.includes("mac")) return "macos";
  if (ua.includes("win")) return "windows";
  return "linux";
}
