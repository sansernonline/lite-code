import { describe, expect, it } from "vitest";
import { SHORTCUTS, shortcutForEvent, shortcutLabel } from "./shortcuts";
import type { Os } from "./nav";

const labels = (os: Os) => SHORTCUTS.map((s) => shortcutLabel(s.id, os));
const press = (key: string, mods: Partial<Record<"ctrlKey" | "metaKey" | "shiftKey" | "altKey", boolean>>) => ({
  key,
  ctrlKey: false,
  metaKey: false,
  shiftKey: false,
  altKey: false,
  ...mods,
});

describe("FR-UI-10_TC-UI-010_every_action_has_a_shortcut_and_labels_match_the_os", () => {
  it("should_list_the_14_shortcuts_of_the_mockup_plus_the_overview_panel", () => {
    expect(SHORTCUTS).toHaveLength(15);
    expect(new Set(SHORTCUTS.map((s) => s.id)).size).toBe(15);
  });

  it("should_give_the_five_main_actions_a_shortcut", () => {
    const ids = SHORTCUTS.map((s) => s.id);

    expect(ids).toEqual(expect.arrayContaining(["palette", "model", "send", "stop", "rail"]));
  });

  it("should_show_ctrl_labels_on_windows", () => {
    expect(shortcutLabel("palette", "windows")).toBe("Ctrl K");
    expect(shortcutLabel("send-direct", "windows")).toBe("Ctrl Shift Enter");
    expect(shortcutLabel("overview", "windows")).toBe("Ctrl Alt O");
  });

  it("should_show_command_labels_on_mac", () => {
    expect(shortcutLabel("palette", "mac")).toBe("⌘ K");
    expect(shortcutLabel("overview", "mac")).toBe("⌘ Alt O");
  });
});

describe("FR-UI-10_TC-UI-053_windows_never_shows_command_and_mac_never_shows_ctrl", () => {
  it("should_have_no_command_symbol_in_any_windows_or_linux_label", () => {
    expect([...labels("windows"), ...labels("linux")].filter((l) => l.includes("⌘"))).toEqual([]);
  });

  it("should_have_no_ctrl_in_any_mac_label", () => {
    expect(labels("mac").filter((l) => l.includes("Ctrl"))).toEqual([]);
  });

  it("should_not_open_the_palette_on_win_k_but_open_it_on_ctrl_k", () => {
    expect(shortcutForEvent(press("k", { metaKey: true }), "windows")).toBeUndefined();
    expect(shortcutForEvent(press("k", { ctrlKey: true }), "windows")).toBe("palette");
  });

  it("should_not_open_the_palette_on_ctrl_k_on_mac", () => {
    expect(shortcutForEvent(press("k", { ctrlKey: true }), "mac")).toBeUndefined();
    expect(shortcutForEvent(press("K", { metaKey: true }), "mac")).toBe("palette");
  });

  it("should_tell_send_and_send_direct_apart_by_shift", () => {
    expect(shortcutForEvent(press("Enter", { ctrlKey: true }), "windows")).toBe("send");
    expect(shortcutForEvent(press("Enter", { ctrlKey: true, shiftKey: true }), "windows")).toBe("send-direct");
  });
});

describe("FR-UI-10_TC-UI-010_shortcuts_follow_the_physical_key_on_any_keyboard_layout", () => {
  it("should_open_the_palette_with_ctrl_k_while_the_thai_layout_is_on", () => {
    expect(shortcutForEvent({ ...press("า", { ctrlKey: true }), code: "KeyK" }, "windows")).toBe("palette");
  });

  it("should_toggle_the_overview_with_cmd_option_o_on_mac_where_option_types_a_symbol", () => {
    expect(shortcutForEvent({ ...press("ø", { metaKey: true, altKey: true }), code: "KeyO" }, "mac")).toBe("overview");
  });

  it("should_not_fire_when_neither_the_key_nor_the_physical_key_matches", () => {
    expect(shortcutForEvent({ ...press("า", { ctrlKey: true }), code: "KeyJ" }, "windows")).toBeUndefined();
  });
});
