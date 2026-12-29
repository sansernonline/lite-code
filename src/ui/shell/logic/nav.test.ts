import { describe, expect, it } from "vitest";
import { PAGE_CODES, PAGE_GROUPS, RAIL_FOOTER, RAIL_ITEMS, searchPages } from "./nav";
import { defaultSections, splitPinned, toggleSection } from "./sidebar";

const pageCount = () => PAGE_GROUPS.reduce((n, g) => n + g.pages.length, 0);

describe("FR-UI-01_TC-UI-001_sidebar_sections_collapse_and_default_rail", () => {
  it("should_start_with_overview_closed_and_projects_open", () => {
    expect(defaultSections()).toEqual({ overview: false, projects: true });
  });

  it("should_toggle_one_section_without_touching_the_other", () => {
    const next = toggleSection(defaultSections(), "projects");

    expect(next).toEqual({ overview: false, projects: false });
  });

  it("should_show_four_daily_items_then_more_and_settings_with_no_tools_group", () => {
    expect(RAIL_ITEMS.map((i) => i.id)).toEqual(["home", "run", "out", "acct"]);
    expect(RAIL_FOOTER.map((i) => i.label)).toEqual(["เพิ่มเติม", "ตั้งค่า"]);
  });
});

describe("FR-UI-07_D85_pinned_chats_group_replaces_page_stars", () => {
  it("should_move_pinned_chats_to_the_top_group_and_out_of_the_rest", () => {
    const chats = [
      { id: "a", title: "A", pinned: false },
      { id: "b", title: "B", pinned: true },
    ];

    const { pinned, rest } = splitPinned(chats);

    expect(pinned.map((c) => c.id)).toEqual(["b"]);
    expect(rest.map((c) => c.id)).toEqual(["a"]);
  });
});

describe("FR-UI-01_catalogue_matches_mockup_round_23", () => {
  it("should_hold_9_groups_and_39_pages_with_unique_ids", () => {
    const ids = PAGE_GROUPS.flatMap((g) => g.pages.map((p) => p.id));

    expect(PAGE_GROUPS).toHaveLength(9);
    expect(pageCount()).toBe(39);
    expect(new Set(ids).size).toBe(39);
  });

  it("should_keep_mockup_group_names_in_order", () => {
    expect(PAGE_GROUPS.map((g) => g.title)).toEqual([
      "คุยและสั่งงาน",
      "ดูว่างานไปถึงไหน",
      "ผลที่ได้จากงาน",
      "สอนและเสริมความสามารถ",
      "โมเดล บัญชี และโควตา",
      "ความปลอดภัยของเครื่อง",
      "เงินและประวัติ",
      "เครื่องและการเชื่อมต่อ",
      "ตั้งค่าและช่วยเหลือ",
    ]);
  });
});

describe("FR-UI-01_TC-UI-043_search_page_not_in_menu_shows_message", () => {
  it("should_show_message_with_the_query_and_no_groups_when_nothing_matches", () => {
    const result = searchPages("zzzz", "windows");

    expect(result.groups).toEqual([]);
    expect(result.emptyMessage).toBe("ไม่พบหน้าที่ตรงกับ “zzzz” — ลองคำสั้นลง หรือกด Ctrl K เพื่อค้นคำสั่งด้วย");
  });

  it("should_name_the_command_key_for_mac_in_the_message", () => {
    expect(searchPages("zzzz", "mac").emptyMessage).toContain("กด ⌘ K");
  });

  it("should_bring_all_pages_back_when_the_query_is_cleared", () => {
    const result = searchPages("  ", "windows");

    expect(result.emptyMessage).toBeUndefined();
    expect(result.groups).toBe(PAGE_GROUPS);
  });

  it("should_find_a_page_by_part_of_its_label_and_drop_empty_groups", () => {
    const result = searchPages("ความจำ", "windows");

    expect(result.groups).toEqual([{ title: "สอนและเสริมความสามารถ", pages: [{ id: "memory", label: "ความจำ" }] }]);
  });
});

describe("FR-EASE-08_the_codes_are_the_mockups_FRS_table", () => {
  it.each([
    ["settings", "FR-UI-03/04 · FR-DATA · FR-EASE-13 · FR-SRV-10"],
    ["new", "FR-EASE-02/03/04/12"],
    ["usage", "FR-OBS-02/03"],
    ["server", "FR-SRV-01/02/05/07"],
    ["devices", "FR-SRV-06/08"],
    ["unattended", "FR-SRV-11"],
    ["notify", "FR-SRV-12"],
  ])("%s shows %s", (page, code) => {
    expect(PAGE_CODES[page]).toBe(code);
  });
});
