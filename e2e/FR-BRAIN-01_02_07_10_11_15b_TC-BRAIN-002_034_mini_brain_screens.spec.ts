import { expect, test, type Page } from "@playwright/test";
import { addOllama, calls, fakeCore, input, rail, send, thread, type FakeBrain } from "./fake-app";

const NOTICE =
  "สมองเล็กในเครื่องเริ่มไม่ได้ — ส่งข้อความโดยตรงให้แล้ว ตรวจว่าติดตั้งโมเดลในเครื่องแล้วที่หน้า “Mini Brain”";
const SKIPPED = "สมองเล็กข้ามรอบนี้ — ส่งข้อความเดิมให้แล้ว ไม่มีอะไรถูกแก้";
const KEY_NOTICE = "อ่านกุญแจของการเชื่อมต่อที่เลือกไว้ให้ Mini Brain ไม่ได้";
const CLOUD_REFUSED =
  "เลือกไม่ได้: สมองเล็กต้องรันในเครื่องเท่านั้น — เลือกโมเดลที่มีป้าย “ในเครื่อง” หรือ “ส่งให้ตัวรันในเครื่องนี้”";

async function open(page: Page, brain: FakeBrain = {}, models = ["llama3", "ministral-3:3b"]) {
  await fakeCore(page, { brain, models });
  await addOllama(page);
  await rail(page).getByRole("button", { name: "แชตใหม่" }).click();
}

async function say(page: Page, text: string, replies = 1) {
  await input(page).fill(text);
  await send(page).click();
  await expect(thread(page).getByText("สวัสดีจากโมเดลจริง")).toHaveCount(replies);
}

const newChat = (page: Page) => rail(page).getByRole("button", { name: "แชตใหม่" }).click();
const options = (page: Page) => page.getByRole("button", { name: "ตัวเลือกเพิ่มเติม" });
async function choose(page: Page, name: string) {
  await options(page).click();
  await page.getByRole("group", { name: "Mini Brain" }).getByRole("button", { name, exact: true }).click();
}
const line = (page: Page) => page.locator(".brainline");
const menuOfOptions = (page: Page) => page.getByRole("dialog", { name: "ตัวเลือกเพิ่มเติม" });
/** The line lives in the options menu: opened for the check, closed again. */
async function inMenu(page: Page, check: () => Promise<unknown>) {
  await options(page).click();
  await check();
  await page.keyboard.press("Escape");
}

const panel = (page: Page) => page.getByRole("complementary", { name: "ภาพรวม" });
const step = (page: Page) => panel(page).getByRole("region", { name: "Mini Brain" });
/** The trace of the chat that is open, its newest turn chosen. */
async function openTrace(page: Page) {
  await page.getByRole("banner").getByRole("button", { name: "แผงภาพรวม" }).click();
  await panel(page).getByRole("button", { name: "รายละเอียด" }).click();
  await panel(page).getByText("ร่องรอยของข้อความนี้").click();
  await expect(panel(page).getByText("กฎเส้นทาง")).toBeVisible();
}

async function openPage(page: Page) {
  await options(page).click();
  await page.getByRole("button", { name: "ตั้งค่า Mini Brain" }).click();
  await expect(page.getByRole("heading", { name: "Mini Brain", level: 2 })).toBeVisible();
}
const main = (page: Page) => page.getByRole("main");
const advanced = (page: Page) => page.getByText("ตั้งค่าขั้นสูง").click();
const model = (page: Page) => page.getByLabel("โมเดลของ Mini Brain");

test("FR-BRAIN-02_TC-BRAIN-002_023_each_turn_has_one_mini_brain_step", async ({ page }) => {
  await open(page);
  for (let i = 1; i <= 5; i++) await say(page, `ข้อ ${i}`, i);

  await openTrace(page);

  expect((await calls(page)).filter((c) => c === "brain_run")).toHaveLength(5);
  await expect(step(page)).toHaveCount(1);
  for (const text of [
    "ministral-3:3b",
    "ส่งให้ตัวรันในเครื่องนี้",
    "แก้โค้ด",
    "41 มิลลิวินาที",
    "PR-BRAIN-INTENT-001 v2",
  ])
    await expect(step(page)).toContainText(text);
  await expect(step(page)).not.toContainText(SKIPPED);
});

