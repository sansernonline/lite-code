import { expect, test, type Page } from "@playwright/test";
import { addOllama, fakeCore, input, rail, send, thread } from "./fake-app";

// The mockup's OPTS, in its order.
const ITEMS = [
  "เทียบคำตอบหลายโมเดล",
  "เลือกแผนงานก่อนเริ่ม",
  "ตั้งงานทำซ้ำ (Loop)",
  "ให้หลายผู้ช่วยทำพร้อมกัน (Swarm)",
  "ปรับพารามิเตอร์ของแชตนี้",
  "Preset ของแชต",
  "ทักษะที่เปิดใช้ (Skills)",
  "เครื่องมือเสริม (MCP)",
  "ความจำ",
  "ตั้งค่า Mini Brain",
  "โมเดลสำรองเมื่อโควตาหมด",
  "ดูรายละเอียดระดับความระวัง",
  "ไฟล์และโฟลเดอร์ที่อนุญาต",
  "กฎอนุญาตคำสั่ง",
  "ตั้งเพดานค่าใช้จ่าย",
  "ดูค่าใช้จ่ายละเอียด",
  "ดูบันทึกกิจกรรม",
];
const WORKING: Record<string, string> = {
  เลือกแผนงานก่อนเริ่ม: "เลือกแผนงานก่อนเริ่ม",
  ความจำ: "ความจำ",
  "ตั้งค่า Mini Brain": "Mini Brain",
  ดูรายละเอียดระดับความระวัง: "ระดับความระวัง",
  ไฟล์และโฟลเดอร์ที่อนุญาต: "โฟลเดอร์และสิทธิ์ไฟล์",
  กฎอนุญาตคำสั่ง: "กฎอนุญาตคำสั่ง",
};
const SETTINGS_CODE = "FR-UI-03/04 · FR-DATA · FR-EASE-13 · FR-SRV-10";

async function open(page: Page) {
  await fakeCore(page, { brain: {}, models: ["llama3", "ministral-3:3b"] });
  await addOllama(page);
  await newChat(page);
}
const newChat = (page: Page) => rail(page).getByRole("button", { name: "แชตใหม่" }).click();
async function say(page: Page, text: string, replies = 1) {
  await input(page).fill(text);
  await send(page).click();
  await expect(thread(page).getByText("สวัสดีจากโมเดลจริง")).toHaveCount(replies);
}
const modelButton = (page: Page) => page.getByRole("button", { name: /^โมเดล ตอนนี้/ });
const options = (page: Page) => page.getByRole("button", { name: "ตัวเลือกเพิ่มเติม" });
const menu = (page: Page) => page.getByRole("dialog", { name: "ตัวเลือกเพิ่มเติม" });
const items = (page: Page) => menu(page).locator("button.ag-mi");
const names = async (page: Page) =>
  (await items(page).locator("b").allTextContents()).map((t) => t.replace("ข้อเสนอ", "").trim());
const openSettings = (page: Page) => rail(page).getByRole("button", { name: "ตั้งค่า", exact: true }).click();
const level = (page: Page) => page.getByLabel("ระดับรายละเอียด");
const crumb = (page: Page) => page.getByRole("main").locator(".crumb");

async function allPages(page: Page) {
  await rail(page).getByRole("button", { name: "เพิ่มเติม" }).click();
  const labels = await page.getByRole("dialog", { name: "หน้าทั้งหมด" }).getByRole("button").allTextContents();
  await page.keyboard.press("Control+k");
  await page.locator(".scrim").click({ position: { x: 5, y: 5 } });
  return labels;
}

async function trace(page: Page) {
  const panel = page.getByRole("complementary", { name: "ภาพรวม" });
  const toggle = page.getByRole("banner").getByRole("button", { name: "แผงภาพรวม" });
  if ((await toggle.getAttribute("aria-pressed")) !== "true") await toggle.click();
  await panel.getByRole("button", { name: "รายละเอียด" }).click();
  await panel.getByText("ร่องรอยของข้อความนี้").click();
  return panel;
}

test("FR-EASE-03_TC-EASE-003_the_first_screen_has_one_box_and_ctrl_m_changes_the_route", async ({ page }) => {
  await open(page);
  const composer = page.locator(".hcomp");
  await expect(modelButton(page)).toContainText("llama3 · Ollama");
  await expect(composer.locator(".cbox")).toHaveCount(1);
  await expect(composer.locator(".brainline")).toHaveCount(0);
  await expect(composer).not.toContainText("฿");
  await expect(composer).not.toContainText("บริบท");

  await input(page).focus();
  await page.keyboard.press("Control+m");

  const choices = page.getByRole("menu", { name: "โมเดล" }).getByRole("menuitemradio");
  await expect(choices).toHaveCount(2);
  for (const choice of await choices.all()) {
    await expect(choice).toContainText("· Ollama");
    await expect(choice).toContainText("ในเครื่อง");
  }
  await page.keyboard.press("Escape");
  await expect(choices).toHaveCount(0);
  await expect(modelButton(page)).toBeFocused();

  await page.keyboard.press("Control+m");
  await choices.filter({ hasText: "ministral-3:3b" }).click();
  await expect(modelButton(page)).toContainText("ministral-3:3b · Ollama");
});

