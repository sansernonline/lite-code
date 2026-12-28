/** After a decision made here the focus goes to the next request, never onto a button. */
import { useEffect, useRef } from "react";

/** The next request takes the place of the decided one, so the page stays still while the start of it is in view. */
function focusInPlace(target: HTMLElement | null, page: HTMLElement | null) {
  if (!target || !page) return target?.focus();
  const { top } = target.getBoundingClientRect();
  const view = page.getBoundingClientRect();
  target.focus({ preventScroll: top >= view.top && top < view.bottom });
}

export function useFocusNext(ids: string[]) {
  const wanted = useRef<number | null>(null);
  const shown = ids.join();
  useEffect(() => {
    if (wanted.current === null) return;
    const cards = document.querySelectorAll<HTMLElement>("[data-request]");
    const next = cards[Math.min(wanted.current, cards.length - 1)] ?? document.getElementById("cin");
    wanted.current = null;
    const page = document.querySelector<HTMLElement>("main");
    focusInPlace(next ?? page, page);
  }, [shown]);
  return (decided: string) => void (wanted.current = Math.max(ids.indexOf(decided), 0));
}
