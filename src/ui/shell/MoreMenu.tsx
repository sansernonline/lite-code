import { useState } from "react";
import { searchPages, type Os } from "./logic/nav";
import { THEME_CHOICES } from "../settings/SettingsPage";
import type { Theme } from "../theme/theme";

type Props = {
  os: Os;
  current: string;
  onPick: (id: string) => void;
  onTheme: (theme: Theme) => void;
  onClose: () => void;
};

const THEME_COMMANDS = THEME_CHOICES.map((c) => ({ ...c, text: `ธีม: ${c.label}` }));

export function MoreMenu({ os, current, onPick, onTheme, onClose }: Props) {
  const [query, setQuery] = useState("");
  const search = searchPages(query, os);
  const words = query.toLowerCase().split(/\s+/).filter(Boolean);
  const commands = THEME_COMMANDS.filter((c) => words.every((w) => `${c.text} theme`.toLowerCase().includes(w)));
  const { groups } = search;
  const emptyMessage = commands.length ? undefined : search.emptyMessage;
  const first = groups[0]?.pages[0];
  const onEnter = () => (first ? onPick(first.id) : commands[0] && onTheme(commands[0].id));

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
          onKeyDown={(e) => {
            if (e.key !== "Enter") return;
            // Closing moves the focus to the button that opens this menu, which the same key would press.
            e.preventDefault();
            onEnter();
          }}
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
        {commands.length > 0 && (
          <section>
            <h4>คำสั่ง</h4>
            {commands.map((c) => (
              <button key={c.id} type="button" className="r20-mi" onClick={() => onTheme(c.id)}>
                {c.text}
              </button>
            ))}
          </section>
        )}
      </div>
    </>
  );
}
