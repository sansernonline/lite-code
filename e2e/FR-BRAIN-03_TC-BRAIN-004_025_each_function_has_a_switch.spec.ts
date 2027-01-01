import { expect, test, type Page } from "@playwright/test";
import { addOllama, calls, fakeCore, input, rail, send, thread, type FakeBrain } from "./fake-app";

const SHOTS = "../_to_delete/2027-01-01-row22";
const FUNCTIONS = [
  "แยกแยะเจตนา",
  "เกลาคำถาม",
  "เลือกเส้นทาง",
  "เขียนความจำ",
  "ประเมินความเสี่ยง (แนะนำเท่านั้น)",
] as const;
const [INTENT, REWRITE, ROUTE, MEMORY, RISK] = FUNCTIONS;
/** Off until the user turns it on: it has not been measured with a real model. */
const CONTEXT = "ประกอบบริบท";

const main = (page: Page) => page.getByRole("main");
const sw = (page: Page, name: string) => main(page).getByRole("switch", { name, exact: true });
const row = (page: Page, name: string) =>
  main(page)
    .locator(".tog")
    .filter({ has: page.getByRole("switch", { name, exact: true }) });
const newChat = (page: Page) => rail(page).getByRole("button", { name: "แชตใหม่" }).click();

async function openPage(page: Page) {
  await page.getByRole("button", { name: "ตัวเลือกเพิ่มเติม" }).click();
  await page.getByRole("button", { name: "ตั้งค่า Mini Brain" }).click();
  await expect(page.getByRole("heading", { name: "Mini Brain", level: 2 })).toBeVisible();
  await page.getByText("ตั้งค่าขั้นสูง").click();
}
async function open(page: Page, brain: FakeBrain = {}) {
  await fakeCore(page, { brain, models: ["llama3", "ministral-3:3b"] });
  await addOllama(page);
  await newChat(page);
  await openPage(page);
}
async function say(page: Page, text: string) {
  await input(page).fill(text);
  await send(page).click();
  await expect(thread(page).getByText("สวัสดีจากโมเดลจริง")).toHaveCount(1);
}
const panel = (page: Page) => page.getByRole("complementary", { name: "ภาพรวม" });
const step = (page: Page) => panel(page).getByRole("region", { name: "Mini Brain" });
async function openTrace(page: Page) {
  await page.getByRole("banner").getByRole("button", { name: "แผงภาพรวม" }).click();
  await panel(page).getByRole("button", { name: "รายละเอียด" }).click();
  await panel(page).getByText("ร่องรอยของข้อความนี้").click();
  await expect(panel(page).getByText("กฎเส้นทาง")).toBeVisible();
}
const isOn = (page: Page, name: string, value: boolean) =>
  expect(sw(page, name)).toHaveAttribute("aria-checked", String(value));

for (const width of [1440, 1024]) {
  test(`FR-BRAIN-03_only_what_runs_has_a_switch_at_${width}`, async ({ page }) => {
    await page.setViewportSize({ width, height: 900 });
    await open(page);

    for (const name of FUNCTIONS) await isOn(page, name, true);
    await isOn(page, CONTEXT, false);
    await expect(row(page, CONTEXT)).toContainText("ปิดไว้ตั้งแต่แรก เพราะยังไม่ได้วัดผลกับโมเดลจริง");
    await expect(main(page).getByRole("switch")).toHaveCount(7);
    await expect(main(page).getByText("ยังไม่ทำงาน", { exact: true })).toHaveCount(2);
    await expect(row(page, RISK)).toContainText("กฎตายตัวและหน้าขออนุมัติยังทำงานเหมือนเดิม");
    await row(page, INTENT).scrollIntoViewIfNeeded();
    await page.screenshot({ path: `${SHOTS}/functions-on-${width}.png` });

    await sw(page, INTENT).click();
    await isOn(page, INTENT, false);
    await row(page, RISK).scrollIntoViewIfNeeded();
    await page.screenshot({ path: `${SHOTS}/functions-intent-off-${width}.png`, animations: "disabled" });
    const overflow = await main(page).evaluate((el) => el.scrollWidth - el.clientWidth);
    expect(overflow).toBeLessThanOrEqual(0);
  });
}

