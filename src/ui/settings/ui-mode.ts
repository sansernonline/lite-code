import { createStore } from "../store";

export type UiMode = "easy" | "expert";
const KEY = "ui.mode";

// Stored text is outside input: anything else is the easy mode.
export const uiMode = createStore<{ mode: UiMode }>({
  mode: globalThis.localStorage?.getItem(KEY) === "expert" ? "expert" : "easy",
});

export function setUiMode(mode: UiMode) {
  localStorage.setItem(KEY, mode);
  uiMode.set({ mode });
}
