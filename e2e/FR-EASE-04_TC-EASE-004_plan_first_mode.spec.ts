/** Row 16e: "วางแผนก่อนทำ" in the chat, from the mode to the go-ahead. */
import { expect, test, type Page } from "@playwright/test";
import { PLAN } from "../src/core/plan/sample-plan";
import { input, rail, send, thread } from "./fake-app";
import { asked, toolCore, write } from "./tool-core";

const HOSTILE = PLAN.replace("ให้ปุ่มบันทึก", '<img src=x onerror="window.__hit = 1"> <b>หนา</b> ให้ปุ่มบันทึก');
const pickMode = async (page: Page, name: RegExp) => {
  await page.getByRole("button", { name: /^วิธีทำงาน ตอนนี้/ }).click();
  await page.getByRole("menuitemradio", { name }).click();
};
const card = (page: Page) => page.getByRole("group", { name: /^แผน รุ่น/ });
const drawer = (page: Page) => page.getByRole("dialog", { name: "ย้ายปุ่มบันทึก" });
const script = (page: Page, rounds: object[]) =>
  page.evaluate((next) => void (window.__fake.provider.script = next), rounds);
const ask = async (page: Page, text: string) => {
  await input(page).fill(text);
  await send(page).click();
};

async function planned(page: Page, answer = PLAN) {
  await toolCore(page, { script: [{ pieces: [answer] }] });
  await pickMode(page, /วางแผนก่อนทำ/);
  await ask(page, "ย้ายปุ่มบันทึกให้หน่อย");
  await expect(card(page)).toBeVisible();
}
const read = (page: Page) => card(page).last().getByRole("button", { name: "อ่านและแสดงความเห็น" }).click();
async function comment(page: Page, heading: string, words: string) {
  await drawer(page)
    .getByRole("button", { name: `แสดงความเห็นต่อ${heading}` })
    .press("Enter");
  await page.keyboard.type(words);
  await page.keyboard.press("Enter");
  await expect(drawer(page).getByRole("region", { name: "ความเห็นของคุณ" })).toContainText(words);
}

test("FR-EASE-04_16e_a_new_chat_starts_as_question_and_answer_and_keeps_the_mode_it_was_given", async ({ page }) => {
  await toolCore(page, { script: [{ pieces: [PLAN] }] });
  await expect(page.getByRole("button", { name: /^วิธีทำงาน ตอนนี้ ถามตอบ/ })).toBeVisible();

  await pickMode(page, /วางแผนก่อนทำ/);
  await expect(page.getByText("อ่านไฟล์ได้อย่างเดียว")).toBeVisible();
  await ask(page, "ขอแผน");
  await expect(card(page)).toBeVisible();

  // The first send opened the chat it made; the way of working is still the one picked.
  await expect(page.getByRole("button", { name: /^วิธีทำงาน ตอนนี้ วางแผนก่อนทำ/ })).toBeVisible();
  await rail(page)
    .getByRole("button", { name: /^แชตใหม่/ })
    .click();
  await expect(page.getByRole("button", { name: /^วิธีทำงาน ตอนนี้ ถามตอบ/ })).toBeVisible();
});

test("FR-EASE-04_TC-EASE-004_16e_the_card_counts_from_the_plan_and_opens_the_whole_of_it", async ({ page }) => {
  await planned(page);

  await expect(card(page)).toContainText("แผน · รุ่น 1 · 3 ขั้น · จะแก้ 2 ไฟล์");
  await expect(card(page)).toContainText("รอคุณตรวจ");
  await read(page);

  for (const heading of ["เป้าหมาย", "ไฟล์ที่จะแก้", "ขั้นตอน", "วิธีตรวจว่าเสร็จ", "ความเสี่ยง"])
    await expect(drawer(page).getByRole("heading", { name: heading, exact: true })).toBeVisible();
  await expect(drawer(page)).toContainText("ยังไม่ได้แก้ไฟล์ใด");
  await expect(page.locator("body")).not.toContainText(/\b(FR|TC|EASE)-/);
});