test("FR-BRAIN-10_TC-BRAIN-013_what_has_not_run_says_so", async ({ page }) => {
  await open(page);
  await say(page, "สรุปไฟล์ README ให้หน่อย");

  await openTrace(page);

  await expect(step(page)).toContainText("ไม่ได้ปรับ");
  await expect(step(page)).toContainText("ส่งให้โมเดลที่เลือกไว้");
  await expect(
    step(page)
      .locator("div")
      .filter({ has: page.getByText("Skill ที่จับคู่", { exact: true }) })
      .last(),
  ).toContainText("ยังไม่ทำงาน");
  // It runs, but is off until the user turns it on.
  await expect(step(page)).not.toContainText("ช่วงเก่าที่เพิ่มกลับ");
});

test("FR-BRAIN-02_TC-BRAIN-003_off_for_one_chat_leaves_the_others_on", async ({ page }) => {
  await open(page);
  await choose(page, "ปิดแชตนี้");
  await inMenu(page, () => expect(line(page)).toContainText("Mini Brain ปิด"));
  await say(page, "แชตแรก");
  await openTrace(page);
  await expect(step(page)).toHaveCount(0);

  await newChat(page);
  await inMenu(page, () => expect(line(page)).toContainText("Mini Brain เปิด"));
  await say(page, "แชตสอง");

  await panel(page).getByRole("button", { name: "รายละเอียด" }).click();
  await panel(page).getByText("ร่องรอยของข้อความนี้").click();
  await expect(step(page)).toHaveCount(1);
});

test("FR-BRAIN-02_TC-BRAIN-024_off_for_all_chats_and_on_again", async ({ page }) => {
  await open(page);
  await choose(page, "ปิดทั้งระบบ");
  await inMenu(page, () => expect(line(page)).toContainText("ปิดอยู่ — ข้อความจะถูกส่งตรงถึงโมเดลที่เลือก"));
  await say(page, "หนึ่ง");
  await newChat(page);
  await say(page, "สอง");
  await openTrace(page);
  await expect(step(page)).toHaveCount(0);

  await choose(page, "เปิด");
  await say(page, "สาม", 2);

  await expect(step(page)).toHaveCount(1);
  await inMenu(page, () => expect(line(page)).toContainText("Mini Brain เปิด"));
});

test("FR-BRAIN-07_TC-BRAIN-009_029_raw_lasts_one_message_and_a_double_press_sends_once", async ({ page }) => {
  await open(page);
  await choose(page, "ส่งดิบครั้งนี้");
  await inMenu(page, () => expect(line(page)).toContainText("ส่งดิบครั้งนี้"));

  await input(page).fill("ทดสอบ");
  await send(page).dblclick();

  await expect(thread(page).getByText("สวัสดีจากโมเดลจริง")).toHaveCount(1);
  await expect(thread(page).getByText("ทดสอบ", { exact: true })).toHaveCount(1);
  await inMenu(page, () => expect(line(page)).not.toContainText("ส่งดิบครั้งนี้ —"));
  await openTrace(page);
  await expect(step(page)).toHaveCount(0);
  await say(page, "ถัดไป", 2);
  await expect(step(page)).toHaveCount(1);
});

test("FR-BRAIN-01_the_line_under_the_box_says_only_what_happened", async ({ page }) => {
  await open(page);
  await inMenu(page, () => expect(line(page)).toContainText("แยกแยะเจตนาของข้อความก่อนส่ง"));
  await inMenu(page, () => expect(line(page)).not.toContainText("ในเครื่อง"));

  await say(page, "แก้บั๊กหน้าล็อกอิน");

  await inMenu(page, () =>
    expect(line(page)).toContainText("แยกแยะเจตนาแล้ว: แก้โค้ด · 41 มิลลิวินาที · ส่งให้ตัวรันในเครื่องนี้ ฿0.00"),
  );
  await inMenu(page, () => expect(line(page)).not.toContainText("คัดบริบท"));
});

