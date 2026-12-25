import { useCallback, useEffect, useState } from "react";

/** Runs `reload` each time the event fires on the window. */
export function useReloadOn(event: string, reload: () => void) {
  useEffect(() => {
    window.addEventListener(event, reload);
    return () => window.removeEventListener(event, reload);
  }, [event, reload]);
}

/** Reads again when `key` changes or on `reload`; an answer that arrives late is dropped. */
export function useLoad<T>(load: () => Promise<T>, key: string) {
  const [state, setState] = useState<{ data?: T; isFailed?: boolean }>({});
  const [round, setRound] = useState(0);
  useEffect(() => {
    let isCurrent = true;
    load().then(
      (data) => isCurrent && setState({ data }),
      () => isCurrent && setState({ isFailed: true }),
    );
    return () => void (isCurrent = false);
  }, [key, round]);
  return { ...state, reload: useCallback(() => setRound((n) => n + 1), []) };
}