test("FR-EASE-04_16e_the_drawer_takes_the_focus_and_gives_it_back", async ({ page }) => {
  await planned(page);
  await read(page);
  await expect(drawer(page).getByRole("button", { name: "ปิด" })).toBeFocused();
  await drawer(page).getByRole("button", { name: "แสดงความเห็นต่อเป้าหมาย" }).press("Enter");
  await expect(drawer(page).getByRole("textbox")).toBeFocused();

  // The first Escape closes the comment box, the second the drawer.
  await page.keyboard.press("Escape");
  await expect(drawer(page).getByRole("textbox")).toBeHidden();
  await page.keyboard.press("Escape");

  await expect(drawer(page)).toBeHidden();
  await expect(card(page).getByRole("button", { name: "อ่านและแสดงความเห็น" })).toBeFocused();
});

test("FR-EASE-04_16e_comments_by_keyboard_make_revision_2_and_the_old_card_loses_its_go_ahead", async ({ page }) => {
  await planned(page);
  await read(page);
  await comment(page, "ขั้นตอน", "ไม่ต้องเขียนเทสต์");
  await comment(page, "ความเสี่ยง", "บอกให้ละเอียดกว่านี้");
  await expect(drawer(page)).toContainText("มีความเห็น 2 ข้อที่แผนนี้ยังไม่ได้ปรับตาม");
  await drawer(page).getByRole("button", { name: "ลบความเห็น บอกให้ละเอียดกว่านี้" }).click();
  await expect(drawer(page).getByRole("region", { name: "ความเห็นของคุณ" })).not.toContainText("บอกให้ละเอียด");
  await script(page, [{ pieces: [PLAN] }]);

  await drawer(page).getByRole("button", { name: "ส่งความเห็นให้ปรับแผน" }).click();

  await expect(card(page)).toHaveCount(2);
  await expect(drawer(page)).toBeHidden();
  await expect(thread(page)).toContainText("ความเห็นต่อแผนรุ่น 1 (1 ข้อ)");
  await expect(card(page).first()).toContainText("รุ่นเก่า");
  await expect(card(page).first().getByRole("button", { name: "ดำเนินการต่อ" })).toHaveCount(0);
  await expect(card(page).last()).toContainText("รุ่น 2");
});

test("FR-EASE-04_16e_text_selected_with_the_mouse_is_what_the_comment_is_about", async ({ page }) => {
  await planned(page);
  await read(page);
  const item = drawer(page).getByRole("listitem").filter({ hasText: "ย้ายปุ่ม" }).last();
  const box = (await item.boundingBox())!;

  await page.mouse.move(box.x + 1, box.y + box.height / 2);
  await page.mouse.down();
  await page.mouse.move(box.x + box.width - 2, box.y + box.height / 2, { steps: 5 });
  await page.mouse.up();
  await page.keyboard.type("ย้ายไปขวา");
  await page.keyboard.press("Enter");

  await expect
    .poll(async () => (await asked(page, "plan_comment_add"))[0])
    .toMatchObject({
      quote: "ย้ายปุ่ม",
      text: "ย้ายไปขวา",
    });
});

test("FR-EASE-04_16e_unsent_comments_are_there_after_closing_and_changing_chats", async ({ page }) => {
  await planned(page);
  await read(page);
  await comment(page, "เป้าหมาย", "เอาไว้ก่อน");
  await page.keyboard.press("Escape");
  await expect(card(page)).toContainText("มีความเห็นของคุณ 1 ข้อ");
  await rail(page)
    .getByRole("button", { name: /^แชตใหม่/ })
    .click();
  await expect(card(page)).toHaveCount(0);

  await rail(page)
    .getByRole("button", { name: /^ย้ายปุ่มบันทึกให้หน่อย/ })
    .first()
    .click();
  await read(page);

  await expect(drawer(page).getByRole("region", { name: "ความเห็นของคุณ" })).toContainText("เอาไว้ก่อน");
});

