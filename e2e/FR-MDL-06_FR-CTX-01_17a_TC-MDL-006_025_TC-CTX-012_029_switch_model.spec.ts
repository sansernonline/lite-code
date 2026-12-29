import { expect, test, type Page } from "@playwright/test";
import { addOllama, calls, fakeCore, input, send, thread } from "./fake-app";

const picker = (page: Page) => page.locator("#model-pick");
const pick = async (page: Page, name: RegExp) => {
  await picker(page).click();
  await page.getByRole("menuitemradio", { name }).click();
};
const ask = async (page: Page, text: string) => {
  const before = await thread(page).locator(".msg").count();
  await input(page).fill(text);
  await send(page).click();
  await expect(thread(page).locator(".msg")).toHaveCount(before + 2);
  await expect(send(page)).toBeVisible();
};
const openChat = (page: Page) => page.getByRole("button", { name: "แชตใหม่", exact: true }).first().click();

/** A second connection whose key stopped working after its models were listed. */
async function withRefusedConnection(page: Page) {
  await page.evaluate(() => {
    const db = JSON.parse(localStorage.getItem("fake.db")!);
    db.connections.push({ ...db.connections[0], id: "conn-2", name: "Groq", status: "bad_credentials" });
    localStorage.setItem("fake.db", JSON.stringify(db));
  });
  await page.reload();
}

for (const width of [1440, 1024])
  test(`TC-MDL-006_TC-CTX-012 the switch is marked and every answer names its model at ${width}`, async ({ page }) => {
    await page.setViewportSize({ width, height: 900 });
    await fakeCore(page, { models: ["llama3", "qwen3"] });
    await addOllama(page);
    await openChat(page);
    await pick(page, /^llama3/);
    await ask(page, "หนึ่ง");

    await pick(page, /^qwen3/);
    const line = thread(page).locator(".sw-mark");
    await expect(line).toHaveText("สลับจาก llama3 เป็น qwen3");
    await ask(page, "สอง");
    await expect(line).toHaveText("สลับจาก llama3 เป็น qwen3 · ส่งบทสนทนาเดิมต่อครบ");

    await expect(line).toHaveCount(1);
    await expect(thread(page).locator(".msg:not(.me) .who")).toHaveText([/^llama3 ·/, /^qwen3 ·/]);
    await page.screenshot({ path: `test-results/17a-switch-${width}.png` });
    await page.reload();
    await page.getByRole("button", { name: /หนึ่ง/ }).first().click();
    await expect(line).toHaveCount(1);
    await expect(thread(page).locator(".msg:not(.me) .who")).toHaveText([/^llama3 ·/, /^qwen3 ·/]);
  });

test("TC-CTX-029_TC-MDL-025 a model that is not ready is refused: no line, the text stays, A answers", async ({
  page,
}) => {
  await fakeCore(page, { models: ["llama3", "qwen3"] });
  await addOllama(page);
  await withRefusedConnection(page);
  await openChat(page);
  await pick(page, /^llama3 · Ollama/);
  for (const text of ["1", "2", "3", "4", "5"]) await ask(page, text);
  await input(page).fill("พิมพ์ค้างไว้");
  await page.evaluate(() => void ((window as any).__config.status = 401));

  await pick(page, /^qwen3 · Groq/);

  await expect(page.getByRole("alert")).toHaveText(
    "สลับไป qwen3 ไม่ได้ตอนนี้: ข้อมูลรับรองไม่ถูกต้อง — ยังใช้ llama3 ต่อได้ หรือเปิดหน้า “การเชื่อมต่อ (API key)” เพื่อแก้",
  );
  await expect(thread(page).locator(".sw-mark")).toHaveCount(0);
  await expect(input(page)).toHaveValue("พิมพ์ค้างไว้");
  await expect(thread(page).locator(".msg")).toHaveCount(10);
  await page.screenshot({ path: "test-results/17a-refused.png" });
  await page.evaluate(() => void ((window as any).__config.status = 200));
  await send(page).click();
  await expect(thread(page).locator(".msg:not(.me) .who").last()).toHaveText(/^llama3 ·/);
  await expect(thread(page).locator(".msg")).toHaveCount(12);
  expect((await calls(page)).filter((name) => name === "turn_begin")).toHaveLength(6);
});

test("a message sent while the picked model is being checked goes to neither, and the answer to the pick waits in its chat", async ({
  page,
}) => {
  await fakeCore(page, { models: ["llama3", "qwen3"] });
  await addOllama(page);
  await withRefusedConnection(page);
  await openChat(page);
  await pick(page, /^llama3 · Ollama/);
  await ask(page, "หนึ่ง");
  await page.evaluate(() => void ((window as any).__config.isListHeld = true));

  await pick(page, /^qwen3 · Groq/);
  await input(page).fill("ลับ");
  await send(page).click();

  await expect(page.getByRole("alert")).toContainText("กำลังตรวจว่า qwen3 พร้อมใช้หรือไม่ จึงยังไม่ได้ส่ง");
  await expect(input(page)).toHaveValue("ลับ");
  expect((await calls(page)).filter((name) => name === "turn_begin")).toHaveLength(1);
  // Another pick does not wait for it.
  await pick(page, /^qwen3 · Ollama/);
  await expect(thread(page).locator(".sw-mark")).toHaveText("สลับจาก llama3 เป็น qwen3");
  await send(page).click();
  await expect(thread(page).locator(".msg:not(.me) .who").last()).toHaveText(/^qwen3 ·/);
});

test("a refusal takes the place of the words about the check", async ({ page }) => {
  await fakeCore(page, { models: ["llama3", "qwen3"] });
  await addOllama(page);
  await withRefusedConnection(page);
  await openChat(page);
  await pick(page, /^llama3 · Ollama/);
  await ask(page, "หนึ่ง");
  await page.evaluate(() => Object.assign((window as any).__config, { held: ["provider_request"], status: 401 }));

  await pick(page, /^qwen3 · Groq/);
  await input(page).fill("ลับ");
  await send(page).click();
  await expect(page.getByRole("alert")).toContainText("กำลังตรวจว่า qwen3");
  await page.evaluate(() => (window as any).__release());

  await expect(page.getByRole("alert")).toContainText("สลับไป qwen3 ไม่ได้ตอนนี้: ข้อมูลรับรองไม่ถูกต้อง");
  await expect(input(page)).toHaveValue("ลับ");
});