test("FR-BRAIN-10_TC-BRAIN-032_a_skipped_step_says_why_in_the_trace", async ({ page }) => {
  await open(page, { reason: "off_schema" });
  await say(page, "แก้บั๊กหน้าล็อกอิน");

  await openTrace(page);

  await expect(step(page)).toContainText(SKIPPED);
  await expect(step(page)).toContainText("คำตอบของโมเดลผิดรูปแบบ");
  await expect(page.getByText(NOTICE)).toHaveCount(0);
});

test("NFR-REL-05_TC-NFR-029_048_055_one_notice_per_outage_that_leaves_by_itself", async ({ page }) => {
  await open(page, { reason: "unreachable" });
  await say(page, "หนึ่ง");
  await expect(page.getByText(NOTICE)).toHaveCount(1);
  for (let i = 2; i <= 10; i++) await say(page, `ข้อ ${i}`, i);
  await expect(page.getByText(NOTICE)).toHaveCount(1);

  await page.evaluate(() => ((window as any).__config.brain.reason = null));
  await say(page, "กลับมาแล้ว", 11);

  await expect(page.getByText(NOTICE)).toHaveCount(0);
});

test("NFR-REL-05_an_unreadable_key_is_told_once_and_on_the_page", async ({ page }) => {
  await open(page, { reason: "no_connection", isKeyUnreadable: true });
  await say(page, "หนึ่ง");
  await say(page, "สอง", 2);
  await expect(page.getByText(KEY_NOTICE)).toHaveCount(1);
  await expect(page.getByText(NOTICE)).toHaveCount(0);

  await page.getByRole("button", { name: "เปิดหน้า “Mini Brain”" }).click();

  await expect(main(page)).toContainText(KEY_NOTICE);
});

test("FR-BRAIN-02_the_page_shows_what_works_and_no_sample_figure", async ({ page }) => {
  await open(page);
  await openPage(page);

  await expect(page.getByRole("switch", { name: "เปิด Mini Brain ทั้งระบบ" })).toHaveAttribute("aria-checked", "true");
  await advanced(page);
  await expect(main(page).getByText("ยังไม่มีข้อมูล")).toHaveCount(3);
  await expect(main(page).getByText("ยังไม่ทำงาน", { exact: true })).toHaveCount(2);
  // The six that run, and all of Mini Brain.
  await expect(main(page).getByRole("switch")).toHaveCount(7);
  await expect(main(page)).toContainText("ยกระดับความเสี่ยงได้ ลดไม่ได้");
  for (const sample of ["412", "31%", "กฎเลือกเส้นทาง", "ทดลองเทียบ"])
    await expect(main(page)).not.toContainText(sample);
  await expect(main(page)).not.toContainText("ข้อมูลไม่ออกนอกเครื่อง");
});

test("FR-BRAIN-08_the_status_comes_from_real_decisions", async ({ page }) => {
  await open(page);
  await say(page, "หนึ่ง");
  await openPage(page);

  await advanced(page);
  for (const text of ["ministral-3:3b", "41 มิลลิวินาที", "สำเร็จ", "จาก 1 ครั้งล่าสุด", "ส่งให้ตัวรันในเครื่องนี้"])
    await expect(main(page)).toContainText(text);
  // D173: LM Link can pass the work on to another machine.
  await expect(main(page)).not.toContainText("ข้อมูลไม่ออกนอกเครื่อง");
});

test("FR-BRAIN-02_the_main_switch_turns_it_off_and_on", async ({ page }) => {
  await open(page);
  await openPage(page);
  const main_switch = page.getByRole("switch", { name: "เปิด Mini Brain ทั้งระบบ" });

  await main_switch.click();

  await expect(main_switch).toHaveAttribute("aria-checked", "false");
  await newChat(page);
  await inMenu(page, () => expect(line(page)).toContainText("Mini Brain ปิด"));
});

