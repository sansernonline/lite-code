import { expect, test, type Page } from "@playwright/test";
import { input, send, thread } from "./fake-app";
import { asked, toolCore } from "./tool-core";

type Item = { tier: string; category: string; text: string; author?: string; conversationId?: string };

/** What is stored, as if it was written elsewhere. */
const store = (page: Page, items: Item[]) =>
  page.evaluate((items) => {
    window.__fake.memory.items = items.map((item, n) => ({
      id: `m${n + 1}`,
      author: "mini_brain",
      lastUsedAt: null,
      revision: 1,
      isFromFile: false,
      ...item,
    })) as typeof window.__fake.memory.items;
  }, items);

const ITEMS: Item[] = [
  { tier: "session", category: "goal", text: "ทำหน้าเว็บขายของ", conversationId: "conv-1" },
  { tier: "session", category: "constraint", text: "ห้ามแก้ไฟล์ใน /prod", conversationId: "conv-1" },
  { tier: "session", category: "pending_task", text: "ยังไม่ได้ทำหน้าชำระเงิน", conversationId: "conv-1" },
  { tier: "session", category: "related_path", text: "src/app/main.rs", conversationId: "conv-1" },
  { tier: "session", category: "decision", text: "ใช้ Postgres 17", conversationId: "conv-1" },
  { tier: "project", category: "other", text: "รหัสโครงการ = ALPHA-77", author: "user" },
  { tier: "user", category: "other", text: "ตอบสั้น ๆ", author: "user" },
];

async function openMemory(page: Page, items = ITEMS) {
  await toolCore(page, {});
  await input(page).fill("เริ่ม");
  await send(page).click();
  await expect(thread(page).locator(".msg:not(.me)")).toHaveCount(1);
  await expect(send(page)).toBeVisible();
  const id = await page.evaluate(() => window.__fake.conversations[0].id);
  await store(
    page,
    items.map((item) => (item.conversationId ? { ...item, conversationId: id } : item)),
  );
  await page.getByRole("button", { name: "ตัวเลือกเพิ่มเติม" }).click();
  const menu = page.getByRole("dialog", { name: "ตัวเลือกเพิ่มเติม" });
  await menu.getByRole("button", { name: /^ความจำ/ }).click();
  await expect(page.getByRole("heading", { name: "ความจำ", exact: true })).toBeVisible();
}

const row = (page: Page, text: string) => page.getByRole("row").filter({ hasText: text });

for (const width of [1440, 1024])
  test(`TC-MEM-003 the three tiers are read from the chat's own menu, at ${width}`, async ({ page }) => {
    await page.setViewportSize({ width, height: 900 });
    await openMemory(page);

    const session = page.getByRole("table", { name: /^ชั้นแชต/ });
    await expect(session.locator("tbody tr")).toHaveCount(5);
    for (const type of ["เป้าหมาย", "ข้อจำกัด", "ของค้าง", "ไฟล์ / path", "การตัดสินใจ"])
      await expect(session.getByRole("cell", { name: type, exact: true })).toBeVisible();
    await expect(row(page, "ห้ามแก้ไฟล์ใน /prod")).toContainText("Mini Brain");
    await expect(row(page, "ALPHA-77")).toContainText("คุณ");
    const isWide = await page.evaluate(() => document.documentElement.scrollWidth > window.innerWidth);
    expect(isWide).toBe(false);
    // Nothing hidden may make the window itself scroll.
    expect(await page.evaluate(() => document.documentElement.scrollHeight)).toBe(900);
    await page.screenshot({ path: `test-results/18-memory-${width}.png`, fullPage: true });
  });

test("TC-MEM-005 an item is changed, deleted and added", async ({ page }) => {
  await openMemory(page);

  await row(page, "ตอบสั้น ๆ").getByRole("button", { name: /^แก้/ }).click();
  await page.getByLabel("เนื้อหา").fill("ตอบละเอียด");
  await page.getByLabel("ประเภท").selectOption("ข้อจำกัด");
  await page.screenshot({ path: "test-results/18-memory-edit.png" });
  await page.getByRole("button", { name: "บันทึก" }).click();
  await expect(row(page, "ตอบละเอียด")).toContainText("ข้อจำกัด");

  await row(page, "ALPHA-77").getByRole("button", { name: /^ลบ/ }).click();
  await expect(page.getByRole("dialog", { name: "ลบความจำรายการนี้?" })).toContainText("ลืมข้อนี้ทันที");
  await page.getByRole("button", { name: "ลบความจำ", exact: true }).click();
  await expect(row(page, "ALPHA-77")).toHaveCount(0);

  await page.getByRole("button", { name: /^เพิ่มในชั้นโครงการ/ }).click();
  await page.getByLabel("เนื้อหา").fill("สแตก: Rust");
  await page.getByRole("button", { name: "บันทึก" }).click();
  await expect(row(page, "สแตก: Rust")).toContainText("คุณ");

  await page.getByRole("button", { name: "ล้างความจำโครงการ" }).click();
  await page.getByRole("button", { name: "ล้างความจำ", exact: true }).click();
  await expect(row(page, "สแตก: Rust")).toHaveCount(0);
  await expect(row(page, "ตอบละเอียด")).toBeVisible();
});

