import { expect, test, type Page } from "@playwright/test";
import { input, send, thread } from "./fake-app";
import { asked, toolCore } from "./tool-core";

const TOPICS = [
  "database",
  "holidays",
  "football",
  "invoices",
  "painting",
  "sculpture",
  "airplane",
  "keyboard",
  "zucchini",
];
/** About 2,900 tokens. */
const about = (topic: string) => `${topic} `.repeat(Math.ceil(11_600 / (topic.length + 1)));
const panel = (page: Page) => page.getByRole("complementary", { name: "ภาพรวม", exact: true });
const cut = (page: Page) => panel(page).locator(".cut-list li");
const pull = (page: Page, topic: string) =>
  panel(page).getByRole("button", { name: `ดึงกลับ tell me of ${topic}`, exact: true });

async function ask(page: Page, text: string, answer: string) {
  await input(page).fill(text);
  await send(page).click();
  await expect(thread(page).locator(".msg:not(.me)").last()).toContainText(answer);
  await expect(send(page)).toBeVisible();
}

/** A chat of over 24,000 tokens and one more question, with its lists open. */
async function longChat(page: Page, window: number) {
  const script = TOPICS.map((topic) => ({ pieces: [about(topic)] }));
  const answers = ["first answer", "second answer"].map((text) => ({ pieces: [text] }));
  await toolCore(page, { hasTraces: true, models: ["big"], windows: { big: window }, script: [...script, ...answers] });
  for (const topic of TOPICS) await ask(page, `tell me of ${topic}`, `${topic} ${topic}`);
  await ask(page, "why so", "first answer");
  if (!(await panel(page).isVisible()))
    await page.getByRole("banner").getByRole("button", { name: "แผงภาพรวม" }).click();
  await panel(page).getByRole("button", { name: "รายละเอียด" }).click();
  await panel(page).getByText("บริบทที่ใช้อยู่").click();
  await panel(page).getByText("รายการที่ส่ง / ที่ตัดออก").click();
}
const lastBody = async (page: Page) => {
  const requests = (await asked(page, "provider_request")).filter((a) => a.request.body);
  return JSON.stringify(JSON.parse(requests.at(-1)!.request.body).messages);
};

for (const width of [1440, 1024])
  test(`FR-CTX-17_18_TC-CTX-019_020_what_was_cut_is_listed_and_comes_back_at_${width}`, async ({ page }) => {
    await page.setViewportSize({ width, height: 900 });
    await longChat(page, 200_000);

    await expect(
      panel(page).getByText(/^ส่งประวัติแชต ≈ [\d,]+ จาก [\d,]+ โทเค็น · ลดลง [5-6]\d(\.\d)?%$/),
    ).toBeVisible();
    await expect(cut(page)).toHaveCount(5);
    await expect(cut(page).first()).toContainText("tell me of holidays");
    await expect(cut(page).first()).toContainText("ไม่มีเนื้อหาตรงกับคำถาม");
    await cut(page).first().scrollIntoViewIfNeeded();
    await page.screenshot({ path: `../_to_delete/2026-12-31-row20d/cut-${width}.png` });
    const small = await lastBody(page);
    expect(small).not.toContain("holidays holidays");

    await pull(page, "holidays").click();
    await expect(
      panel(page).getByText("ดึง “tell me of holidays” กลับเข้าบริบทแล้ว — มีผลกับข้อความถัดไป"),
    ).toBeVisible();
    await pull(page, "invoices").click();
    await expect(cut(page).filter({ hasText: "ดึงกลับแล้ว" })).toHaveCount(2);
    await cut(page).first().scrollIntoViewIfNeeded();
    await page.screenshot({ path: `../_to_delete/2026-12-31-row20d/restored-${width}.png` });
    expect(await panel(page).evaluate((el) => el.scrollWidth - el.clientWidth)).toBeLessThanOrEqual(0);

    await ask(page, "go on", "second answer");
    const large = await lastBody(page);
    for (const topic of ["holidays", "invoices"]) expect(large).toContain(`${topic} ${topic}`);
    expect(large.length).toBeGreaterThan(small.length);
    await expect(cut(page)).toHaveCount(4);
  });

test("FR-CTX-18_TC-CTX-048_one_that_would_not_fit_stays_out_and_says_what_to_do", async ({ page }) => {
  await longChat(page, 21_000);
  const before = await panel(page)
    .getByText(/^ส่งประวัติแชต/)
    .textContent();

  // Room for 15,750 tokens: 5 of the long turns, not 6.
  await pull(page, "holidays").click();
  await expect(cut(page).filter({ hasText: "ดึงกลับแล้ว" })).toHaveCount(1);
  await pull(page, "invoices").click();
  await expect(cut(page).filter({ hasText: "ดึงกลับแล้ว" })).toHaveCount(2);

  await pull(page, "football").click();

  await expect(
    panel(page).getByText(
      "ใส่รายการนี้กลับไม่ได้: บริบทจะเกินหน้าต่างของโมเดล — สรุปย่อก่อน หรือเลือกโมเดลที่หน้าต่างใหญ่กว่า",
      { exact: true },
    ),
  ).toBeVisible();
  await expect(pull(page, "football")).toBeEnabled();
  await expect(panel(page).getByText(before!, { exact: true })).toBeVisible();
  expect(await asked(page, "context_item_restore")).toHaveLength(2);
});

test("FR-CTX-18_the_closest_turn_that_had_no_room_is_named_in_the_chat_at_1024", async ({ page }) => {
  await page.setViewportSize({ width: 1024, height: 900 });
  const script = ["one", "two", "three", "four", "five", "six"].map((text) => ({ pieces: [`answer ${text}`] }));
  await toolCore(page, { hasTraces: true, models: ["big"], windows: { big: 200_000 }, script });
  await ask(page, "สวัสดีครับ", "answer one");
  const document = "เอกสารที่ส่งให้ทีม สรุปขั้นตอนไว้หน่อย ".repeat(600);
  await ask(page, `ช่วยอ่านเอกสารนี้ครับ\n${document}`, "answer two");
  await ask(page, "ปรับเมนู", "answer three");
  await ask(page, "เปลี่ยนสีปุ่ม", "answer four");
  await ask(page, "ขอตัวอย่าง", "answer five");

  await ask(page, "สรุปเอกสารที่ส่งให้หน่อยครับ", "answer six");

  const note = thread(page).getByText(/^ไม่ได้ส่ง “ช่วยอ่านเอกสารนี้ครับ .*…” .*“ดึงกลับ”/);
  await expect(note).toBeVisible();
  await note.scrollIntoViewIfNeeded();
  await page.screenshot({ path: "../_to_delete/2026-12-31-row20d/closest-1024.png" });
  expect(await thread(page).evaluate((el) => el.scrollWidth - el.clientWidth)).toBeLessThanOrEqual(0);
});
