export type Theme = "light" | "dark" | "system";
export type ResolvedTheme = "light" | "dark";
export type ThemeSurface = "settings" | "command-palette" | "rail" | "chat-header" | "top-bar";

const THEMES: readonly Theme[] = ["light", "dark", "system"];
const STORAGE_KEY = "ui.theme";

interface MediaQuery {
  matches: boolean;
  addEventListener(type: "change", listener: () => void): void;
  removeEventListener(type: "change", listener: () => void): void;
}

interface ThemeDeps {
  storage: { get(key: string): unknown; set(key: string, value: Theme): void };
  media: MediaQuery;
  apply: (resolved: ResolvedTheme) => void;
}

export interface ThemeController {
  getTheme(): Theme;
  getResolved(): ResolvedTheme;
  setTheme(theme: Theme): void;
  dispose(): void;
}

// D84: an unknown stored value means "system", never an error.
const parseTheme = (stored: unknown): Theme => (THEMES.includes(stored as Theme) ? (stored as Theme) : "system");

export function createThemeController({ storage, media, apply }: ThemeDeps): ThemeController {
  let theme = parseTheme(storage.get(STORAGE_KEY));
  const resolve = (): ResolvedTheme => (theme === "system" ? (media.matches ? "dark" : "light") : theme);
  const onOsChange = () => theme === "system" && apply(resolve());

  media.addEventListener("change", onOsChange);
  apply(resolve());

  return {
    getTheme: () => theme,
    getResolved: resolve,
    setTheme(next) {
      theme = next;
      storage.set(STORAGE_KEY, next);
      apply(resolve());
    },
    dispose: () => media.removeEventListener("change", onOsChange),
  };
}

// D22: the switch lives in settings and the Ctrl K palette only.
const THEME_SURFACES: readonly ThemeSurface[] = ["settings", "command-palette"];
export const hasThemeControl = (surface: ThemeSurface) => THEME_SURFACES.includes(surface);

export const themeCommand = {
  id: "settings.toggleTheme",
  label: "ตั้งค่า: สลับธีมสว่าง / มืด",
  surfaces: THEME_SURFACES,
  run: (controller: ThemeController) => controller.setTheme(controller.getResolved() === "dark" ? "light" : "dark"),
};
