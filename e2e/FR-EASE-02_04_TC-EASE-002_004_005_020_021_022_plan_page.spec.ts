/** Row 16d: the page where a job's plan is chosen and changed before it starts. */
import { expect, test, type Page } from "@playwright/test";
import { addOllama, calls, fakeCore, input, rail, send, thread } from "./fake-app";
import { asked, toolCore, write } from "./tool-core";
import { DATA_IMPORTED } from "../src/core/data/export/archive";

const EMPTY = "ยังไม่ได้พิมพ์โจทย์ — พิมพ์สั่งงานด้านบนก่อน หรือเลือกจาก “งานที่คนทำบ่อย”";
const NO_MODEL =
  "ยังไม่มีโมเดลที่ใช้ได้ — เชื่อมต่อผู้ให้บริการก่อนที่หน้า “การเชื่อมต่อ (API key)” หรือติดตั้งโมเดลในเครื่อง";

const newChat = (page: Page) =>
  rail(page)
    .getByRole("button", { name: /^แชตใหม่/ })
    .click();
async function openPlan(page: Page) {
  await page.getByRole("button", { name: "ตัวเลือกเพิ่มเติม" }).click();
  await page
    .getByRole("dialog", { name: "ตัวเลือกเพิ่มเติม" })
    .getByRole("button", { name: /^เลือกแผนงาน/ })
    .click();
  await expect(page.getByRole("heading", { name: "เลือกแผนงานก่อนเริ่ม" })).toBeVisible();
}
const prompt = (page: Page) => page.getByRole("textbox", { name: "โจทย์ของงาน" });
const start = (page: Page) => page.getByRole("button", { name: "เริ่มงาน", exact: true });
const style = (page: Page, name: string) =>
  page.getByRole("group", { name: "อยากได้แบบไหน" }).getByRole("button", { name: new RegExp(`^${name}`) });
const plan = (page: Page) => page.getByRole("region", { name: "ก่อนเริ่ม จะทำตามนี้" });
const steps = (page: Page) => plan(page).getByRole("listitem");
const model = (page: Page) => page.getByRole("button", { name: /^โมเดล ตอนนี้/ });
const runHeading = (page: Page) => page.getByRole("heading", { name: "งานที่กำลังทำ" });
const count = async (page: Page, command: string) => (await calls(page)).filter((c) => c === command).length;
const db = (page: Page) => page.evaluate(() => JSON.parse(localStorage.getItem("fake.db")!));
const sent = async (page: Page) =>
  Object.values((await db(page)).messages as Record<string, any[]>)
    .flat()
    .filter((m) => m.role === "user")
    .map((m) => JSON.parse(m.contentJson)[0].text as string);

async function ready(page: Page, options: Parameters<typeof fakeCore>[1] = {}) {
  await fakeCore(page, options);
  await addOllama(page);
  await newChat(page);
  await openPlan(page);
}
async function pick(page: Page, name: RegExp) {
  await model(page).click();
  await page.getByRole("menuitemradio", { name }).click();
}

test("FR-EASE-02_TC-EASE-002_a_job_starts_from_the_chat_with_nothing_set_up_first", async ({ page }) => {
  await fakeCore(page);
  await addOllama(page);
  await newChat(page);

  await input(page).fill("สรุปงานวันนี้ให้หน่อย");
  await input(page).press("Control+Enter");

  await expect(thread(page)).toContainText("สวัสดีจากโมเดลจริง");
  await expect(page.getByRole("dialog")).toHaveCount(0);
});

test("FR-EASE-02_TC-EASE-020_start_with_nothing_typed_says_so_and_starts_nothing", async ({ page }) => {
  await ready(page);

  await start(page).click();

  await expect(page.getByRole("alert")).toHaveText(EMPTY);
  await expect(prompt(page)).toBeFocused();
  expect(await count(page, "conversation_create")).toBe(0);
});

