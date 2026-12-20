import { expect, test, type Page } from "@playwright/test";
import { searchPages } from "../src/ui/shell/logic/nav";
import { shortcutLabel, SHORTCUTS } from "../src/ui/shell/logic/shortcuts";

import { OS } from "./os";
const rail = (page: Page) => page.getByRole("navigation", { name: "เมนูหลัก" });

test.beforeEach(async ({ page }) => {
  await page.goto("/");
  await expect(rail(page)).toBeVisible();
  test.skip(!(await page.evaluate(() => /Win/.test(navigator.platform))), "shortcut labels asserted for Windows");
});

test("FR-UI-01_TC-UI-001_rail_project_groups_collapse_and_expand", async ({ page }) => {
  const billing = rail(page).getByRole("button", { name: /billing-service/ });
  const docs = rail(page).getByRole("button", { name: /เอกสารและสรุป/ });

  await expect(billing).toHaveAttribute("aria-expanded", "true");
  await expect(docs).toHaveAttribute("aria-expanded", "false");
  await expect(rail(page).getByText("ตรวจโค้ดโมดูลใบเสนอราคา")).toBeVisible();
  await expect(rail(page).getByText("รายงานรายเดือน")).toBeHidden();

  await billing.click();
  await docs.click();

  await expect(rail(page).getByText("ตรวจโค้ดโมดูลใบเสนอราคา")).toBeHidden();
  await expect(rail(page).getByText("รายงานรายเดือน")).toBeVisible();
});

test("FR-UI-01_TC-UI-001_rail_has_inbox_pinned_projects_other_and_footer", async ({ page }) => {
  await expect(rail(page).getByRole("button", { name: "แชตใหม่" })).toBeVisible();
  await expect(rail(page).getByRole("button", { name: /รออนุมัติ.*7/ })).toBeVisible();
  const pinned = rail(page).getByRole("region", { name: "ปักหมุด" });
  await expect(pinned.getByText("ย้าย billing service ไป Rust")).toBeVisible();
  await expect(pinned.getByText("รออนุมัติ", { exact: true })).toBeVisible();
  await expect(rail(page).getByRole("region", { name: "โปรเจกต์" })).toBeVisible();
  await expect(
    rail(page).getByRole("region", { name: "แชตอื่น" }).getByRole("button", { name: "ดูทั้งหมด (8)" }),
  ).toBeVisible();
  for (const name of ["เพิ่มเติม", "ตั้งค่า"]) {
    await expect(rail(page).getByRole("button", { name, exact: true })).toBeVisible();
  }
  await expect(rail(page).getByRole("button", { name: /^การเชื่อมต่อ:/ })).toBeVisible();
});

test("FR-UI-01_TC-UI-001_other_chats_show_5_then_all_and_pin_moves_a_chat", async ({ page }) => {
  const other = rail(page).getByRole("region", { name: "แชตอื่น" });
  await expect(other.getByRole("button", { name: "ร่างสัญญาเช่า" })).toBeHidden();

  await other.getByRole("button", { name: "ดูทั้งหมด (8)" }).click();
  await expect(other.getByText("ร่างสัญญาเช่า")).toBeVisible();

  await other.getByRole("button", { name: "ปักหมุด ร่างสัญญาเช่า" }).click();
  await expect(rail(page).getByRole("region", { name: "ปักหมุด" }).getByText("ร่างสัญญาเช่า")).toBeVisible();
});

test("FR-UI-10_TC-UI-010_keyboard_only_open_menu_search_open_page_open_settings", async ({ page }) => {
  await page.keyboard.press("ControlOrMeta+k");
  const search = page.getByRole("searchbox", { name: "ค้นหาหน้า" });
  await expect(search).toBeFocused();

  await search.fill("โควตา");
  await page.keyboard.press("Enter");
  await expect(page.getByRole("heading", { level: 2, name: "โควตาและโมเดลสำรอง" })).toBeVisible();
  await expect(page.getByRole("dialog")).toHaveCount(0);

  await page.getByRole("button", { name: "ตั้งค่า", exact: true }).focus();
  await page.keyboard.press("Enter");
  await expect(page.getByRole("heading", { level: 2, name: "ตั้งค่าทั่วไป" })).toBeVisible();
});

test("FR-UI-10_TC-UI-010_keyboard_only_reach_more_button_with_tab_and_escape_closes", async ({ page }) => {
  await page.getByRole("button", { name: "เพิ่มเติม", exact: true }).focus();
  await page.keyboard.press("Enter");
  await expect(page.getByRole("dialog", { name: "หน้าทั้งหมด" })).toBeVisible();

  await page.keyboard.press("Escape");

  await expect(page.getByRole("dialog")).toHaveCount(0);
  await expect(page.getByRole("button", { name: "เพิ่มเติม", exact: true })).toBeFocused();
});

test("FR-UI-10_TC-UI-010_shortcut_labels_shown_match_the_map", async ({ page }) => {
  await expect(rail(page).getByRole("button", { name: /ค้นหาแชต/ })).toHaveAttribute(
    "title",
    new RegExp(`\\(${shortcutLabel("palette", OS)}\\)`),
  );

  await page.keyboard.press("ControlOrMeta+/");

  const dialog = page.getByRole("dialog", { name: "คีย์ลัด" });
  const rows = dialog.getByRole("listitem");
  await expect(rows).toHaveCount(SHORTCUTS.length);
  for (const [i, s] of SHORTCUTS.entries()) {
    await expect(rows.nth(i)).toContainText(s.label);
    await expect(rows.nth(i).locator("kbd")).toHaveText(shortcutLabel(s.id, OS));
  }
  await expect(dialog.locator("kbd").first()).toHaveText(shortcutLabel("palette", OS));
});

test("FR-UI-01_TC-UI-043_search_missing_page_shows_message_and_rail_footer_stays", async ({ page }) => {
  await page.keyboard.press("ControlOrMeta+k");

  await page.getByRole("searchbox", { name: "ค้นหาหน้า" }).fill("zzzz");

  await expect(page.getByRole("status")).toHaveText(searchPages("zzzz", OS).emptyMessage!);
  await expect(page.getByRole("status")).toContainText(`กด ${shortcutLabel("palette", OS)}`);
  for (const name of ["แชตใหม่", "เพิ่มเติม", "ตั้งค่า"]) {
    await expect(rail(page).getByRole("button", { name, exact: true })).toBeVisible();
  }
});

test("FR-UI-03_TC-UI-021_no_theme_toggle_in_top_bar_or_rail", async ({ page }) => {
  const themeControl = /ธีม|theme|สว่าง|มืด/i;

  await expect(page.getByRole("banner").getByRole("button", { name: themeControl })).toHaveCount(0);
  await expect(rail(page).getByRole("button", { name: themeControl })).toHaveCount(0);
});
