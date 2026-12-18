import { expect, test, type Page } from "@playwright/test";

const rail = (page: Page) => page.getByRole("navigation", { name: "เมนูหลัก" });
const theme = (page: Page) => page.locator("html");
const themeGroup = (page: Page) => page.getByRole("group", { name: "ธีม" });
const currencyGroup = (page: Page) => page.getByRole("group", { name: "สกุลเงิน" });
const rateInput = (page: Page) => page.getByLabel("อัตราแปลง (1 USD เท่ากับกี่บาท)");

async function openSettings(page: Page) {
  await rail(page).getByRole("button", { name: "ตั้งค่า" }).click();
  await expect(page.getByRole("heading", { name: "ตั้งค่าทั่วไป", level: 2 })).toBeVisible();
}

async function openAdvanced(page: Page) {
  await page.getByText("ตั้งค่าขั้นสูง").click();
}

async function pickTheme(page: Page, label: string) {
  await themeGroup(page).getByRole("button", { name: label }).click();
}

async function costInChat(page: Page) {
  await rail(page).getByRole("region", { name: "ปักหมุด" }).getByText("ย้าย billing service ไป Rust").click();
  return page.getByLabel("สถิติข้อความ").first();
}

test.beforeEach(async ({ page }) => {
  await page.goto("/");
  await expect(page.getByRole("heading", { name: /วันนี้อยากให้ช่วยอะไร/ })).toBeVisible();
});

test("FR-UI-03_TC-UI-003_theme_switches_between_light_dark_and_system_without_reload", async ({ page }) => {
  await page.evaluate(() => ((window as unknown as { marker: number }).marker = 1));
  await openSettings(page);

  await pickTheme(page, "มืด");
  await expect(theme(page)).toHaveAttribute("data-theme", "dark");
  await pickTheme(page, "สว่าง");
  await expect(theme(page)).toHaveAttribute("data-theme", "light");
  await pickTheme(page, "ตามระบบ");

  await expect(themeGroup(page).getByRole("button", { name: "ตามระบบ" })).toHaveAttribute("aria-pressed", "true");
  expect(await page.evaluate(() => (window as unknown as { marker: number }).marker)).toBe(1);
});

test("FR-UI-03_TC-UI-019_system_theme_follows_the_os_scheme_while_selected", async ({ page }) => {
  await openSettings(page);

  await page.emulateMedia({ colorScheme: "dark" });
  await expect(theme(page)).toHaveAttribute("data-theme", "dark");
  await page.emulateMedia({ colorScheme: "light" });

  await expect(theme(page)).toHaveAttribute("data-theme", "light");
});

test("FR-UI-03_TC-UI-019_fixed_theme_ignores_the_os_scheme", async ({ page }) => {
  await openSettings(page);
  await pickTheme(page, "สว่าง");

  await page.emulateMedia({ colorScheme: "dark" });

  await expect(theme(page)).toHaveAttribute("data-theme", "light");
});

test("FR-UI-03_TC-UI-020_first_run_is_system_and_the_choice_is_remembered_after_reload", async ({ page }) => {
  await openSettings(page);
  await expect(themeGroup(page).getByRole("button", { name: "ตามระบบ" })).toHaveAttribute("aria-pressed", "true");

  await pickTheme(page, "มืด");
  await page.reload();
  await openSettings(page);

  await expect(theme(page)).toHaveAttribute("data-theme", "dark");
  await expect(themeGroup(page).getByRole("button", { name: "มืด" })).toHaveAttribute("aria-pressed", "true");
});

test("FR-UI-03_TC-UI-021_theme_can_be_changed_in_settings_and_ctrl_k_only", async ({ page }) => {
  await expect(page.getByRole("button", { name: /ธีม/ })).toHaveCount(0);
  await expect(page.getByRole("group", { name: "ธีม" })).toHaveCount(0);

  await page.keyboard.press("ControlOrMeta+k");
  await page.getByRole("searchbox", { name: "ค้นหาหน้า" }).fill("ธีม");
  await page.getByRole("button", { name: "ธีม: มืด" }).click();

  await expect(theme(page)).toHaveAttribute("data-theme", "dark");
  await expect(page.getByRole("dialog", { name: "หน้าทั้งหมด" })).toHaveCount(0);
  await expect(page.getByRole("button", { name: /ธีม/ })).toHaveCount(0);
  await openSettings(page);
  await expect(themeGroup(page)).toBeVisible();
});

test("FR-UI-17_TC-UI-017_currency_changes_the_cost_in_chat_and_the_fx_note_is_visible", async ({ page }) => {
  await openSettings(page);
  await openAdvanced(page);
  await expect(page.getByRole("note")).toContainText("แสดงเป็นบาท (THB) · ค่าประมาณ แปลงที่อัตรา 1 USD = 36 THB");

  await currencyGroup(page).getByRole("button", { name: "ดอลลาร์ (USD)" }).click();
  await expect(page.getByRole("note")).toContainText("แสดงเป็นดอลลาร์ (USD)");
  await expect((await costInChat(page)).first()).toContainText("≈ $0.030");

  await openSettings(page);
  await openAdvanced(page);
  await currencyGroup(page).getByRole("button", { name: "บาท (THB)" }).click();
  await expect(await costInChat(page)).toContainText("≈ ฿1.10");
});

test("FR-UI-17_TC-UI-018_good_rate_applies_bad_rate_is_rejected_and_no_network_request_is_made", async ({ page }) => {
  const requests: string[] = [];
  page.on("request", (r) => requests.push(r.url()));
  await openSettings(page);
  await openAdvanced(page);

  await rateInput(page).fill("40");
  await rateInput(page).press("Enter");
  await expect(page.getByRole("note")).toContainText("1 USD = 40 THB");
  await expect(await costInChat(page)).toContainText("≈ ฿1.22");

  await openSettings(page);
  await openAdvanced(page);
  await currencyGroup(page).getByRole("button", { name: "ดอลลาร์ (USD)" }).click();
  await rateInput(page).fill("abc");
  await rateInput(page).press("Enter");

  await expect(page.getByRole("alert")).toHaveText("ใส่อัตราแปลงเป็นตัวเลขที่มากกว่า 0");
  await expect(page.getByRole("note")).toContainText("1 USD = 40 THB");
  await expect(await costInChat(page)).toContainText("≈ $0.030");
  expect(requests.filter((url) => !url.startsWith("http://127.0.0.1:1420/"))).toEqual([]);
  expect(requests.filter((url) => /rate|fx|exchange/i.test(new URL(url).pathname))).toEqual([]);
});

test("FR-UI-17_TC-UI-018_zero_and_negative_rates_are_rejected", async ({ page }) => {
  await openSettings(page);
  await openAdvanced(page);

  for (const bad of ["0", "-5", ""]) {
    await rateInput(page).fill(bad);
    await rateInput(page).press("Enter");
    await expect(page.getByRole("alert")).toBeVisible();
  }

  await expect(page.getByRole("note")).toContainText("1 USD = 36 THB");
});
