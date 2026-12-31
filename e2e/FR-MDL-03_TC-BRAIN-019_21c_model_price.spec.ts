import { expect, test, type Page } from "@playwright/test";
import realModels from "../src/core/providers/connections/fixtures/openrouter-models.json" with { type: "json" };
import { addOllama, calls, fakeCore, input, rail, send, thread } from "./fake-app";

const CLOUD = "gpt-oss:120b-cloud";
const SHOTS = "../_to_delete/2026-12-31-row21";
// About 2,000 tokens.
const LONG = "a".repeat(8000);
const drawer = (page: Page) => page.getByRole("dialog", { name: /^ราคาโมเดลของ/ });
const row = (page: Page, model: string) => drawer(page).getByRole("listitem").filter({ hasText: model });

async function openPrices(page: Page) {
  await rail(page)
    .getByRole("button", { name: /^การเชื่อมต่อ:/ })
    .click();
  await page.getByRole("button", { name: /^ราคาโมเดลของ/ }).click();
}

async function typePrice(page: Page, priceIn: string, priceOut: string) {
  await drawer(page)
    .getByLabel(/^ขาเข้า/)
    .fill(priceIn);
  await drawer(page)
    .getByLabel(/^ขาออก/)
    .fill(priceOut);
  await page.keyboard.press("Enter");
}

async function askCloud(page: Page) {
  await rail(page).getByRole("button", { name: "แชตใหม่" }).click();
  await page.getByRole("button", { name: /^โมเดล ตอนนี้/ }).click();
  await page.getByRole("menuitemradio", { name: new RegExp(`^${CLOUD}`) }).click();
  await input(page).fill(LONG);
  await send(page).click();
}

for (const width of [1440, 1024]) {
  test(`FR-MDL-03_TC-BRAIN-019_a_price_set_by_hand_becomes_money_at_${width}`, async ({ page }) => {
    await page.setViewportSize({ width, height: 900 });
    await fakeCore(page, { models: ["llama3", CLOUD] });
    await addOllama(page);
    await askCloud(page);
    await expect(thread(page)).toContainText("ไม่ทราบราคา");

    await openPrices(page);
    await expect(row(page, "llama3")).toContainText("ฟรี · รันในเครื่องนี้");
    await expect(row(page, "llama3").getByRole("button")).toHaveCount(0);
    await expect(row(page, CLOUD)).toContainText("ไม่ทราบราคา");
    await row(page, CLOUD).getByRole("button", { name: "ใส่ราคา" }).click();
    await typePrice(page, "-1", "450");
    await expect(drawer(page).getByRole("alert")).toContainText("ไม่ติดลบ");
    await page.screenshot({ path: `${SHOTS}/price-form-${width}.png` });
    await typePrice(page, "90", "450");
    await expect(row(page, CLOUD)).toContainText("เข้า ฿90 · ออก ฿450 · คุณใส่เอง");
    await expect(row(page, CLOUD).getByRole("button", { name: "แก้ราคา" })).toBeFocused();
    await page.screenshot({ path: `${SHOTS}/price-set-${width}.png` });
    await page.keyboard.press("Escape");
    await page.screenshot({ path: `${SHOTS}/price-table-${width}.png` });

    await askCloud(page);
    await expect(thread(page)).toContainText(/≈ ฿0\.1\d/);
    await expect(thread(page)).not.toContainText("ไม่ทราบราคา");
    await page.screenshot({ path: `${SHOTS}/price-chat-${width}.png` });
  });
}

test("FR-MDL-03_a_price_set_by_hand_is_there_after_a_restart_and_can_be_cleared", async ({ page }) => {
  await fakeCore(page, { models: [CLOUD] });
  await addOllama(page);
  await openPrices(page);
  await row(page, CLOUD).getByRole("button").click();
  await typePrice(page, "0", "0");
  await expect(row(page, CLOUD)).toContainText("ฟรี · คุณใส่เอง");

  await page.reload();
  await openPrices(page);
  await expect(row(page, CLOUD)).toContainText("ฟรี · คุณใส่เอง");

  await row(page, CLOUD).getByRole("button", { name: "แก้ราคา" }).click();
  await drawer(page).getByRole("button", { name: "ล้างราคา" }).click();
  await expect(row(page, CLOUD)).toContainText("ไม่ทราบราคา");
});

test("FR-MDL-03_a_long_list_is_searched_and_a_failed_save_says_so", async ({ page }) => {
  const models = Array.from({ length: 60 }, (_, i) => `cloud-${i}`);
  await fakeCore(page, { models, fail: { model_price_set: "db_failed" } });
  await addOllama(page);
  await openPrices(page);
  await expect(drawer(page).getByRole("listitem")).toHaveCount(50);
  await expect(drawer(page)).toContainText("แสดง 50 จาก 60 ตัว");

  await drawer(page).getByLabel("ค้นหาโมเดล").fill("CLOUD-59");
  await expect(drawer(page).getByRole("listitem")).toHaveCount(1);
  await row(page, "cloud-59").getByRole("button").click();
  await typePrice(page, "1", "2");
  await expect(drawer(page).getByRole("alert")).toContainText("บันทึกราคาไม่สำเร็จ");
  expect(await calls(page)).toContain("model_price_set");
});

