import { appendFileSync, mkdirSync } from "node:fs";
import { join } from "node:path";

// Current user only; Windows ignores POSIX modes (the per-user app data folder comes with the data-dir row).
const DIR_MODE = 0o700;
const FILE_MODE = 0o600;

// Daily file; rotation and retention (LOG-standards 30 days) come with the data-dir row.
export function createFileSink(dir: string, now: () => Date = () => new Date()) {
  return (line: string) => {
    mkdirSync(dir, { recursive: true, mode: DIR_MODE });
    const day = now().toISOString().slice(0, 10).replaceAll("-", "");
    appendFileSync(join(dir, `app-${day}.log`), `${line}\n`, { mode: FILE_MODE });
  };
}
