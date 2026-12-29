import { useEffect, useRef, useState, type ReactNode } from "react";

export type PickItem = { id: string; label: string; hint?: string; icon?: ReactNode };
type Props = {
  /** For a shortcut that opens it. */
  id?: string;
  name: string;
  current: string;
  items: PickItem[];
  icon?: ReactNode;
  onPick: (id: string) => void;
  isIconOnly?: boolean;
};

/** A small popup: Esc and outside clicks close it. */
export function usePopup() {
  const [isOpen, setIsOpen] = useState(false);
  const box = useRef<HTMLDivElement>(null);
  const trigger = useRef<HTMLButtonElement>(null);

  useEffect(() => {
    if (!isOpen) return;
    const onDown = (e: MouseEvent) => {
      if (!box.current?.contains(e.target as Node)) setIsOpen(false);
    };
    document.addEventListener("mousedown", onDown);
    return () => document.removeEventListener("mousedown", onDown);
  }, [isOpen]);

  /** The focus goes back to the button that opened it. */
  const close = () => {
    setIsOpen(false);
    trigger.current?.focus();
  };

  const onKeyDown = (e: React.KeyboardEvent) => {
    if (e.key !== "Escape" || !isOpen) return;
    e.stopPropagation();
    close();
  };
  return { isOpen, setIsOpen, close, box, trigger, onKeyDown };
}

/** For a shortcut or another page. `false`: the chat's model button is not on screen. */
export function openModelPicker() {
  const pick = document.getElementById("model-pick");
  if (!pick) return false;
  // The focus goes there so Tab and Esc work in the list.
  pick.focus();
  // Other menus close on a press outside them, which a scripted click is not.
  pick.dispatchEvent(new MouseEvent("mousedown", { bubbles: true }));
  pick.click();
  return true;
}

// A chip that opens a small radio menu above it.
export function Picker({ id, name, current, items, icon, onPick, isIconOnly }: Props) {
  const { isOpen, setIsOpen, close, box, trigger, onKeyDown } = usePopup();
  const active = items.find((i) => i.id === current) ?? items[0];

  return (
    <div className="cwrap" ref={box} onKeyDown={onKeyDown}>
      <button
        ref={trigger}
        id={id}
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
                close();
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
