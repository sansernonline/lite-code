import { loadPresets } from "./preset";
import type { PresetFile } from "./preset";
import type { Preset } from "./types";

const files = import.meta.glob("../../../config/providers/*.preset.json", {
  query: "?raw",
  import: "default",
  eager: true,
}) as Record<string, string>;

/** Presets shipped with the app: every `*.preset.json` in src/config/providers. */
export function bundledPresets(): Preset[] {
  return loadPresets(Object.entries(files).map(([name, content]) => ({ name, content }))).presets;
}

/** Presets the user dropped in: they add providers but never replace a bundled one (no hijacking `openai`). */
export function loadUserPresets(userFiles: PresetFile[]) {
  return loadPresets(
    userFiles,
    bundledPresets().map((p) => p.id),
  );
}
