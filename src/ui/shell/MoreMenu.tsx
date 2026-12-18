import { useState } from "react";
import { searchPages, type Os } from "./logic/nav";

type Props = { os: Os; current: string; onPick: (id: string) => void; onClose: () => void };

export function MoreMenu({ os, current, onPick, onClose }: Props) {
  const [query, setQuery] = useState("");
  const { groups, emptyMessage } = searchPages(query, os);
  const first = groups[0]?.pages[0];

  return (
    <>
      <div className="scrim" onMouseDown={onClose} />
      <div className="pop more-menu" role="dialog" aria-label="หน้าทั้งหมด">
        <input
          autoFocus
          type="search"
          className="more-search"
          placeholder="ค้นหาหน้า…"
          aria-label="ค้นหาหน้า"
          value={query}
          onChange={(e) => setQuery(e.target.value)}
          onKeyDown={(e) => e.key === "Enter" && first && onPick(first.id)}
        />
        {emptyMessage && (
          <p className="hint" role="status">
            {emptyMessage}
          </p>
        )}
        {groups.map((g) => (
          <section key={g.title}>
            <h4>{g.title}</h4>
            {g.pages.map((p) => (
              <button
                key={p.id}
                type="button"
                className="r20-mi"
                aria-current={p.id === current}
                onClick={() => onPick(p.id)}
              >
                {p.label}
              </button>
            ))}
          </section>
        ))}
      </div>
    </>
  );
}
