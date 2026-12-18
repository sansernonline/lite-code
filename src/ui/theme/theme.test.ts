import { describe, expect, it } from "vitest";
import { createThemeController, themeCommand, hasThemeControl, type Theme } from "./theme";

const setup = (stored?: unknown, osDark = false) => {
  const store = new Map<string, unknown>(stored === undefined ? [] : [["ui.theme", stored]]);
  const applied: string[] = [];
  let listener: (() => void) | undefined;
  const media = {
    matches: osDark,
    addEventListener: (_: "change", fn: () => void) => (listener = fn),
    removeEventListener: () => (listener = undefined),
  };
  const controller = createThemeController({
    storage: { get: (k) => store.get(k), set: (k, v) => void store.set(k, v) },
    media,
    apply: (resolved) => applied.push(resolved),
  });
  const osChangesTo = (dark: boolean) => {
    media.matches = dark;
    listener?.();
  };
  return { controller, store, applied, osChangesTo };
};

describe("FR-UI-03_TC-UI-003_switch_light_dark_system_instantly", () => {
  it("applies each of the three values at once and toggles from the command", () => {
    const { controller, applied } = setup();

    controller.setTheme("light");
    controller.setTheme("dark");
    controller.setTheme("system");
    themeCommand.run(controller);

    expect(applied).toEqual(["light", "light", "dark", "light", "dark"]);
  });
});

describe("FR-UI-03_TC-UI-019_system_theme_follows_os_live", () => {
  it("follows the OS only while the choice is system", () => {
    const { controller, applied, osChangesTo } = setup();

    osChangesTo(true);
    osChangesTo(false);
    controller.setTheme("dark");
    osChangesTo(true);
    osChangesTo(false);
    controller.setTheme("system");

    expect(applied).toEqual(["light", "dark", "light", "dark", "light"]);
  });
});

describe("FR-UI-03_TC-UI-020_choice_remembered_default_system", () => {
  it("defaults to system, saves each choice and restores it on the next start", () => {
    const first = setup();
    expect(first.controller.getTheme()).toBe("system");

    const restored: Theme[] = [];
    for (const choice of ["dark", "light", "system"] as const) {
      first.controller.setTheme(choice);
      restored.push(setup(first.store.get("ui.theme")).controller.getTheme());
    }

    expect(restored).toEqual(["dark", "light", "system"]);
  });
});

describe("FR-UI-03_TC-UI-021_theme_control_only_in_settings_and_palette", () => {
  it("registers the command for settings and Ctrl K, none for rail or chat header", () => {
    const places = ["settings", "command-palette", "rail", "chat-header", "top-bar"] as const;

    const found = places.filter(hasThemeControl);

    expect(found).toEqual(["settings", "command-palette"]);
  });
});

describe("FR-UI-03_TC-UI-045_invalid_stored_value_falls_back_to_system", () => {
  it("uses system for an unknown value and follows the OS", () => {
    const { controller, applied } = setup("sepia", true);

    expect(controller.getTheme()).toBe("system");
    expect(applied).toEqual(["dark"]);
  });
});