test("FR-BRAIN-08_TC-BRAIN-030_a_wrong_time_is_not_saved", async ({ page }) => {
  await open(page);
  await openPage(page);
  const wait = page.getByLabel("เวลารอสูงสุดต่อข้อความ");
  const idle = page.getByLabel("ปลดโมเดลออกจากหน่วยความจำเมื่อว่าง");
  const save = page.getByRole("button", { name: "บันทึกเวลา", exact: true });

  for (const wrong of ["-1", "abc", "99", "5001"]) {
    await wait.fill(wrong);
    await save.click();
    await expect(main(page)).toContainText("ใส่เป็นจำนวนเต็มตั้งแต่ 100 ถึง 5000 มิลลิวินาที");
  }
  await wait.fill("900");
  await idle.fill("241");
  await save.click();
  await expect(main(page)).toContainText("ใส่เป็นจำนวนเต็มตั้งแต่ 1 ถึง 240 นาที");
  expect(await calls(page)).not.toContain("brain_config_set");

  await idle.fill("10");
  await save.click();
  await expect(main(page)).toContainText("บันทึกแล้ว");
  await newChat(page);
  await openPage(page);
  await expect(wait).toHaveValue("900");
  await expect(idle).toHaveValue("10");
});

test("FR-BRAIN-11_TC-BRAIN-033_another_local_model_can_be_chosen_and_the_default_again", async ({ page }) => {
  await open(page);
  await openPage(page);

  await model(page).selectOption({ label: "llama3 · Ollama · ในเครื่อง" });
  await expect(model(page).locator("option:checked")).toHaveText("llama3 · Ollama · ในเครื่อง");
  await newChat(page);
  await say(page, "หนึ่ง");
  await openTrace(page);
  await expect(step(page)).toContainText("llama3");

  await openPage(page);
  await model(page).selectOption({ label: "Ministral-3-3B (ค่าเริ่มต้น)" });
  await expect(model(page)).toHaveValue("");
});

test("FR-BRAIN-11_TC-BRAIN-014_034_a_cloud_model_is_refused_and_nothing_changes", async ({ page }) => {
  await open(page, {}, ["llama3", "gpt-oss:120b-cloud"]);
  await openPage(page);

  await model(page).selectOption({ label: "gpt-oss:120b-cloud · Ollama · เลือกไม่ได้ (คลาวด์)" });

  await expect(main(page)).toContainText(CLOUD_REFUSED);
  await expect(model(page)).toHaveValue("");
});

test("FR-BRAIN-11_with_no_local_model_the_page_leads_to_the_connections", async ({ page }) => {
  await fakeCore(page, { brain: {} });
  await openPage(page);
  await expect(main(page)).toContainText("ยังไม่ได้เลือกโมเดลสำหรับ Mini Brain");

  await page.getByRole("button", { name: "เลือกโมเดลในเครื่อง" }).click();

  await expect(page.getByRole("heading", { name: "การเชื่อมต่อ", level: 2 })).toBeVisible();
});

test("FR-BRAIN-09_the_page_says_when_it_cannot_be_read_and_reads_again", async ({ page }) => {
  await open(page);
  await openPage(page);
  await newChat(page);
  await page.evaluate(() => ((window as any).__config.fail.brain_config_get = "db_failed"));
  await openPage(page).catch(() => {});

  await expect(main(page)).toContainText("อ่านค่าของ Mini Brain ไม่ได้");
  await page.evaluate(() => delete (window as any).__config.fail.brain_config_get);
  await page.getByRole("button", { name: "ลองอีกครั้ง" }).click();

  await expect(page.getByRole("switch", { name: "เปิด Mini Brain ทั้งระบบ" })).toBeVisible();
});

const setConfig = (page: Page, change: object) =>
  page.evaluate((change) => Object.assign((window as any).__config, change), change);
const dot = (page: Page) => line(page).locator(".bdot");
const mainSwitch = (page: Page) => page.getByRole("switch", { name: "เปิด Mini Brain ทั้งระบบ" });
const LONG = "mistralai/devstral-small-2-24b-instruct-2512-q4-k-m";