test("FR-EASE-03_TC-EASE-021_with_no_model_both_pages_say_the_same_and_nothing_starts", async ({ page }) => {
  await fakeCore(page);
  await openPlan(page);
  await prompt(page).fill("สรุปไฟล์นี้");

  await start(page).click();

  await expect(page.getByRole("alert")).toHaveText(NO_MODEL);
  expect(await count(page, "conversation_create")).toBe(0);

  await newChat(page);
  await input(page).fill("สรุปไฟล์นี้");
  await send(page).click();
  await expect(page.getByRole("alert")).toHaveText(NO_MODEL);
});

test("FR-EASE-07_with_no_connection_the_page_leads_to_setting_one_up_and_keeps_the_prompt", async ({ page }) => {
  await fakeCore(page);
  await openPlan(page);
  await prompt(page).fill("โจทย์ค้าง");
  await expect(page.getByText("ยังไม่ได้เชื่อมโมเดลใดเลย")).toBeVisible();

  await page.getByRole("button", { name: "เริ่มตั้งค่า" }).click();
  await newChat(page);
  await openPlan(page);

  await expect(prompt(page)).toHaveValue("โจทย์ค้าง");
});

test("FR-EASE-04_TC-EASE-005_the_edited_plan_is_what_runs_and_what_is_kept", async ({ page }) => {
  await ready(page);
  await prompt(page).fill("แก้บั๊กหน้าบันทึก");
  await expect(steps(page)).toHaveCount(4);
  const before = await steps(page).locator("span.txt").allTextContents();

  await plan(page).getByRole("button", { name: "แก้แผน" }).click();
  await plan(page).getByRole("button", { name: "ลบขั้นที่ 4" }).press("Enter");
  await plan(page).getByRole("button", { name: "เลื่อนขั้นที่ 1 ลง" }).press("Enter");
  await expect(plan(page).getByRole("button", { name: "เลื่อนขั้นที่ 2 ลง" })).toBeFocused();
  await plan(page).getByRole("textbox", { name: "ขั้นที่ 3" }).fill("ถามก่อนแก้");
  await plan(page).getByRole("button", { name: "เพิ่มขั้น" }).click();
  await expect(plan(page).getByRole("textbox", { name: "ขั้นที่ 4" })).toBeFocused();
  await page.keyboard.type("สรุปผล");
  await start(page).click();

  await expect(runHeading(page)).toBeVisible();
  const expected = `แก้บั๊กหน้าบันทึก\n\nทำตามขั้นตอนนี้:\n1. ${before[1]}\n2. ${before[0]}\n3. ถามก่อนแก้\n4. สรุปผล`;
  expect(await sent(page)).toEqual([expected]);
  await page.getByRole("article").getByRole("button", { name: "เปิดแชต" }).click();
  await expect(thread(page)).toContainText("ถามก่อนแก้");
});

test("FR-EASE-04_TC-EASE-022_a_double_press_and_ctrl_enter_again_start_one_job", async ({ page }) => {
  await ready(page, { held: ["turn_begin"] });
  await prompt(page).fill("งานเดียว");
  const shown = await steps(page).locator("span.txt").allTextContents();

  await start(page).dblclick();
  await page.keyboard.press("Control+Enter");
  await prompt(page).press("Control+Enter");
  await expect.poll(() => count(page, "turn_begin")).toBe(1);
  await page.evaluate(() => (window as unknown as { __release: () => void }).__release());

  await expect(runHeading(page)).toBeVisible();
  expect(await count(page, "conversation_create")).toBe(1);
  expect(await count(page, "turn_begin")).toBe(1);
  expect((await sent(page))[0]).toBe(
    `งานเดียว\n\nทำตามขั้นตอนนี้:\n${shown.map((s, i) => `${i + 1}. ${s}`).join("\n")}`,
  );
});

test("FR-EASE-02_ctrl_enter_starts_the_job_and_the_next_one_is_blank", async ({ page }) => {
  await ready(page);
  await prompt(page).fill("จากแป้นพิมพ์");

  await prompt(page).press("Control+Enter");
  await expect(runHeading(page)).toBeVisible();
  await newChat(page);
  await openPlan(page);

  await expect(prompt(page)).toHaveValue("");
});

