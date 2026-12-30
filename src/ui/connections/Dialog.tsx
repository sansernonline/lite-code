import { useEffect, useRef, useState, type KeyboardEvent, type ReactNode } from "react";

type Props = {
  title: string;
  onClose: () => void;
  /** A panel on the right edge, with its own close button. */
  isDrawer?: boolean;
  /** Added to the panel's own class. */
  className?: string;
  children: ReactNode;
};

const FOCUSABLE = "button:not(:disabled), input, select, textarea, [href]";

/** Keeps the focus inside while open and gives it back to what opened it. */
export function Dialog({ title, onClose, isDrawer, className = "", children }: Props) {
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
    const at = document.activeElement!;
    const isBefore = (item: HTMLElement) => at.compareDocumentPosition(item) & Node.DOCUMENT_POSITION_PRECEDING;
    // Back from text above the first control leads out of the dialog too.
    if (e.shiftKey ? items.some(isBefore) : at !== items.at(-1)) return;
    e.preventDefault();
    (e.shiftKey ? items.at(-1) : items[0])?.focus();
  };

  return (
    <>
      <div className="scrim" onMouseDown={onClose} />
      <div
        ref={box}
        className={`pop ${isDrawer ? "r14-drawer" : "batch-dialog"} ${className}`.trim()}
        role="dialog"
        aria-modal="true"
        aria-label={title}
        onKeyDown={onKeyDown}
      >
        {isDrawer ? (
          <>
            <div className="dh">
              <b>{title}</b>
              <button type="button" className="r6-ib" aria-label="ปิด" autoFocus onClick={onClose}>
                ✕
              </button>
            </div>
            <div className="db">{children}</div>
          </>
        ) : (
          <>
            <h3>{title}</h3>
            {children}
          </>
        )}
      </div>
    </>
  );
}