test("FR-BRAIN-02_NFR-USE_the_whole_menu_stays_in_the_chat_column_at_1024", async ({ page }) => {
  await page.setViewportSize({ width: 1024, height: 768 });
  await open(page, {}, [LONG, "ministral-3:3b"]);
  await say(page, "หนึ่ง");
  await page.getByRole("banner").getByRole("button", { name: "แผงภาพรวม" }).click();
  await expect(panel(page)).toBeVisible();
  await options(page).click();

  const column = (await page.locator(".body.chatbody").boundingBox())!;
  const menu = page.getByRole("dialog", { name: "ตัวเลือกเพิ่มเติม" });
  // The list scrolls: each button is measured where it is once brought into the menu's view.
  const boxes = await menu.getByRole("button").evaluateAll((all) =>
    all.map((b) => {
      b.scrollIntoView({ block: "nearest" });
      return b.getBoundingClientRect().toJSON();
    }),
  );

  expect(boxes).toHaveLength(21);
  const isInside = (b: DOMRect) =>
    b.left >= column.x &&
    b.right <= column.x + column.width &&
    b.top >= column.y &&
    b.bottom <= column.y + column.height;
  expect(boxes.filter((b) => !isInside(b))).toEqual([]);
  const whole = (await menu.boundingBox())!;
  expect(whole.x).toBeGreaterThanOrEqual(column.x);
  expect(whole.y).toBeGreaterThanOrEqual(column.y);
  expect(whole.x + whole.width).toBeLessThanOrEqual(column.x + column.width);
  expect(whole.y + whole.height).toBeLessThanOrEqual(column.y + column.height);
});

test("FR-BRAIN-01_the_line_is_not_cut_at_1024", async ({ page }) => {
  await page.setViewportSize({ width: 1024, height: 768 });
  await open(page);
  await say(page, "หนึ่ง");
  await page.getByRole("banner").getByRole("button", { name: "แผงภาพรวม" }).click();

  await options(page).click();
  const cut = await line(page)
    .locator(".bt")
    .evaluate((e) => e.scrollWidth - e.clientWidth);

  expect(cut).toBeLessThanOrEqual(0);
});

test("FR-BRAIN-02_a_choice_that_is_not_kept_is_not_shown_and_is_told", async ({ page }) => {
  await open(page);
  await setConfig(page, { fail: { brain_config_set: "db_failed" } });

  await choose(page, "ปิดทั้งระบบ");

  await expect(page.getByRole("alert")).toContainText("ลองเลือกอีกครั้ง");
  await inMenu(page, () => expect(line(page)).toContainText("Mini Brain เปิด"));
  await openPage(page);
  await mainSwitch(page).click();
  await expect(page.getByRole("alert")).toContainText("ลองกดอีกครั้ง");
  await expect(mainSwitch(page)).toHaveAttribute("aria-checked", "true");
});

test("NFR-REL-05_switching_off_on_the_page_takes_the_notice_away", async ({ page }) => {
  await open(page, { reason: "unreachable" });
  await say(page, "หนึ่ง");
  await page.getByRole("button", { name: "เปิดหน้า “Mini Brain”" }).click();

  await mainSwitch(page).click();
  await expect(mainSwitch(page)).toHaveAttribute("aria-checked", "false");
  await newChat(page);

  await inMenu(page, () => expect(line(page)).toContainText("Mini Brain ปิด"));
  await expect(page.getByText(NOTICE)).toHaveCount(0);
});

test("FR-BRAIN-10_an_unreachable_runtime_is_not_said_to_have_been_given_the_message", async ({ page }) => {
  await open(page, { reason: "unreachable" });
  await say(page, "หนึ่ง");

  await openTrace(page);

  await expect(step(page)).toContainText("ต่อตัวรันโมเดล (Ollama หรือ LM Studio) ไม่ได้");
  await expect(step(page)).not.toContainText("ส่งให้ตัวรันในเครื่องนี้");
});