test("FR-EASE-02_a_start_that_fails_keeps_the_prompt_the_plan_and_the_chats_own_draft", async ({ page }) => {
  await fakeCore(page, { fail: { turn_begin: "db_failed" } });
  await addOllama(page);
  await newChat(page);
  await input(page).fill("ร่างในแชต");
  await openPlan(page);
  await prompt(page).fill("โจทย์ที่ต้องไม่หาย");
  await plan(page).getByRole("button", { name: "แก้แผน" }).click();
  await plan(page).getByRole("textbox", { name: "ขั้นที่ 1" }).fill("ขั้นที่แก้แล้ว");

  await start(page).click();

  await expect(page.getByRole("alert")).toContainText("ยังไม่ได้ส่ง");
  await expect(prompt(page)).toHaveValue("โจทย์ที่ต้องไม่หาย");
  await expect(plan(page).getByRole("textbox", { name: "ขั้นที่ 1" })).toHaveValue("ขั้นที่แก้แล้ว");
  await expect(start(page)).toBeEnabled();
  await newChat(page);
  await expect(input(page)).toHaveValue("ร่างในแชต");
  await expect(page.getByRole("alert")).toHaveCount(0);
});

test("FR-EASE-02_the_prompt_does_not_leave_the_machine_before_start", async ({ page }) => {
  await ready(page, { brain: {} });
  const before = await count(page, "provider_request");

  await prompt(page).fill("ความลับ");
  for (const name of ["เร็ว", "ละเอียด", "ในเครื่อง"]) await style(page, name).click();

  expect(await count(page, "provider_request")).toBe(before);
  expect(await count(page, "brain_run")).toBe(0);
  expect(await count(page, "turn_begin")).toBe(0);
});

test("FR-EASE-03_the_local_style_never_uses_a_model_outside_the_machine", async ({ page }) => {
  await ready(page, { models: ["big-cloud", "llama3"] });
  await expect(model(page)).toContainText("big-cloud");

  await style(page, "ในเครื่อง").click();

  await expect(model(page)).toContainText("llama3");
  await model(page).click();
  await expect(page.getByRole("menuitemradio")).toHaveCount(1);
  await page.keyboard.press("Escape");
  await prompt(page).fill("ลับ");
  await start(page).click();
  await expect(runHeading(page)).toBeVisible();
  const { usage, traces } = await db(page);
  expect(usage.map((u: any) => u.modelLabel)).toEqual(["llama3"]);
  expect(traces[0].routingRule).toBe("ระบบเลือกโมเดลให้");
});

test("FR-EASE-03_the_local_style_with_no_local_model_says_so_and_starts_nothing", async ({ page }) => {
  await ready(page, { models: ["big-cloud"] });
  await prompt(page).fill("ลับ");
  await style(page, "ในเครื่อง").click();

  await start(page).click();

  await expect(page.getByRole("alert")).toContainText("ยังไม่มีโมเดลในเครื่องที่ใช้ได้");
  expect(await count(page, "turn_begin")).toBe(0);
});

test("FR-EASE-03_a_model_picked_for_a_plan_leaves_the_chats_pick_alone", async ({ page }) => {
  await ready(page, { models: ["llama3", "qwen"] });

  await pick(page, /^qwen/);
  await prompt(page).fill("ใช้ qwen");
  await start(page).click();
  await expect(runHeading(page)).toBeVisible();

  const { usage, traces } = await db(page);
  expect(usage[0].modelLabel).toBe("qwen");
  expect(traces[0].routingRule).toBe("คุณเลือกโมเดลเอง");
  await newChat(page);
  await expect(model(page)).toContainText("llama3");
});

/** Past turns of one model, as the core lists them. */
const remember = (page: Page, turns: number[][]) =>
  page.evaluate((all) => {
    const db = JSON.parse(localStorage.getItem("fake.db")!);
    const row = (turnId: string, totalMs: number) => ({
      turnId,
      totalMs,
      modelLabel: "llama3",
      routeLabel: "Ollama",
      tokensIn: 100,
      tokensOut: 100,
      status: "ok",
    });
    db.usage = all.flatMap((turn, i) => turn.map((ms) => row(`old-${i}`, ms)));
    localStorage.setItem("fake.db", JSON.stringify(db));
  }, turns);