test("FR-BRAIN-03_TC-BRAIN-004_without_the_intent_those_that_need_it_show_that_they_stopped", async ({ page }) => {
  await open(page);
  await sw(page, CONTEXT).click();
  await isOn(page, CONTEXT, true);

  await sw(page, INTENT).click();

  for (const name of [REWRITE, ROUTE, CONTEXT]) {
    await isOn(page, name, false);
    await expect(sw(page, name)).toBeDisabled();
    await expect(row(page, name)).toContainText("หยุดอยู่ เพราะปิด “แยกแยะเจตนา” ไว้");
  }
  await isOn(page, RISK, true);
  await sw(page, INTENT).click();
  for (const name of [...FUNCTIONS, CONTEXT]) await isOn(page, name, true);
});

test("FR-BRAIN-03_a_switch_is_kept_and_the_main_one_says_that_it_wins", async ({ page }) => {
  await open(page);
  await sw(page, ROUTE).click();
  await isOn(page, ROUTE, false);

  await page.reload();
  await newChat(page);
  await openPage(page);

  await isOn(page, ROUTE, false);
  await isOn(page, REWRITE, true);
  await sw(page, "เปิด Mini Brain ทั้งระบบ").click();
  await expect(main(page)).toContainText("ปิด Mini Brain ทั้งระบบอยู่ หน้าที่ทุกข้อจึงหยุด");
});

test("FR-BRAIN-03_a_switch_that_is_not_kept_stays_and_says_so", async ({ page }) => {
  await open(page, { isFunctionRefused: true });

  await sw(page, REWRITE).click();

  await expect(main(page).getByRole("alert")).toContainText("บันทึกไม่สำเร็จ");
  await isOn(page, REWRITE, true);
});

test("FR-BRAIN-03_TC-BRAIN-004_the_trace_has_no_line_for_what_is_off", async ({ page }) => {
  await open(page, { rewrite: "ปรับแล้ว" });
  await sw(page, REWRITE).click();
  await sw(page, RISK).click();
  await isOn(page, RISK, false);
  await newChat(page);
  await say(page, "ทำต่อ");

  await openTrace(page);

  await expect(step(page)).toContainText("แก้โค้ด");
  await expect(step(page)).toContainText("เส้นทาง");
  await expect(step(page)).not.toContainText("ข้อความที่ปรับ");
  await expect(step(page)).not.toContainText("ระดับความเสี่ยง");
});

test("FR-BRAIN-03_TC-BRAIN-025_with_all_off_the_message_goes_as_typed_without_a_notice", async ({ page }) => {
  await open(page, { rewrite: "ปรับแล้ว", reason: null });
  // From the last, as the first one stops two of the others.
  for (const name of [...FUNCTIONS].reverse()) {
    await sw(page, name).click();
    await isOn(page, name, false);
  }
  await newChat(page);
  await say(page, "ทำต่อ");

  const sent = await page.evaluate(() => (window as unknown as { __sent: string }).__sent);
  expect(sent).toBe("ทำต่อ");
  await expect(page.getByText("สมองเล็กข้ามรอบนี้")).toHaveCount(0);
  await expect(main(page).getByRole("alert")).toHaveCount(0);
  await page.getByRole("button", { name: "ตัวเลือกเพิ่มเติม" }).click();
  await expect(page.locator(".brainline")).toContainText("ปิด “แยกแยะเจตนา” ไว้ — ข้อความจะถูกส่งตรงถึงโมเดลที่เลือก");
  await page.keyboard.press("Escape");
  await openTrace(page);
  await expect(step(page)).toHaveCount(0);
  expect(await calls(page)).toContain("brain_run");
});

test("FR-BRAIN-03_14_nothing_is_compared_while_a_needed_function_is_off", async ({ page }) => {
  await open(page);
  await sw(page, ROUTE).click();
  await isOn(page, ROUTE, false);

  const part = main(page).getByRole("region", { name: "ผลประเมินเปิด/ปิด Mini Brain" });
  await part.getByRole("button", { name: "รันประเมิน" }).click();

  await expect(page.getByRole("dialog").getByRole("alert")).toContainText("ปิด “เลือกเส้นทาง” ไว้");
  await expect(page.getByRole("dialog").getByRole("button", { name: "เริ่มประเมิน" })).toBeDisabled();
});