test("FR-BRAIN-11_without_the_default_model_the_chat_and_the_page_say_what_to_do", async ({ page }) => {
  await open(page, {}, ["llama3"]);

  await inMenu(page, () => expect(line(page)).toContainText("ไม่พบโมเดลในเครื่องที่ใช้ได้"));
  await inMenu(page, () => expect(dot(page)).not.toHaveClass(/on/));
  await openPage(page);

  await expect(model(page).locator("option:checked")).not.toContainText("Ministral");
  await expect(main(page)).toContainText("ไม่พบ Ministral-3-3B ในตัวรัน (Ollama หรือ LM Studio) ที่ต่อไว้");
  await model(page).selectOption({ label: "llama3 · Ollama · ในเครื่อง" });
  await expect(main(page)).not.toContainText("ไม่พบ Ministral-3-3B");
  await newChat(page);
  await inMenu(page, () => expect(line(page)).toContainText("แยกแยะเจตนาของข้อความก่อนส่ง"));
  await inMenu(page, () => expect(dot(page)).toHaveClass(/on/));
});

test("FR-BRAIN-09_the_cause_of_the_last_failure_is_on_the_page_at_once", async ({ page }) => {
  await open(page, { reason: "http_status" });
  await say(page, "หนึ่ง");
  await inMenu(page, () => expect(dot(page)).not.toHaveClass(/on/));

  await openPage(page);

  await expect(page.getByRole("alert").getByText("ตอบกลับเป็นข้อผิดพลาด")).toBeVisible();
});

test("FR-BRAIN-11_a_choice_that_is_not_stored_is_not_called_a_cloud_model", async ({ page }) => {
  await open(page);
  await openPage(page);
  await setConfig(page, { fail: { brain_config_set: "db_failed" } });

  await model(page).selectOption({ label: "llama3 · Ollama · ในเครื่อง" });

  await expect(main(page).getByRole("alert")).toHaveText("บันทึกโมเดลไม่สำเร็จ — ค่าเดิมยังอยู่ ลองเลือกอีกครั้ง");
  await expect(model(page)).toHaveValue("");
});

test("FR-BRAIN-11_the_page_says_that_it_is_asking_the_runtime", async ({ page }) => {
  await open(page, { isChoiceHeld: true });
  await openPage(page);
  const asking = main(page).getByText("กำลังตรวจว่าโมเดลนี้รันในเครื่องหรือไม่");

  await model(page).selectOption({ label: "llama3 · Ollama · ในเครื่อง" });
  await expect(asking).toBeVisible();
  await expect(model(page)).toBeDisabled();
  await page.evaluate(() => (window as any).__answer());

  await expect(asking).toHaveCount(0);
  await expect(model(page).locator("option:checked")).toHaveText("llama3 · Ollama · ในเครื่อง");
});

test("FR-BRAIN-02_with_all_off_the_menu_says_so_and_a_chat_choice_shows", async ({ page }) => {
  await open(page);
  await choose(page, "ปิดทั้งระบบ");
  await options(page).click();
  const menu = page.getByRole("dialog", { name: "ตัวเลือกเพิ่มเติม" });
  await expect(menu).toContainText("ตอนนี้ปิดทั้งระบบ");

  await menu.getByRole("button", { name: "ปิดแชตนี้" }).click();

  await inMenu(page, () => expect(line(page)).toContainText("ปิดทั้งระบบ และตั้งปิดแชตนี้ไว้ด้วย"));
  await options(page).click();
  await expect(menu.getByRole("button", { name: "ปิดแชตนี้" })).toHaveAttribute("aria-pressed", "true");
  await expect(menu.getByRole("button", { name: "ปิดทั้งระบบ" })).toHaveAttribute("aria-pressed", "true");
});

test("FR-BRAIN-02_the_focus_returns_to_the_button_of_the_menu", async ({ page }) => {
  await open(page);
  await choose(page, "ส่งดิบครั้งนี้");
  await expect(options(page)).toBeFocused();

  await options(page).press("Enter");
  await page.getByRole("group", { name: "Mini Brain" }).getByRole("button", { name: "เปิด" }).focus();
  await page.keyboard.press("Escape");

  await expect(options(page)).toBeFocused();
});

