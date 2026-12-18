import { SHORTCUTS, shortcutLabel } from "./logic/shortcuts";
import type { Os } from "./logic/nav";

export const KeysDialog = ({ os, onClose }: { os: Os; onClose: () => void }) => (
  <>
    <div className="scrim" onMouseDown={onClose} />
    <div className="pop keys-dialog" role="dialog" aria-label="คีย์ลัด">
      <h4>คีย์ลัด</h4>
      <ul>
        {SHORTCUTS.map((s) => (
          <li key={s.id}>
            <span>{s.label}</span>
            <kbd className="kbd">{shortcutLabel(s.id, os)}</kbd>
          </li>
        ))}
      </ul>
    </div>
  </>
);
