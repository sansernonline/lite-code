import { useEffect, useRef, type ReactNode } from "react";

type Item = { id: string; title: string; sub: string; detail?: ReactNode };
type Props = {
  title: string;
  intro: ReactNode;
  items: Item[];
  confirmLabel: string;
  isDanger?: boolean;
  onCancel: () => void;
  onConfirm: () => void;
};

export function BatchDialog({ title, intro, items, confirmLabel, isDanger, onCancel, onConfirm }: Props) {
  const cancel = useRef<HTMLButtonElement>(null);
  useEffect(() => cancel.current?.focus(), []);

  return (
    <>
      <div className="scrim" onMouseDown={onCancel} />
      <div
        className="pop batch-dialog"
        role="dialog"
        aria-label={title}
        onKeyDown={(e) => e.key === "Escape" && onCancel()}
      >
        <h3>{title}</h3>
        <p>{intro}</p>
        <ul className="batch-list">
          {items.map((i) => (
            <li key={i.id}>
              <b>{i.title}</b>
              <small>{i.sub}</small>
              {i.detail}
            </li>
          ))}
        </ul>
        <div className="batch-actions">
          <button ref={cancel} type="button" className="btn ghost" onClick={onCancel}>
            ยกเลิก
          </button>
          <button
            type="button"
            className={isDanger ? "btn danger" : "btn pri"}
            onClick={(e) => e.detail <= 1 && onConfirm()}
          >
            {confirmLabel}
          </button>
        </div>
      </div>
    </>
  );
}
