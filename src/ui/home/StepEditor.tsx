import { useLayoutEffect, useRef } from "react";
import type { Step } from "./styles";

/** The steps as inputs, moved and removed by buttons so the keyboard can do all of it. */
export function StepEditor({ steps, onChange }: { steps: Step[]; onChange: (next: Step[]) => void }) {
  // What takes the focus after a change: a moved or removed row would otherwise drop it.
  const next = useRef("");
  useLayoutEffect(() => {
    if (next.current) document.getElementById(next.current)?.focus();
    next.current = "";
  }, [steps]);
  const change = (to: Step[], focus: string) => {
    next.current = focus;
    onChange(to);
  };
  const move = (from: number, by: number, button: string) => {
    const to = [...steps];
    const [moved] = to.splice(from, 1);
    to.splice(from + by, 0, moved);
    change(to, `${button}-${moved.id}`);
  };
  const remove = (at: number) => {
    const to = steps.filter((_, i) => i !== at);
    const neighbour = to[Math.min(at, to.length - 1)];
    change(to, neighbour ? `del-${neighbour.id}` : "plan-add");
  };
  const add = () => {
    const id = crypto.randomUUID();
    change([...steps, { id, text: "" }], `text-${id}`);
  };
  return (
    <>
      <ol>
        {steps.map((s, i) => (
          <li key={s.id}>
            <div className="stepedit">
              <input
                id={`text-${s.id}`}
                className="inp"
                aria-label={`ขั้นที่ ${i + 1}`}
                value={s.text}
                onChange={(e) =>
                  onChange(steps.map((each) => (each === s ? { id: s.id, text: e.target.value } : each)))
                }
              />
              <button
                id={`up-${s.id}`}
                type="button"
                className="btn sm ghost"
                aria-label={`เลื่อนขั้นที่ ${i + 1} ขึ้น`}
                aria-disabled={i === 0}
                onClick={() => i > 0 && move(i, -1, "up")}
              >
                ↑
              </button>
              <button
                id={`down-${s.id}`}
                type="button"
                className="btn sm ghost"
                aria-label={`เลื่อนขั้นที่ ${i + 1} ลง`}
                aria-disabled={i === steps.length - 1}
                onClick={() => i < steps.length - 1 && move(i, 1, "down")}
              >
                ↓
              </button>
              <button
                id={`del-${s.id}`}
                type="button"
                className="btn sm ghost"
                aria-label={`ลบขั้นที่ ${i + 1}`}
                onClick={() => remove(i)}
              >
                ลบ
              </button>
            </div>
          </li>
        ))}
      </ol>
      <div className="stepadd">
        <button id="plan-add" type="button" className="btn sm" onClick={add}>
          เพิ่มขั้น
        </button>
      </div>
    </>
  );
}
