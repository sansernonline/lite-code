import type { Chip } from "./chip";

type Props = Chip & { onOpen: () => void };

const DOT: Record<NonNullable<Chip["tone"]>, string> = { ok: "r9-dot", warn: "r9-dot re", none: "r9-dot none" };

export const ConnectionChip = ({ name, status, tone = "ok", onOpen }: Props) => (
  <button type="button" className="r9-cc" aria-label={`การเชื่อมต่อ: ${name} · ${status}`} onClick={onOpen}>
    <span className={DOT[tone]} aria-hidden="true" />
    <b>{name}</b>
    <span>{status}</span>
  </button>
);