for (const width of [1440, 1024])
  test(`FR-BRAIN-03_FR-MEM-02_the_memory_page_says_that_nothing_is_written_at_${width}`, async ({ page }) => {
    await page.setViewportSize({ width, height: 900 });
    await open(page);
    await expect(row(page, MEMORY)).toContainText("ข้อความที่คุยระหว่างปิดจะไม่ถูกย้อนอ่าน");
    await sw(page, MEMORY).click();
    await isOn(page, MEMORY, false);
    await newChat(page);
    await page.getByRole("button", { name: "ตัวเลือกเพิ่มเติม" }).click();
    await page
      .getByRole("dialog", { name: "ตัวเลือกเพิ่มเติม" })
      .getByRole("button", { name: /^ความจำ/ })
      .click();

    await expect(main(page).getByText("ยังไม่มีความจำ")).toBeVisible();
    await expect(main(page).getByText(/ตอนนี้ Mini Brain ไม่ได้เขียนให้/)).toHaveCount(2);
    await expect(main(page).getByText(/เขียนให้อัตโนมัติ|จะจด/)).toHaveCount(0);
    await page.screenshot({ path: `${SHOTS}/memory-off-${width}.png` });

    await main(page).getByRole("button", { name: "ไปที่หน้า “Mini Brain”" }).click();
    await page.getByText("ตั้งค่าขั้นสูง").click();
    await isOn(page, MEMORY, false);
  });

test("FR-BRAIN-03_FR-MEM-02_the_memory_page_says_that_this_chat_is_off", async ({ page }) => {
  await open(page);
  await newChat(page);
  await say(page, "สวัสดี");
  const openMenu = () => page.getByRole("button", { name: "ตัวเลือกเพิ่มเติม" }).click();
  await openMenu();
  await page.getByRole("button", { name: "ปิดแชตนี้" }).click();
  await openMenu();
  await page
    .getByRole("dialog", { name: "ตัวเลือกเพิ่มเติม" })
    .getByRole("button", { name: /^ความจำ/ })
    .click();

  const where = "เลือก “เปิด” ที่แถว Mini Brain ในเมนู “ตัวเลือกเพิ่มเติม” ของแชตนี้";
  await expect(main(page).getByText(where)).toHaveCount(2);
  await expect(main(page).getByText(/เขียนให้อัตโนมัติ|จะจด/)).toHaveCount(0);
  await page.screenshot({ path: `${SHOTS}/memory-chat-off.png` });
  await main(page).getByRole("button", { name: "ไปที่แชต" }).click();
  await expect(input(page)).toBeVisible();
});

test("FR-BRAIN-03_14_the_start_says_that_a_run_keeps_its_switches", async ({ page }) => {
  await open(page);
  const start = (name: string) =>
    main(page).getByRole("region", { name }).getByRole("button", { name: "รันประเมิน" }).click();

  await start("ผลประเมินเปิด/ปิด Mini Brain");
  await expect(page.getByRole("dialog")).toContainText("เปลี่ยนสวิตช์ของ Mini Brain ระหว่างรัน มีผลตั้งแต่รอบถัดไป");
  await page.keyboard.press("Escape");
  await start("ผลประเมินการคัดบริบท");
  await expect(page.getByRole("dialog")).not.toContainText("มีผลตั้งแต่รอบถัดไป");
  await page.keyboard.press("Escape");

  // On, it has a part in what is selected.
  await sw(page, CONTEXT).click();
  await isOn(page, CONTEXT, true);
  await start("ผลประเมินการคัดบริบท");
  await expect(page.getByRole("dialog")).toContainText("แบบที่คัดแล้วจึงรวมช่วงที่ Mini Brain เพิ่มกลับด้วย");
  await expect(page.getByRole("dialog")).toContainText("มีผลตั้งแต่รอบถัดไป");
  for (const width of [1440, 1024]) {
    await page.setViewportSize({ width, height: 900 });
    await page.screenshot({ path: `${SHOTS}/22b-eval-start-${width}.png` });
  }
});

test("FR-BRAIN-03_16_the_policy_page_follows_the_switch_of_the_risk_advice", async ({ page }) => {
  await open(page);
  const goToPolicy = async () => {
    await rail(page).getByRole("button", { name: "เพิ่มเติม" }).click();
    const menu = page.getByRole("dialog", { name: "หน้าทั้งหมด" });
    await menu.getByRole("button", { name: "กฎอนุญาตคำสั่ง", exact: true }).click();
  };
  await goToPolicy();
  await expect(main(page).getByText(/^Mini Brain ช่วยประเมินคำสั่งที่จะรันด้วย/)).toBeVisible();

  await newChat(page);
  await openPage(page);
  await sw(page, RISK).click();
  await isOn(page, RISK, false);
  await goToPolicy();

  await expect(main(page).getByText(/^ตอนนี้ Mini Brain ไม่ได้ช่วยประเมินคำสั่ง/)).toBeVisible();
});