test("TC-MEM-020 what was typed stays when the item changed meanwhile, and then wins", async ({ page }) => {
  await openMemory(page);
  await row(page, "ทำหน้าเว็บขายของ").getByRole("button", { name: /^แก้/ }).click();
  await page.getByLabel("เนื้อหา").fill("ทำแอปขายของ");
  await page.evaluate(() => Object.assign(window.__fake.memory.items[0], { text: "ทำบล็อก", revision: 2 }));

  await page.getByRole("button", { name: "บันทึก" }).click();

  await expect(page.getByRole("alert")).toHaveText(
    "รายการนี้ถูกปรับปรุงพร้อมกัน — โหลดเวอร์ชันล่าสุดให้แล้ว ตรวจแล้วแก้ซ้ำอีกครั้ง",
  );
  await expect(page.getByLabel("เนื้อหา")).toHaveValue("ทำแอปขายของ");
  await expect(page.getByRole("dialog")).toContainText("ทำบล็อก");
  await page.getByRole("button", { name: "บันทึก" }).click();
  await expect(row(page, "ทำแอปขายของ")).toContainText("คุณ");
});

test("TC-MEM-012 a file that is no memory text is refused and nothing changes", async ({ page }) => {
  await openMemory(page);
  await page.evaluate(() => void (window.__fake.fail.memory_import = "memory_unreadable"));

  await page.getByRole("button", { name: "นำเข้าความจำโครงการ" }).click();
  await expect(page.getByRole("dialog")).toContainText("หนึ่งบรรทัดต่อหนึ่งรายการ");
  await page.getByRole("button", { name: "เลือกไฟล์…" }).click();

  await expect(page.getByRole("alert")).toHaveText(
    "อ่านไฟล์ความจำนี้ไม่ได้ — ต้องเป็นไฟล์ข้อความที่ส่งออกจาก Lite Code",
  );
  await expect(page.locator("tbody tr")).toHaveCount(ITEMS.length);
});

test("TC-MEM-006 an edit in the text file is taken over on coming back, and the file goes", async ({ page }) => {
  await openMemory(page);
  await page.getByRole("button", { name: "เปิดเป็นไฟล์ข้อความ" }).click();
  await expect(page.getByText("ระหว่างนี้ไฟล์ไม่ได้เข้ารหัส")).toBeVisible();

  await page.evaluate(() => {
    window.__fake.memory.edited = { changed: 1, refused: 0 };
    window.__fake.memory.items[6].text = "ตอบยาว";
    window.dispatchEvent(new Event("focus"));
  });

  await expect(page.getByRole("status").filter({ hasText: "รับการแก้จากไฟล์แล้ว 1 รายการ" })).toBeVisible();
  await expect(row(page, "ตอบยาว")).toBeVisible();
  await page.getByRole("button", { name: "แก้เสร็จแล้ว ลบไฟล์" }).click();
  await expect(page.getByText("ระหว่างนี้ไฟล์ไม่ได้เข้ารหัส")).toHaveCount(0);
  expect(await asked(page, "memory_text_close")).toHaveLength(1);
});

test("TC-MEM-006 a text file that cannot be read is not thrown away at the first press", async ({ page }) => {
  await openMemory(page);
  await page.getByRole("button", { name: "เปิดเป็นไฟล์ข้อความ" }).click();
  await page.evaluate(() => void (window.__fake.fail.memory_text_read = "memory_unreadable"));

  await page.getByRole("button", { name: "แก้เสร็จแล้ว ลบไฟล์" }).click();
  await expect(page.getByRole("alert")).toContainText("อ่านไฟล์ความจำนี้ไม่ได้");
  expect(await asked(page, "memory_text_close")).toHaveLength(0);

  await page.getByRole("button", { name: "ลบไฟล์โดยไม่รับการแก้" }).click();
  await expect(page.getByText("ระหว่างนี้ไฟล์ไม่ได้เข้ารหัส")).toHaveCount(0);
  expect(await asked(page, "memory_text_close")).toHaveLength(1);
});

test("TC-MEM-004 a note Mini Brain takes shows without a reload", async ({ page }) => {
  await openMemory(page, []);
  await expect(page.getByText("ยังไม่มีความจำ")).toBeVisible();

  await store(page, [{ tier: "user", category: "constraint", text: "ตอบเป็นภาษาไทย" }]);
  await page.evaluate(() => window.__fake.emit("memory:changed", null));

  await expect(row(page, "ตอบเป็นภาษาไทย")).toContainText("Mini Brain");
});