test("FR-EASE-04_16e_a_comment_that_cannot_be_kept_stays_in_its_box", async ({ page }) => {
  await planned(page);
  await read(page);
  await page.evaluate(() => void (window.__fake.fail.plan_comment_add = "db_failed"));
  await drawer(page).getByRole("button", { name: "แสดงความเห็นต่อเป้าหมาย" }).click();
  await page.keyboard.type("สำคัญ");
  await page.keyboard.press("Enter");

  await expect(drawer(page).getByRole("alert")).toContainText("บันทึกความเห็นไม่สำเร็จ");
  await expect(drawer(page).getByRole("textbox")).toHaveValue("สำคัญ");
});

test("FR-EASE-04_16e_a_comment_entered_twice_in_a_row_is_kept_once", async ({ page }) => {
  await planned(page);
  await read(page);
  await drawer(page).getByRole("button", { name: "แสดงความเห็นต่อเป้าหมาย" }).click();
  await page.keyboard.type("ขอสั้นกว่านี้");

  await drawer(page)
    .locator("form")
    .evaluate((form: HTMLFormElement) => {
      form.requestSubmit();
      form.requestSubmit();
    });

  await expect(drawer(page).getByRole("region", { name: "ความเห็นของคุณ" })).toContainText("ความเห็นของคุณ (1)");
  await expect(drawer(page).locator("form")).toHaveCount(0);
  await expect(drawer(page).getByRole("region", { name: "ความเห็นของคุณ" })).toContainText("ความเห็นของคุณ (1)");
});

test("FR-EASE-04_16e_sending_no_comment_says_how_to_make_one", async ({ page }) => {
  await planned(page);
  await read(page);

  await drawer(page).getByRole("button", { name: "ส่งความเห็นให้ปรับแผน" }).click();

  await expect(drawer(page).getByRole("alert")).toContainText("ยังไม่มีความเห็น");
  expect(await asked(page, "plan_revise")).toHaveLength(0);
});

test("FR-EASE-04_16e_going_on_waits_for_the_comments_the_plan_does_not_follow", async ({ page }) => {
  await planned(page);
  await read(page);
  await comment(page, "ขั้นตอน", "ห้ามแตะไฟล์ ข");

  await drawer(page).getByRole("button", { name: "ดำเนินการต่อ" }).click();
  await expect(drawer(page).getByRole("alert")).toContainText("ลบความเห็น");
  await page.keyboard.press("Escape");
  await card(page).getByRole("button", { name: "ดำเนินการต่อ" }).click();
  await expect(page.getByText(/ยังไม่ได้ปรับตามความเห็น/)).toBeVisible();
  expect(await asked(page, "plan_approve")).toHaveLength(0);

  await read(page);
  await drawer(page).getByRole("button", { name: "ลบความเห็น ห้ามแตะไฟล์ ข" }).click();
  await drawer(page).getByRole("button", { name: "ดำเนินการต่อ" }).click();
  await expect(card(page)).toContainText("อนุมัติแล้ว");
});

test("FR-EASE-04_16e_going_on_pressed_fast_starts_one_round_which_still_asks_before_a_write", async ({ page }) => {
  await toolCore(page, { script: [{ pieces: [PLAN] }], asks: ["fs_write"] });
  await pickMode(page, /วางแผนก่อนทำ/);
  await ask(page, "ขอแผน");
  await script(page, [{ calls: [write("w1")] }]);

  await card(page)
    .getByRole("button", { name: "ดำเนินการต่อ" })
    .evaluate((button: HTMLButtonElement) => {
      button.click();
      button.click();
      button.click();
    });

  await expect(page.getByRole("group", { name: "คำขออนุญาต" })).toBeVisible();
  expect(await asked(page, "plan_approve")).toHaveLength(1);
  expect(await page.evaluate(() => window.__ran)).toEqual([]);
  await expect(card(page)).toContainText("อนุมัติแล้ว");
  await expect(card(page).getByRole("button", { name: "ดำเนินการต่อ" })).toHaveCount(0);
});

