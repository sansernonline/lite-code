/**
 * A request that leaves puts another one under the pointer and the keyboard. A press counts only for
 * a request that has been on screen for a moment, so no double press decides one nobody has read.
 */
import { useEffect, useRef, useState } from "react";

export const SETTLE_MS = 600;

type Press = { drawnAt: number | null; now: number; detail: number };
export const acceptsPress = ({ drawnAt, now, detail }: Press) =>
  detail <= 1 && drawnAt !== null && now - drawnAt >= SETTLE_MS;

/** A held key must not press a button again and again. */
export function ignoreRepeat(event: { repeat: boolean; key: string; preventDefault: () => void }) {
  if (event.repeat && (event.key === "Enter" || event.key === " ")) event.preventDefault();
}

/** `spot` changes whenever another request, or another place on screen, is under these buttons. */
export function usePressGuard(spot: string) {
  const drawnAt = useRef<number | null>(null);
  const [readySpot, setReadySpot] = useState<string | null>(null);
  useEffect(() => {
    drawnAt.current = null;
    let timer: ReturnType<typeof setTimeout>;
    let frame = requestAnimationFrame(() => {
      frame = requestAnimationFrame(() => {
        drawnAt.current = performance.now();
        timer = setTimeout(() => setReadySpot(spot), SETTLE_MS);
      });
    });
    return () => {
      cancelAnimationFrame(frame);
      clearTimeout(timer);
    };
  }, [spot]);
  const accepts = (event: { detail: number }) =>
    acceptsPress({ drawnAt: drawnAt.current, now: performance.now(), detail: event.detail });
  return { accepts, notReady: readySpot === spot ? undefined : true };
}