test("FR-EASE-04_TC-EASE-004_the_figures_come_from_history_and_follow_the_style", async ({ page }) => {
  await fakeCore(page);
  await addOllama(page);
  await remember(page, [[20_000], [30_000, 60_000], [300_000]]);
  await newChat(page);
  await openPlan(page);

  await expect(plan(page)).toContainText("≈ 2 นาที");
  await expect(plan(page)).toContainText("≈ ฿0.00");
  await expect(plan(page)).toContainText("จาก 3 รอบ");
  await style(page, "เร็ว").click();
  await expect(plan(page)).toContainText("≈ 20 วินาที");
  await style(page, "ละเอียด").click();
  await expect(plan(page)).toContainText("≈ 5 นาที");
  await expect(steps(page)).toHaveCount(5);
});

test("FR-EASE-04_without_history_or_a_price_the_page_says_it_does_not_know", async ({ page }) => {
  await ready(page, { models: ["big-cloud"] });

  await expect(plan(page)).toContainText("ยังไม่ทราบ — ยังไม่มีรอบที่ใช้ประมาณได้ในประวัติล่าสุด");
  await expect(plan(page)).toContainText("ยังไม่ทราบ — ไม่รู้ราคาของโมเดลนี้");
  await expect(plan(page)).not.toContainText("≈");
});

test("FR-EASE-07_an_unread_history_is_said_and_the_job_can_still_start", async ({ page }) => {
  await ready(page, { fail: { usage_record_list: "db_failed" } });

  await expect(page.getByRole("alert")).toContainText("ประเมินแผนไม่สำเร็จ");
  await prompt(page).fill("เริ่มได้");
  await start(page).click();

  await expect(runHeading(page)).toBeVisible();
});

test("FR-EASE-07_while_history_is_read_the_page_says_it_is_reading", async ({ page }) => {
  await ready(page, { held: ["usage_record_list"] });

  await expect(plan(page)).toContainText("กำลังอ่านข้อมูล…");
});

test("FR-EASE-12_what_is_not_there_yet_cannot_be_pressed_and_says_why", async ({ page }) => {
  await ready(page);

  for (const name of [/^แนบไฟล์/, /^บันทึกเป็นขั้นตอนใช้ซ้ำ/, /^เทียบคำตอบหลายโมเดล/, /^ทำงานซ้ำตามแบบ/]) {
    await expect(page.getByRole("button", { name })).toHaveAttribute("aria-disabled", "true");
  }
  await page.getByRole("button", { name: /^แก้บั๊กจากข้อความ error/ }).click();

  await expect(prompt(page)).toHaveValue(/ใบเสนอราคา/);
});

test("FR-EASE-04_the_fast_style_offers_no_tool_and_asks_for_nothing", async ({ page }) => {
  await toolCore(page);
  await openPlan(page);
  await expect(plan(page)).toContainText("จะถามก่อนแก้ไฟล์ · รันคำสั่ง · เปิดเว็บ · รันโค้ด");

  await style(page, "เร็ว").click();
  await expect(plan(page)).toContainText("ไม่ต้องขออนุญาต");
  await prompt(page).fill("ตอบไว");
  await start(page).click();

  await expect(runHeading(page)).toBeVisible();
  const [request] = await asked(page, "provider_request").then((all) => all.filter((a) => a.request.method === "POST"));
  expect(JSON.parse(request.request.body).tools).toBeUndefined();
});

test("FR-EASE-04_pressing_start_permits_nothing_in_advance", async ({ page }) => {
  await toolCore(page, { asks: ["fs_write"], script: [{ calls: [write("c1")] }] });
  await openPlan(page);
  await prompt(page).fill("เขียนไฟล์ให้หน่อย");

  await start(page).click();

  await expect(page.getByRole("article")).toContainText("ถึงตาคุณ");
  expect(await asked(page, "pending_decide")).toHaveLength(0);
});

const release = (page: Page) => page.evaluate(() => (window as unknown as { __release: () => void }).__release());