test("FR-EASE-04_16e_no_file_changed_is_not_said_in_a_chat_that_wrote_one", async ({ page }) => {
  await toolCore(page, { script: [{ calls: [write("w1")] }, { pieces: ["เขียนแล้ว"] }, { pieces: [PLAN] }] });
  await ask(page, "เขียนไฟล์");
  await expect(thread(page)).toContainText("เขียนแล้ว");
  await pickMode(page, /วางแผนก่อนทำ/);
  await ask(page, "ขอแผน");
  await read(page);

  await expect(drawer(page)).toContainText("รุ่น 1");
  await expect(drawer(page)).not.toContainText("ยังไม่ได้แก้ไฟล์ใด");
});

test("FR-EASE-04_16e_the_words_of_a_plan_are_never_markup", async ({ page }) => {
  await planned(page, HOSTILE);
  await read(page);

  await expect(drawer(page)).toContainText('<img src=x onerror="window.__hit = 1"> <b>หนา</b>');
  await expect(page.locator(".ag-doc img, .ag-card img")).toHaveCount(0);
  expect(await page.evaluate(() => (window as any).__hit)).toBeUndefined();
});

test("FR-EASE-04_16e_an_answer_that_is_no_plan_is_an_ordinary_one", async ({ page }) => {
  await toolCore(page, { script: [{ pieces: ["ขอรายละเอียดเพิ่มก่อน"] }] });
  await pickMode(page, /วางแผนก่อนทำ/);
  await ask(page, "ขอแผน");

  await expect(thread(page)).toContainText("ขอรายละเอียดเพิ่มก่อน");
  await expect(send(page)).toBeVisible();
  await expect(card(page)).toHaveCount(0);
  await expect(page.getByRole("button", { name: "ดำเนินการต่อ" })).toHaveCount(0);
});

for (const width of [1440, 1024]) {
  test(`FR-EASE-04_16e_nothing_runs_off_the_screen_at_${width}`, async ({ page }) => {
    await page.setViewportSize({ width, height: 900 });
    await planned(page, PLAN.replace("src/form.ts", `src/${"ยาวมาก".repeat(40)}/form.ts`));
    await read(page);

    const overflow = await page.evaluate(() =>
      [document.documentElement, ...document.querySelectorAll(".ag-card, .r14-drawer .db")].map(
        (box) => box.scrollWidth - box.clientWidth,
      ),
    );

    expect(Math.max(...overflow)).toBeLessThanOrEqual(0);
  });
}

const SHOTS = process.env.SHOTS_16E;
for (const width of [1440, 1024]) {
  test(`shots_16e_${width}`, async ({ page }) => {
    test.skip(!SHOTS, "SHOTS_16E not set");
    await page.setViewportSize({ width, height: 900 });
    const shot = (name: string) => page.screenshot({ path: `${SHOTS}/${name}-${width}.png` });
    await planned(page);
    await shot("card");
    await read(page);
    await shot("drawer");
    await comment(page, "ขั้นตอน", "ไม่ต้องเขียนเทสต์");
    await drawer(page).getByRole("button", { name: "แสดงความเห็นต่อเป้าหมาย" }).click();
    await shot("drawer-comment");
    await page.keyboard.press("Escape");
    await script(page, [{ pieces: [PLAN] }]);
    await drawer(page).getByRole("button", { name: "ส่งความเห็นให้ปรับแผน" }).click();
    await expect(card(page)).toHaveCount(2);
    await card(page).last().getByRole("button", { name: "ดำเนินการต่อ" }).click();
    await expect(card(page).last()).toContainText("อนุมัติแล้ว");
    await expect(send(page)).toBeVisible();
    await shot("approved");
    await card(page).last().getByRole("button", { name: "อ่านแผน" }).click();
    await shot("approved-drawer");
  });
}