test("FR-BRAIN-08_at_1440_the_idle_time_is_under_the_model", async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await open(page);
  await openPage(page);

  const chosen = (await model(page).boundingBox())!;
  const idle = (await page.getByLabel("ปลดโมเดลออกจากหน่วยความจำเมื่อว่าง").boundingBox())!;

  expect(idle.x).toBe(chosen.x);
  expect(idle.y).toBeGreaterThan(chosen.y);
});

test("FR-EXEC-16_a_message_stopped_at_the_step_is_not_said_to_have_been_sent", async ({ page }) => {
  await open(page, { reason: "cancelled" });
  await say(page, "หนึ่ง");

  await inMenu(page, () => expect(line(page)).toContainText("คุณกดหยุดก่อน ข้อความนี้ยังไม่ได้ส่ง"));
  await openTrace(page);

  await expect(step(page)).toContainText("คุณกดหยุดก่อน ข้อความนี้ยังไม่ได้ส่ง");
  await expect(step(page)).not.toContainText("ส่งข้อความเดิมให้แล้ว");
});

test("FR-BRAIN-10_a_runtime_that_did_not_answer_in_time_is_not_said_to_have_the_message", async ({ page }) => {
  await open(page, { reason: "timeout" });
  await say(page, "หนึ่ง");

  await openTrace(page);

  await expect(step(page)).toContainText("ไม่ตอบทันเวลาที่ตั้งไว้");
  await expect(step(page)).not.toContainText("ส่งให้ตัวรันในเครื่องนี้");
});

test("FR-BRAIN-07_after_a_raw_message_the_page_does_not_speak_of_the_last_message", async ({ page }) => {
  await open(page, { reason: "http_status" });
  await say(page, "หนึ่ง");
  await choose(page, "ส่งดิบครั้งนี้");
  await say(page, "สอง", 2);

  await openPage(page);

  await expect(page.getByRole("alert")).toContainText("ครั้งล่าสุดที่ Mini Brain ทำงาน");
  await expect(main(page)).not.toContainText("ข้อความล่าสุด");
});

test("NFR-REL-05_no_chat_promises_mini_brain_while_the_notice_stands", async ({ page }) => {
  await open(page, { reason: "unreachable" });
  await say(page, "หนึ่ง");

  await newChat(page);

  await expect(page.getByText(NOTICE)).toHaveCount(1);
  await inMenu(page, () => expect(dot(page)).not.toHaveClass(/on/));
  await inMenu(page, () => expect(line(page)).not.toContainText("แยกแยะเจตนา"));
  await inMenu(page, () => expect(line(page)).toContainText("Mini Brain ใช้ไม่ได้ตอนนี้"));
});

test("NFR-REL-05_off_for_one_chat_hides_the_notice_there_only", async ({ page }) => {
  await open(page, { reason: "unreachable" });
  await say(page, "หนึ่ง");

  await choose(page, "ปิดแชตนี้");
  await expect(page.getByText(NOTICE)).toHaveCount(0);
  await newChat(page);

  await expect(page.getByText(NOTICE)).toHaveCount(1);
});

test("FR-BRAIN-02_a_choice_that_failed_is_told_in_its_own_chat_until_the_next_send", async ({ page }) => {
  await open(page);
  await say(page, "หนึ่ง");
  await setConfig(page, { fail: { brain_thread_set: "db_failed" } });
  await choose(page, "ปิดแชตนี้");
  const error = page.getByText("บันทึกตัวเลือก Mini Brain ไม่สำเร็จ");
  await expect(error).toBeVisible();

  await newChat(page);
  await expect(error).toHaveCount(0);
  await rail(page).getByRole("button", { name: "หนึ่ง" }).first().click();
  await expect(error).toBeVisible();
  await say(page, "สอง", 2);

  await expect(error).toHaveCount(0);
});

test("FR-BRAIN-11_the_chosen_model_stays_shown_while_the_page_reads_again", async ({ page }) => {
  await open(page);
  await openPage(page);
  await setConfig(page, { silent: ["brain_config_get", "brain_status"] });

  await model(page).selectOption({ label: "llama3 · Ollama · ในเครื่อง" });

  await expect(model(page)).toBeEnabled();
  await expect(model(page).locator("option:checked")).toHaveText("llama3 · Ollama · ในเครื่อง");
});

