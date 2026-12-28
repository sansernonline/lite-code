import { useEffect, useRef, useState, type ReactNode } from "react";

export type PickItem = { id: string; label: string; hint?: string; icon?: ReactNode };
type Props = {
  name: string;
  current: string;
  items: PickItem[];
  icon?: ReactNode;
  onPick: (id: string) => void;
  isIconOnly?: boolean;
};

// A chip that opens a small radio menu above it; Esc and outside clicks close it.
export function Picker({ name, current, items, icon, onPick, isIconOnly }: Props) {
  const [isOpen, setIsOpen] = useState(false);
  const box = useRef<HTMLDivElement>(null);
  const active = items.find((i) => i.id === current) ?? items[0];

  useEffect(() => {
    if (!isOpen) return;
    const onDown = (e: MouseEvent) => {
      if (!box.current?.contains(e.target as Node)) setIsOpen(false);
    };
    document.addEventListener("mousedown", onDown);
    return () => document.removeEventListener("mousedown", onDown);
  }, [isOpen]);

  const onKeyDown = (e: React.KeyboardEvent) => {
    if (e.key !== "Escape" || !isOpen) return;
    e.stopPropagation();
    setIsOpen(false);
  };

  return (
    <div className="cwrap" ref={box} onKeyDown={onKeyDown}>
      <button
        type="button"
        className="btn ghost ag-pill"
        aria-haspopup="menu"
        aria-expanded={isOpen}
        aria-label={`${name} ตอนนี้ ${active.label}`}
        title={isIconOnly ? `${name}: ${active.label}` : undefined}
        onClick={() => setIsOpen((o) => !o)}
      >
        {icon}
        {!isIconOnly && active.label}
        <span className="chev down" aria-hidden="true" />
      </button>
      {isOpen && (
        <div className="cpop" role="menu" aria-label={name}>
          {items.map((item) => (
            <button
              key={item.id}
              type="button"
              role="menuitemradio"
              aria-checked={item.id === current}
              className="ag-mi"
              onClick={() => {
                onPick(item.id);
                setIsOpen(false);
              }}
            >
              {item.icon}
              <span>
                <b>{item.label}</b>
                {item.hint && <small>{item.hint}</small>}
              </span>
            </button>
          ))}
        </div>
      )}
    </div>
  );
}
