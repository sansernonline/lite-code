import { expect, test, type Page } from "@playwright/test";
import { addOllama, fakeCore, rail } from "./fake-app";

const BRAIN = "ผลประเมินเปิด/ปิด Mini Brain";
const CONTEXT = "ผลประเมินการคัดบริบท";
const SHOTS = "../_to_delete/2026-12-31-row21";
// Holds some of the facts of each set, so the two ways do not score alike.
const REPLIES = ["8443 LD-7291 42 45 404 350 640 teal", "8443 5544 PostgreSQL 750 1020 205 LD-7291 350 7291"];

// One for the answers, and one that Mini Brain can use.
const MODELS = ["llama3", "ministral-3:3b"];

const part = (page: Page, name: string) => page.getByRole("region", { name });
const start = (page: Page) => page.getByRole("button", { name: "เริ่มประเมิน" });

async function openBrain(page: Page) {
  await rail(page).getByRole("button", { name: "แชตใหม่" }).click();
  await page.getByRole("button", { name: "ตัวเลือกเพิ่มเติม" }).click();
  await page.getByRole("button", { name: "ตั้งค่า Mini Brain" }).click();
  await expect(part(page, BRAIN)).toBeVisible();
}
async function openApp(page: Page, options: Parameters<typeof fakeCore>[1] = {}) {
  await fakeCore(page, { brain: {}, evalReplies: REPLIES, models: MODELS, ...options });
  await addOllama(page);
  await openBrain(page);
}

for (const width of [1440, 1024])
  test(`TC-BRAIN-018_TC-CTX-021_both_sets_run_from_the_page_at_${width}`, async ({ page }) => {
    test.setTimeout(120_000);
    await page.setViewportSize({ width, height: 900 });
    await openApp(page);

    for (const [name, count, base] of [
      [BRAIN, 55, "เมื่อปิด"],
      [CONTEXT, 35, "เมื่อส่งทั้งหมด"],
    ] as const) {
      const shot = `${SHOTS}/eval-${count}`;
      await part(page, name).getByRole("button", { name: "รันประเมิน" }).click();
      const dialog = page.getByRole("dialog", { name: name.replace("ผล", "รัน") });
      await expect(dialog).toContainText(`ถาม ${count} ข้อ`);
      await expect(dialog).toContainText("ค่าใช้จ่ายโดยประมาณ ฿0.00");
      await expect(dialog).toContainText("คำตอบยาวครั้งละ 300 โทเค็น");
      await page.screenshot({ path: `${shot}-start-${width}.png` });
      await start(page).click();

      await expect(part(page, name)).toContainText(`คะแนน${base}`, { timeout: 60_000 });
      await expect(part(page, name)).toContainText(/ดีขึ้น \d+ ข้อ · เท่าเดิม \d+ ข้อ · แย่ลง \d+ ข้อ/);
      await expect(part(page, name)).toContainText("จุดเปอร์เซ็นต์");
      await expect(part(page, name)).toContainText("ใช้ไปจริงกับทุกข้อที่มีผล");
      await expect(part(page, name)).toContainText("ยังไม่มีคนยืนยัน");
      await expect(part(page, name)).not.toContainText("ผ่าน");
      await part(page, name).scrollIntoViewIfNeeded();
      await page.screenshot({ path: `${shot}-result-${width}.png` });
    }

    await part(page, BRAIN).getByRole("button", { name: "ดูรายข้อ" }).click();
    const details = page.getByRole("dialog", { name: "ผลประเมินรายข้อ (55 จาก 55)" });
    await expect(details.getByRole("row")).toHaveCount(56);
    await expect(details).toContainText("พอร์ตของเซิร์ฟเวอร์ทดสอบคืออะไร");
    await page.screenshot({ path: `${SHOTS}/eval-details-${width}.png` });
    await page.keyboard.press("Escape");

    // Nothing of it is in the user's chats.
    expect(await page.evaluate(() => JSON.parse(localStorage.getItem("fake.db")!).conversations)).toEqual([]);
  });

/**
 * A stored run, as the core kept it.
 * `rest` and `last` change the side with Mini Brain, of every case but the last and of the last.
 */