test("FR-UI-06_the_other_menus_give_the_focus_back_too", async ({ page }) => {
  await open(page);
  const models = page.getByRole("button", { name: /^โมเดล ตอนนี้/ });

  await models.click();
  await page.getByRole("menuitemradio", { name: "ministral-3:3b" }).click();
  await expect(models).toBeFocused();
  await models.press("Enter");
  await page.getByRole("menuitemradio", { name: "llama3" }).focus();
  await page.keyboard.press("Escape");

  await expect(models).toBeFocused();
});

test("FR-BRAIN-11_a_default_model_on_an_unconfirmed_connection_is_not_ready", async ({ page }) => {
  await open(page, { unconfirmed: ["conn-1"] });

  await inMenu(page, () => expect(line(page)).toContainText("ไม่พบโมเดลในเครื่องที่ใช้ได้"));
  await inMenu(page, () => expect(dot(page)).not.toHaveClass(/on/));
  await openPage(page);

  await expect(model(page).locator("option:checked")).toHaveText("ยังไม่ได้เลือกโมเดล");
  await expect(main(page)).toContainText("ทดสอบการเชื่อมต่อนั้นที่หน้า “การเชื่อมต่อ (API key)”");
});

test("NFR-REL-05_an_outage_is_told_again_after_the_system_was_off", async ({ page }) => {
  await open(page, { reason: "unreachable" });
  await say(page, "หนึ่ง");
  await choose(page, "ปิดทั้งระบบ");
  await expect(page.getByText(NOTICE)).toHaveCount(0);
  await choose(page, "เปิด");

  await say(page, "สอง", 2);

  await expect(page.getByText(NOTICE)).toBeVisible();
});

test("FR-EXEC-16_a_stop_during_the_step_is_told_in_the_chat_and_can_be_sent_again", async ({ page }) => {
  const NOT_SENT = "คุณกดหยุดก่อน ข้อความนี้ยังไม่ได้ส่งให้โมเดล";
  const reopen = async () => {
    await page.reload();
    await rail(page).getByRole("button", { name: "หนึ่ง" }).first().click();
  };
  const asked = () => thread(page).getByText("หนึ่ง", { exact: true });
  await open(page);
  await setConfig(page, { held: ["brain_run"] });
  await input(page).fill("หนึ่ง");
  await send(page).click();
  await expect.poll(async () => await calls(page)).toContain("brain_run");
  // A stop right after the send is taken for the second press of a double press.
  await page.waitForTimeout(500);

  await page.getByRole("button", { name: "หยุด", exact: true }).click();

  await expect(thread(page)).toContainText(NOT_SENT);
  await expect(thread(page)).not.toContainText("หยุดตามที่คุณสั่ง");
  await expect(menuOfOptions(page)).toHaveCount(0);
  await reopen();
  await expect(thread(page)).toContainText(NOT_SENT);
  await expect(asked()).toHaveCount(1);

  await thread(page).getByRole("button", { name: "ส่งใหม่" }).click();

  await expect(thread(page).getByText("สวัสดีจากโมเดลจริง")).toHaveCount(1);
  await expect(asked()).toHaveCount(1);
  await expect(thread(page)).not.toContainText(NOT_SENT);
  await reopen();
  await expect(asked()).toHaveCount(1);
  await expect(thread(page)).not.toContainText(NOT_SENT);
});

test("FR-EXEC-16_a_stop_after_the_message_left_is_not_told_as_unsent", async ({ page }) => {
  await open(page);
  await choose(page, "ปิดทั้งระบบ");
  await setConfig(page, { held: ["provider_request"] });
  await input(page).fill("หนึ่ง");
  await send(page).click();
  await expect.poll(async () => await calls(page)).toContain("provider_request");
  await page.waitForTimeout(500);

  await page.getByRole("button", { name: "หยุด", exact: true }).click();

  await expect(thread(page)).toContainText("หยุดตามที่คุณสั่ง");
  await expect(thread(page)).not.toContainText("ยังไม่ได้ส่งให้โมเดล");
});