test("FR-EASE-02_what_is_typed_while_a_job_starts_is_not_lost", async ({ page }) => {
  await ready(page, { held: ["turn_begin"] });
  await prompt(page).fill("งานแรก");
  await start(page).click();
  await expect.poll(() => count(page, "turn_begin")).toBe(1);
  await expect(start(page)).toBeFocused();
  await expect(start(page)).toHaveAccessibleDescription("กำลังเริ่มงาน…");

  await prompt(page).fill("งานถัดไป");
  await release(page);
  await expect(runHeading(page)).toBeVisible();
  await newChat(page);
  await openPlan(page);

  await expect(prompt(page)).toHaveValue("งานถัดไป");
});

test("FR-EASE-04_retry_of_a_fast_job_offers_no_tool_either", async ({ page }) => {
  await toolCore(page);
  await page.evaluate(() => void Object.assign(window.__fake.provider, { status: 500 }));
  await openPlan(page);
  await style(page, "เร็ว").click();
  await expect(plan(page)).toContainText("ในรอบแรก");
  await prompt(page).fill("ตอบไว");
  await start(page).click();
  await expect(page.getByRole("article")).toContainText("ล้มเหลว");

  await page.getByRole("article").getByRole("button", { name: "ลองใหม่" }).click();

  const posts = async () => (await asked(page, "provider_request")).filter((a) => a.request.method === "POST");
  await expect.poll(async () => (await posts()).length).toBe(2);
  expect((await posts()).map((a) => JSON.parse(a.request.body).tools)).toEqual([undefined, undefined]);
});

test("FR-EASE-02_ctrl_enter_with_a_menu_open_starts_nothing", async ({ page }) => {
  await ready(page, { models: ["llama3", "qwen"] });
  await prompt(page).fill("เลือกก่อน");
  await model(page).click();

  await page.keyboard.press("Control+Enter");

  expect(await count(page, "conversation_create")).toBe(0);
  await page.getByRole("menuitemradio", { name: /^qwen/ }).click();
  await expect(model(page)).toContainText("qwen");
});

test("FR-EASE-07_a_refusal_leaves_once_the_plan_is_changed", async ({ page }) => {
  await ready(page, { fail: { turn_begin: "db_failed" }, models: ["llama3", "qwen"] });
  const changes = [
    () => prompt(page).fill("แก้โจทย์"),
    () => style(page, "ละเอียด").click(),
    () => pick(page, /^qwen/),
  ];
  await prompt(page).fill("โจทย์");

  for (const change of changes) {
    await start(page).click();
    await expect(page.getByRole("alert")).toContainText("ยังไม่ได้ส่ง");
    await change();
    await expect(page.getByRole("alert")).toHaveCount(0);
  }
});

test("FR-EASE-03_a_missing_remembered_model_is_said_only_while_it_would_be_used", async ({ page }) => {
  await fakeCore(page);
  await addOllama(page);
  await page.evaluate(() =>
    localStorage.setItem("ui.model", JSON.stringify({ id: "conn-1\ngone", label: "gone · Ollama" })),
  );
  await newChat(page);
  await openPlan(page);
  await expect(page.getByRole("main")).toContainText("โมเดลที่เลือกไว้ (gone · Ollama) ใช้ไม่ได้");

  await pick(page, /^llama3/);

  await expect(page.getByRole("main")).not.toContainText("gone");
});

test("FR-EASE-03_a_picked_model_that_is_gone_is_not_swapped_for_another", async ({ page }) => {
  await ready(page, { models: ["llama3", "qwen"] });
  await pick(page, /^qwen/);
  await prompt(page).fill("ใช้ qwen");

  await page.evaluate((imported) => {
    (window as unknown as { __config: { models: string[] } }).__config.models = ["llama3"];
    window.dispatchEvent(new Event(imported));
  }, DATA_IMPORTED);
  await expect(model(page)).toContainText("เลือกโมเดล");
  await start(page).click();

  await expect(page.getByRole("alert")).toContainText("เลือกใหม่");
  expect(await count(page, "turn_begin")).toBe(0);
  await style(page, "ในเครื่อง").click();
  await expect(model(page)).toContainText("llama3");
});

test("FR-EASE-04_a_reason_not_to_press_is_the_buttons_description", async ({ page }) => {
  await ready(page);

  await expect(page.getByRole("button", { name: "แนบไฟล์" })).toHaveAccessibleDescription(/ยังใช้ไม่ได้/);
});
