/** After a decision made here the focus goes to the next request, never onto a button. */
import { useEffect, useRef } from "react";

export function useFocusNext(ids: string[]) {
  const wanted = useRef<number | null>(null);
  const shown = ids.join();
  useEffect(() => {
    if (wanted.current === null) return;
    const cards = document.querySelectorAll<HTMLElement>("[data-request]");
    const next = cards[Math.min(wanted.current, cards.length - 1)] ?? document.getElementById("cin");
    wanted.current = null;
    (next ?? document.querySelector<HTMLElement>("main"))?.focus();
  }, [shown]);
  return (decided: string) => void (wanted.current = Math.max(ids.indexOf(decided), 0));
}
