import { expect, test, type Page } from "@playwright/test";
import { addOllama, calls, fakeCore, input, rail, send, thread } from "./fake-app";

const CLOUD = "gpt-oss:120b-cloud";
const CLOUD_LABEL = "คลาวด์ (ข้อความออกนอกเครื่อง)";
const modelButton = (page: Page) => page.getByRole("button", { name: /^โมเดล ตอนนี้/ });
const item = (page: Page, model: string) => page.getByRole("menuitemradio", { name: new RegExp(`^${model}`) });

async function start(page: Page, options: Parameters<typeof fakeCore>[1] = {}) {
  await fakeCore(page, { models: ["llama3", CLOUD], ...options });
  await addOllama(page);
}

async function openBrain(page: Page) {
  await rail(page).getByRole("button", { name: "แชตใหม่" }).click();
  await page.getByRole("button", { name: "ตัวเลือกเพิ่มเติม" }).click();
  await page.getByRole("button", { name: "ตั้งค่า Mini Brain" }).click();
}

const configure = (page: Page, change: object) =>
  page.evaluate((next) => void Object.assign((window as any).__config, next), change);

async function ask(page: Page, model: string, text: string) {
  await rail(page).getByRole("button", { name: "แชตใหม่" }).click();
  await modelButton(page).click();
  await item(page, model).click();
  await input(page).fill(text);
  await send(page).click();
}

test("FR-CONN-06_15d_the_connection_and_the_menu_say_where_each_model_runs", async ({ page }) => {
  await start(page);

  await expect(page.getByRole("row", { name: /Ollama/ })).toContainText("ในเครื่อง 1 ตัว · คลาวด์ 1 ตัว");

  await rail(page).getByRole("button", { name: "แชตใหม่" }).click();
  await modelButton(page).click();
  await expect(item(page, "llama3")).toContainText("ในเครื่อง");
  await expect(item(page, CLOUD)).toContainText(CLOUD_LABEL);
});

test("FR-CONN-06_15d_an_answer_of_a_cloud_model_is_not_said_to_be_free", async ({ page }) => {
  await start(page);

  await ask(page, CLOUD, "ถามคลาวด์");
  await expect(thread(page)).toContainText("ไม่ทราบราคา");

  await ask(page, "llama3", "ถามในเครื่อง");
  await expect(thread(page)).toContainText("฿0.00");
  await expect(thread(page)).not.toContainText("ไม่ทราบราคา");
});

test("FR-CONN-06_15d_a_chat_keeps_its_model_when_it_turns_out_to_be_remote", async ({ page }) => {
  await start(page, { models: ["llama3", "mine"] });
  await ask(page, "mine", "จำโมเดลไว้");
  await expect(thread(page)).toContainText("สวัสดีจากโมเดลจริง");
  await page.addInitScript(() => setTimeout(() => (window as any).__config.remote.push("mine"), 0));
  await page.reload();

  await rail(page).getByRole("button", { name: "จำโมเดลไว้" }).click();

  await expect(modelButton(page)).toHaveText("mine · Ollama");
  await modelButton(page).click();
  await expect(item(page, "mine")).toHaveAttribute("aria-checked", "true");
  await expect(item(page, "mine")).toContainText(CLOUD_LABEL);
});

test("FR-CONN-07_15d_local_only_refuses_the_cloud_model_before_any_request", async ({ page }) => {
  await start(page, { isLocalOnly: true });

  await ask(page, CLOUD, "ความลับ");

  await expect(page.getByRole("alert")).toContainText("โหมดใช้เฉพาะโมเดลในเครื่องเปิดอยู่");
  await expect(input(page)).toHaveValue("ความลับ");
  expect(await calls(page)).not.toContain("turn_begin");

  await modelButton(page).click();
  await item(page, "llama3").click();
  await send(page).click();
  await expect(thread(page)).toContainText("สวัสดีจากโมเดลจริง");
});