async function withRun(page: Page, run: object, caseCount: number, { rest = {}, last = {} } = {}) {
  await openApp(page);
  await page.evaluate(
    ([given, count, others, final]) => {
      const answer = { score: 1, errorCode: null, tokensIn: 9, tokensOut: 1, costUsdMicros: null, totalMs: 900 };
      const side = { ...answer, isBrainUsed: true };
      const cases = Array.from({ length: count }, (_, i) => ({
        caseId: `x-${i}`,
        base: side,
        tested: { ...side, ...(i === count - 1 ? final : others) },
      }));
      const stored = {
        id: "run-1",
        datasetVersion: "D v0",
        routeLabel: "Cloud",
        modelLabel: "big",
        startedAt: 0,
        cases,
      };
      localStorage.setItem("fake.evals", JSON.stringify([{ ...stored, ...given }]));
    },
    [run, caseCount, rest, last] as const,
  );
  await page.reload();
  await expect(page.getByRole("heading", { name: /วันนี้อยากให้ช่วยอะไร/ })).toBeVisible({ timeout: 20_000 });
  await openBrain(page);
}

test("TC-BRAIN-036_a_run_cut_by_closing_the_app_is_shown_with_its_20_results", async ({ page }) => {
  await withRun(page, { suite: "brain", caseCount: 50, finishedAt: null }, 20);

  await expect(part(page, BRAIN)).toContainText(
    "รันชุดประเมินไม่จบ (ทำได้ 20 จาก 50 ข้อ) — ลองรันใหม่ ผลบางส่วนถูกเก็บไว้แล้ว",
  );
  await part(page, BRAIN).scrollIntoViewIfNeeded();
  await page.screenshot({ path: `${SHOTS}/eval-cut.png` });
  await part(page, BRAIN).getByRole("button", { name: "ดูรายข้อ" }).click();
  await expect(page.getByRole("dialog").getByRole("row")).toHaveCount(21);
});

test("TC-CTX-050_29_cases_are_not_enough", async ({ page }) => {
  await withRun(page, { suite: "context", caseCount: 29, finishedAt: 1 }, 29);

  await expect(part(page, CONTEXT)).toContainText("ชุดนี้ต้องมีผลอย่างน้อย 30 ข้อ");
  await expect(part(page, CONTEXT)).not.toContainText("ผ่าน");
});

test("FR-BRAIN-14_an_unknown_price_is_said_first_and_a_run_can_be_stopped", async ({ page }) => {
  await openApp(page, { models: ["big-cloud", "ministral-3:3b"] });
  await part(page, BRAIN).getByRole("button", { name: "รันประเมิน" }).click();
  await expect(page.getByRole("dialog")).toContainText("ไม่ทราบราคาของโมเดลนี้");
  await start(page).click();

  const stop = part(page, BRAIN).getByRole("button", { name: "หยุด" });
  await expect(part(page, BRAIN)).toContainText(/ทำแล้ว [1-9]\d* จาก 55 ข้อ/);
  await stop.click();

  await expect(part(page, BRAIN)).toContainText(/รันชุดประเมินไม่จบ \(ทำได้ \d+ จาก 55 ข้อ\)/);
  await expect(part(page, CONTEXT).getByRole("button", { name: "รันประเมิน" })).toBeEnabled();
});

test("FR-BRAIN-14_nothing_is_paid_for_while_mini_brain_has_no_model", async ({ page }) => {
  await openApp(page, { models: ["llama3"] });

  await part(page, BRAIN).getByRole("button", { name: "รันประเมิน" }).click();
  await expect(page.getByRole("dialog").getByRole("alert")).toContainText("Mini Brain ยังไม่มีโมเดลที่ใช้ได้");
  await expect(page.getByRole("dialog")).toContainText("ค่าใช้จ่ายโดยประมาณ");
  await expect(start(page)).toBeDisabled();
  await page.screenshot({ path: `${SHOTS}/eval-no-model.png` });
  await page.keyboard.press("Escape");

  // The other set does not need it.
  await part(page, CONTEXT).getByRole("button", { name: "รันประเมิน" }).click();
  await expect(start(page)).toBeEnabled();
});

test("FR-BRAIN-14_failed_questions_and_a_mini_brain_that_never_looked_are_told", async ({ page }) => {
  const failed = { score: null, errorCode: "rate_limited", isBrainUsed: false };
  await withRun(page, { suite: "brain", caseCount: 50, finishedAt: 1 }, 50, {
    rest: { isBrainUsed: false },
    last: failed,
  });

  await expect(part(page, BRAIN)).toContainText("Mini Brain ไม่ได้ดูคำถามข้อใดเลย");
  await expect(part(page, BRAIN)).not.toContainText("ดีขึ้น");
  await expect(part(page, BRAIN)).toContainText("ถามไม่สำเร็จ 1 ข้อ");
  await part(page, BRAIN).scrollIntoViewIfNeeded();
  await page.screenshot({ path: `${SHOTS}/eval-not-looked.png` });
  await part(page, BRAIN).getByRole("button", { name: "ดูรายข้อ" }).click();
  await expect(page.getByRole("dialog")).toContainText("ถามไม่สำเร็จ (ปลายทางจำกัดความถี่)");
});
