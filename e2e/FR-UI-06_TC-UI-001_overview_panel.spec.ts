import { expect, test, type Page } from "@playwright/test";
import { shortcutLabel } from "../src/ui/shell/logic/shortcuts";
import { OS } from "./os";

const panel = (page: Page) => page.getByRole("complementary", { name: "ภาพรวม", exact: true });
const mini = (page: Page) => page.getByRole("complementary", { name: "แผงภาพรวม (ย่อ)" });
const icon = (page: Page) => page.getByRole("banner").getByRole("button", { name: "แผงภาพรวม" });

test.beforeEach(async ({ page }) => {
  await page.goto("/");
  await expect(page.getByRole("heading", { name: /วันนี้อยากให้ช่วยอะไร/ })).toBeVisible();
});

test("FR-UI-06_TC-UI-001_overview_panel_is_closed_at_first_and_the_top_bar_icon_opens_and_closes_it", async ({
  page,
}) => {
  await expect(panel(page)).toBeHidden();

  await icon(page).click();

  await expect(panel(page)).toBeVisible();
  await expect(icon(page)).toHaveAttribute("aria-pressed", "true");

  await icon(page).click();

  await expect(panel(page)).toBeHidden();
});

test("FR-UI-06_TC-UI-001_ctrl_alt_o_opens_and_closes_the_overview_panel", async ({ page }) => {
  await page.keyboard.press("ControlOrMeta+Alt+o");

  await expect(panel(page)).toBeVisible();
  await expect(panel(page).locator(".kbd")).toHaveText(shortcutLabel("overview", OS));

  await page.keyboard.press("ControlOrMeta+Alt+o");

  await expect(panel(page)).toBeHidden();
});

test("FR-UI-06_TC-UI-001_collapse_button_shrinks_the_panel_to_a_strip_and_the_strip_expands_it", async ({ page }) => {
  await icon(page).click();

  await panel(page).getByRole("button", { name: "ย่อแผงภาพรวม" }).click();

  await expect(panel(page)).toBeHidden();
  await expect(mini(page)).toBeVisible();

  await mini(page).getByRole("button", { name: "ขยายแผงภาพรวม" }).click();

  await expect(panel(page)).toBeVisible();
});

test("FR-UI-06_TC-UI-001_panel_state_open_closed_and_collapsed_is_kept_after_reload", async ({ page }) => {
  await icon(page).click();
  await page.reload();
  await expect(panel(page)).toBeVisible();

  await panel(page).getByRole("button", { name: "ย่อแผงภาพรวม" }).click();
  await page.reload();
  await expect(mini(page)).toBeVisible();

  await mini(page).getByRole("button", { name: "ขยายแผงภาพรวม" }).click();
  await icon(page).click();
  await page.reload();
  await expect(panel(page)).toBeHidden();
  await expect(mini(page)).toBeHidden();
});

test("FR-UI-06_TC-UI-001_overview_shows_the_hint_for_a_new_chat_and_the_work_for_the_open_conversation", async ({
  page,
}) => {
  await icon(page).click();

  await expect(panel(page)).toContainText("แชตนี้ยังไม่มีงานที่แตะไฟล์");
  await expect(panel(page)).toContainText("บริบท 0% · ฿0.00");

  await page
    .getByRole("navigation", { name: "เมนูหลัก" })
    .getByRole("region", { name: "ปักหมุด" })
    .getByText("ย้าย billing service ไป Rust")
    .click();

  await expect(panel(page).getByText("แผนการแก้")).toBeVisible();
  await expect(panel(page)).toContainText("รอคิว");
  await expect(panel(page)).toContainText("บริบท 12% · ฿2.10");
});