test("FR-BRAIN-11_15d_mini_brain_offers_only_what_the_runtime_says_is_here", async ({ page }) => {
  await start(page, { models: ["llama3", "mine", "odd"], remote: ["mine"], unplaced: ["odd"], brain: {} });

  await openBrain(page);

  const options = page.getByLabel("โมเดลของ Mini Brain").locator("option");
  await expect(options.filter({ hasText: "llama3" })).toHaveText("llama3 · Ollama · ในเครื่อง");
  await expect(options.filter({ hasText: "mine" })).toHaveText("mine · Ollama · เลือกไม่ได้ (คลาวด์)");
  await expect(options.filter({ hasText: "odd" })).toHaveText(
    "odd · Ollama · เลือกไม่ได้ (ยืนยันไม่ได้ว่ารันในเครื่อง)",
  );
});

test("FR-BRAIN-11_15d_78_a_runtime_that_stopped_after_its_list_was_read_can_be_asked_again", async ({ page }) => {
  await start(page, { models: ["llama3"], brain: {} });
  await configure(page, { unplaced: ["llama3"] });
  await openBrain(page);
  await expect(page.getByText("ยืนยันไม่ได้ว่าโมเดลรันในเครื่อง — เปิดหรืออัปเดต Ollama หรือ LM Studio")).toBeVisible();
  await configure(page, { unplaced: [] });

  await page.getByRole("button", { name: "ลองอีกครั้ง" }).click();

  await expect(page.getByLabel("โมเดลของ Mini Brain")).toContainText("llama3 · Ollama · ในเครื่อง");
});

test("FR-CONN-06_15d_75_a_model_that_moved_gets_nothing_until_the_user_sends_again", async ({ page }) => {
  await start(page, { models: ["llama3", "mine"] });
  await configure(page, { remote: ["mine"] });

  await ask(page, "mine", "ถามหลังย้าย");

  await expect(page.getByRole("alert")).toContainText("ไม่ได้รันที่เดิมแล้ว");
  await expect(input(page)).toHaveValue("ถามหลังย้าย");
  expect(await calls(page)).not.toContain("turn_begin");
  await modelButton(page).click();
  await expect(item(page, "mine")).toContainText(CLOUD_LABEL);
  await page.keyboard.press("Escape");
  await send(page).click();
  await expect(thread(page)).toContainText("ไม่ทราบราคา");
});

test("FR-CTX-15_15d_77_a_chat_without_its_model_asks_to_confirm_it", async ({ page }) => {
  await start(page);
  await ask(page, CLOUD, "แชตเก่า");
  await expect(thread(page)).toContainText("ไม่ทราบราคา");
  await page.evaluate(() => ["ui.model", "ui.chatModels"].forEach((key) => localStorage.removeItem(key)));
  await page.reload();

  await rail(page).getByRole("button", { name: "แชตเก่า" }).click();

  await expect(page.getByText(`แชตนี้เคยใช้ ${CLOUD} — เลือกอีกครั้งที่ปุ่มโมเดลเพื่อยืนยันปลายทาง`)).toBeVisible();
});

test("FR-CTX-15_15e_84_a_chat_does_not_move_to_the_cloud_after_its_local_connection_is_gone", async ({ page }) => {
  await start(page, { models: ["qwen"], unplaced: ["qwen"] });
  await ask(page, "qwen", "แชตเก่า");
  await expect(thread(page)).toContainText("ไม่ทราบราคา");
  await page.evaluate(() => {
    ["ui.model", "ui.chatModels"].forEach((key) => localStorage.removeItem(key));
    const db = JSON.parse(localStorage.getItem("fake.db")!);
    db.connections[0].dataRoute = "third_party";
    localStorage.setItem("fake.db", JSON.stringify(db));
  });
  await page.reload();

  await rail(page).getByRole("button", { name: "แชตเก่า" }).click();

  await expect(page.getByText("แชตนี้เคยใช้ qwen — เลือกอีกครั้งที่ปุ่มโมเดลเพื่อยืนยันปลายทาง")).toBeVisible();
});

test("FR-CONN-06_15d_76_a_model_of_lm_studio_is_said_to_be_handed_to_the_runtime", async ({ page }) => {
  await start(page, { models: ["qwen"], runtime: ["qwen"] });
  await expect(page.getByRole("row", { name: /Ollama/ })).toContainText("ส่งให้ตัวรันในเครื่องนี้");

  await ask(page, "qwen", "ถาม LM Studio");

  await expect(thread(page)).toContainText("฿0.00");
});