test("FR-MDL-03_models_that_all_run_here_have_no_price_to_set", async ({ page }) => {
  await fakeCore(page, { models: ["llama3"] });
  await addOllama(page);

  await expect(page.getByRole("button", { name: "ราคาโมเดลของ Ollama" })).toHaveCount(0);
});

const config = (page: Page, change: object) =>
  page.evaluate((next) => void Object.assign((window as any).__config, next), change);
const release = (page: Page) => page.evaluate(() => (window as any).__release());

test("FR-MDL-03_typed_prices_stay_while_a_test_reads_the_list_again", async ({ page }) => {
  await fakeCore(page, { models: [CLOUD] });
  await addOllama(page);
  await config(page, { held: ["connection_confirm"] });
  await page.getByRole("button", { name: "จัดการ Ollama" }).click();
  await page.getByRole("button", { name: "ทดสอบ Ollama" }).click();
  await openPrices(page);
  await row(page, CLOUD).getByRole("button").click();
  await drawer(page)
    .getByLabel(/^ขาเข้า/)
    .fill("90");

  await config(page, { held: ["model_places"] });
  await release(page);
  await expect(page.locator("table")).toContainText("กำลังค้นหา…");
  await expect(drawer(page).getByLabel(/^ขาเข้า/)).toHaveValue("90");

  await release(page);
  await expect(page.locator("table")).toContainText("1 ตัว");
  await expect(drawer(page).getByLabel(/^ขาเข้า/)).toHaveValue("90");

  await page.keyboard.press("Escape");
  await expect(page.getByRole("button", { name: "ราคาโมเดลของ Ollama" })).toBeFocused();
});

for (const width of [1440, 1024]) {
  test(`FR-MDL-03_prices_of_a_real_list_are_exact_and_stay_the_providers_at_${width}`, async ({ page }) => {
    await page.setViewportSize({ width, height: 900 });
    const more = Array.from({ length: 60 }, (_, i) => `other/model-${i}`);
    await fakeCore(page, {
      models: [...realModels.map((m) => m.id), ...more],
      prices: Object.fromEntries(realModels.map((m) => [m.id, m.pricing])),
    });
    await rail(page)
      .getByRole("button", { name: /^การเชื่อมต่อ:/ })
      .click();
    await page.getByRole("button", { name: "เริ่มตั้งค่า" }).click();
    const form = page.getByRole("dialog", { name: "ตั้งค่าการเชื่อมต่อเอง" });
    await form.getByLabel("ค่าสำเร็จรูป").selectOption("openrouter");
    await form.getByLabel(/^กุญแจ/).fill("test-key-abcdefgh9876");
    await form.getByRole("button", { name: "ทดสอบและบันทึก" }).click();
    await expect(form).toBeHidden();
    await openPrices(page);

    await expect(row(page, "openai/gpt-6.2-cyber")).toContainText(
      "เข้า ฿1,440 · ออก ฿7,200 · จากผู้ให้บริการ · ส่งตั้งแต่ 272,000 โทเค็นขึ้นไปแพงกว่านี้",
    );
    await expect(row(page, "google/lyria-4")).toContainText("ราคาไม่คงที่");
    await expect(row(page, "intellect-4:free")).toContainText("ฟรี · จากผู้ให้บริการ");
    await expect(drawer(page)).toContainText("เก็บเป็นดอลลาร์สหรัฐ");

    await row(page, "mistral-5-flash").getByRole("button").click();
    await page.screenshot({ path: `${SHOTS}/price-many-${width}.png` });
    await page.keyboard.press("Enter");
    await expect(drawer(page).locator("form")).toHaveCount(0);
    await expect(row(page, "mistral-5-flash")).toContainText("เข้า ฿3.024 · ออก ฿8.64 · จากผู้ให้บริการ");
    expect(await calls(page)).not.toContain("model_price_set");
  });
}

test("FR-MDL-03_a_tiny_cost_is_never_shown_as_nothing", async ({ page }) => {
  await fakeCore(page, { models: [CLOUD] });
  await addOllama(page);
  await openPrices(page);
  await row(page, CLOUD).getByRole("button").click();
  await typePrice(page, "0.1", "0.1");
  await page.keyboard.press("Escape");
  const tiny = "<฿0.01";

  await askCloud(page);
  await expect(thread(page)).toContainText(`≈ ${tiny}`);
  await page.keyboard.press("ControlOrMeta+Alt+o");
  await input(page).fill(LONG);
  const panel = page.getByRole("complementary");
  await expect(panel).toContainText(`ส่งรอบนี้ ≈ ${tiny}`);
  await page.screenshot({ path: `${SHOTS}/price-tiny.png` });

  await input(page).fill("งานเล็ก");
  await page.getByRole("button", { name: "ตัวเลือกเพิ่มเติม" }).click();
  await page.getByRole("button", { name: /^เลือกแผนงาน/ }).click();
  await expect(page.getByRole("region", { name: "ก่อนเริ่ม จะทำตามนี้" })).toContainText(`≈ ${tiny}`);
});
