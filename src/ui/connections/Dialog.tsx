import { useEffect, useRef, useState, type KeyboardEvent, type ReactNode } from "react";

type Props = { title: string; onClose: () => void; children: ReactNode };

const FOCUSABLE = "button:not(:disabled), input, select, textarea, [href]";

/** Keeps the focus inside while open and gives it back to what opened it. */
export function Dialog({ title, onClose, children }: Props) {
  const box = useRef<HTMLDivElement>(null);
  // Read while rendering: `autoFocus` moves the focus before any effect runs.
  const [opener] = useState(() => document.activeElement as HTMLElement | null);

  useEffect(() => {
    const dialog = box.current!;
    // Later, so a development double mount does not take the focus away from the open dialog.
    return () => queueMicrotask(() => !dialog.isConnected && opener?.focus());
  }, []);

  const onKeyDown = (e: KeyboardEvent) => {
    if (e.key === "Escape") {
      // The window's Escape shortcut would move the focus elsewhere.
      e.stopPropagation();
      return onClose();
    }
    if (e.key !== "Tab") return;
    const items = [...box.current!.querySelectorAll<HTMLElement>(FOCUSABLE)];
    const edge = e.shiftKey ? items[0] : items.at(-1);
    if (document.activeElement !== edge) return;
    e.preventDefault();
    (e.shiftKey ? items.at(-1) : items[0])?.focus();
  };

  return (
    <>
      <div className="scrim" onMouseDown={onClose} />
      <div
        ref={box}
        className="pop batch-dialog"
        role="dialog"
        aria-modal="true"
        aria-label={title}
        onKeyDown={onKeyDown}
      >
        <h3>{title}</h3>
        {children}
      </div>
    </>
  );
}