test("FR-EASE-08_TC-EASE-011_the_menu_has_17_items_and_what_does_not_work_says_why", async ({ page }) => {
  await open(page);
  await options(page).click();
  await expect(items(page)).toHaveCount(17);
  expect(await names(page)).toEqual(ITEMS);

  for (const [i, name] of ITEMS.entries()) {
    const item = items(page).nth(i);
    if (WORKING[name]) await expect(item).not.toHaveAttribute("aria-disabled", "true");
    else {
      await expect(item).toHaveAttribute("aria-disabled", "true");
      await expect(item).toContainText("ยังใช้ไม่ได้");
    }
  }
  const dead = items(page).first();
  await dead.focus();
  await expect(dead).toBeFocused();
  await page.keyboard.press("Enter");
  await dead.click({ force: true });
  await expect(menu(page)).toBeVisible();
  await expect(input(page)).toBeVisible();

  await page.keyboard.press("Escape");
  for (const [name, heading] of Object.entries(WORKING)) {
    await rail(page).getByRole("button", { name: "แชตใหม่" }).click();
    await options(page).click();
    await items(page).filter({ hasText: name }).click();
    await expect(page.getByRole("heading", { name: heading, level: 2 })).toBeVisible();
  }
});

test("FR-EASE-08_TC-EASE-025_expert_mode_adds_only_the_requirement_codes", async ({ page }) => {
  await open(page);
  await options(page).click();
  const easyItems = await names(page);
  await page.keyboard.press("Escape");
  const easyPages = await allPages(page);
  await openSettings(page);
  await expect(level(page)).toHaveValue("easy");
  await expect(crumb(page)).not.toContainText("FR-");
  const easyTabs = await page.getByRole("tab").allTextContents();

  await level(page).selectOption("expert");

  await expect(crumb(page).locator(".fr")).toHaveText(SETTINGS_CODE);
  expect(await page.getByRole("tab").allTextContents()).toEqual(easyTabs);
  await newChat(page);
  await options(page).click();
  expect(await names(page)).toEqual(easyItems);
  await page.keyboard.press("Escape");
  expect(await allPages(page)).toEqual(easyPages);

  await page.reload();
  await openSettings(page);
  await expect(level(page)).toHaveValue("expert");

  await page.keyboard.press("Control+k");
  await page.getByLabel("ค้นหาหน้า", { exact: true }).fill("ผู้ชำนาญ");
  await page.getByRole("button", { name: "สลับโหมดผู้ชำนาญ (แสดงรหัส FR)" }).click();

  await expect(level(page)).toHaveValue("easy");
  await expect(crumb(page)).not.toContainText("FR-");
});

test("FR-EASE-03_the_trace_says_who_chose_the_model", async ({ page }) => {
  await open(page);
  await say(page, "หนึ่ง");
  await expect(await trace(page)).toContainText("ระบบเลือกโมเดลให้");

  await newChat(page);
  await modelButton(page).click();
  await page.getByRole("menuitemradio", { name: "ministral-3:3b" }).click();
  await page.reload();
  await say(page, "สอง");
  await expect(await trace(page)).toContainText("คุณเลือกโมเดลเอง");

  await newChat(page);
  await say(page, "สาม");
  await expect(await trace(page)).toContainText("ระบบเลือกให้: ใช้โมเดลที่คุณเลือกไว้ล่าสุด");

  await modelButton(page).click();
  await page.getByRole("menuitemradio", { name: "llama3" }).click();
  await say(page, "สี่", 2);
  await page.reload();
  await rail(page).getByRole("button", { name: "สาม" }).first().click();
  await say(page, "ห้า", 3);
  await expect(await trace(page)).toContainText("คุณเลือกโมเดลเอง");
});

// Screenshots for review, only when a folder is asked for.
const SHOTS = process.env.SHOTS_16B;

for (const [width, height] of [
  [1440, 900],
  [1024, 768],
]) {
  test(`FR-EASE-08_screens_at_${width}`, async ({ page }) => {
    test.skip(!SHOTS, "SHOTS_16B not set");
    const shot = (name: string) => page.screenshot({ path: `${SHOTS}/${name}-${width}.png` });
    await page.setViewportSize({ width, height });
    await open(page);
    await say(page, "สวัสดี");
    await shot("composer");

    await options(page).click();
    await shot("options");
    await menu(page).evaluate((e) => e.scrollTo(0, e.scrollHeight));
    await shot("options-end");
    await page.keyboard.press("Escape");

    await page.keyboard.press("Control+m");
    await shot("models");
    await page.keyboard.press("Escape");

    await openSettings(page);
    await level(page).selectOption("expert");
    await shot("settings");
  });
}

test("FR-EASE-03_ctrl_m_leaves_one_menu_open", async ({ page }) => {
  await open(page);
  await options(page).click();

  await page.keyboard.press("Control+m");

  await expect(menu(page)).toHaveCount(0);
  await expect(page.getByRole("menu")).toHaveCount(1);
  await page.getByRole("button", { name: /^วิธีทำงาน/ }).click();
  await page.keyboard.press("Control+m");
  await expect(page.getByRole("menu")).toHaveCount(1);
  await expect(page.getByRole("menu", { name: "โมเดล" })).toBeVisible();
});
