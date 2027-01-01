import { expect, test, type Page } from "@playwright/test";
import { input, send, thread } from "./fake-app";
import { asked, toolCore } from "./tool-core";

const SHOTS = "../_to_delete/2027-01-01-row22";
const TOPICS = ["database", "holidays", "football", "invoices", "painting", "sculpture", "airplane", "keyboard"];
/** About 2,900 tokens. */
const about = (topic: string) => `${topic} `.repeat(Math.ceil(11_600 / (topic.length + 1)));
const panel = (page: Page) => page.getByRole("complementary", { name: "ภาพรวม", exact: true });

async function ask(page: Page, text: string, answer: string) {
  await input(page).fill(text);
  await send(page).click();
  await expect(thread(page).locator(".msg:not(.me)").last()).toContainText(answer);
  await expect(send(page)).toBeVisible();
}

/** Mini Brain, as the core tells of it, names the turn about football. */
const addsFootball = (page: Page) =>
  page.evaluate(() => {
    const { brain, messages } = window.__fake;
    const { id } = messages["chat-1"].find((m) => m.contentJson.includes("tell me of football"))!;
    brain.context = [id];
    const nothing = { rewriteReason: null, rewrittenText: null, editedText: null, rewriteMs: null, routeMs: null };
    const decision = {
      ...{ ...nothing, routeReason: null, routeConfidence: null, routeMin: null, isAnsweredHere: false },
      ...{ model: "ministral-3:3b", isOnDevice: true, intent: "question", reason: null, durationMs: 210 },
      ...{ rewriteResult: "none", contextReason: null, contextMs: 180, contextCount: 1, notRun: ["skill"] },
      promptVersions: { intent: "PR-BRAIN-INTENT-001 v2", context: "PR-BRAIN-CONTEXT-001 v1" },
    };
    brain.outcome = { state: "ran", isNoticeDue: false, isKeyUnreadable: false, decision };
  });

for (const width of [1440, 1024])
  test(`FR-BRAIN-03_FR-CTX-17_18_a_turn_added_back_is_listed_with_its_reason_at_${width}`, async ({ page }) => {
    await page.setViewportSize({ width, height: 900 });
    const script = [...TOPICS.map(about), "the answer"].map((text) => ({ pieces: [text] }));
    await toolCore(page, { hasTraces: true, models: ["big"], windows: { big: 200_000 }, script });
    for (const topic of TOPICS) await ask(page, `tell me of ${topic}`, `${topic} ${topic}`);
    await addsFootball(page);

    await ask(page, "why so", "the answer");

    const body = (await asked(page, "provider_request")).filter((a) => a.request.body).at(-1)!.request.body;
    expect(body).toContain("football football");
    expect(body).not.toContain("holidays holidays");
    if (!(await panel(page).isVisible()))
      await page.getByRole("banner").getByRole("button", { name: "แผงภาพรวม" }).click();
    await panel(page).getByRole("button", { name: "รายละเอียด" }).click();
    await panel(page).getByText("บริบทที่ใช้อยู่").click();
    await panel(page).getByText("รายการที่ส่ง / ที่ตัดออก", { exact: true }).click();
    const added = panel(page).locator(".sent-list li").filter({ hasText: "football" });
    await expect(added).toContainText("Mini Brain เห็นว่าคำถามนี้ใช้ช่วงนี้");
    await expect(panel(page).getByText("Mini Brain เห็นว่าคำถามนี้ใช้ช่วงนี้")).toHaveCount(1);
    await expect(panel(page).getByRole("button", { name: /^ดึงกลับ tell me of/ })).toHaveCount(3);
    await added.scrollIntoViewIfNeeded();
    await page.screenshot({ path: `${SHOTS}/22b-added-${width}.png` });

    await panel(page).getByText("ร่องรอยของข้อความนี้").click();
    const step = panel(page).getByRole("region", { name: "Mini Brain" });
    await expect(step).toContainText("ช่วงเก่าที่เพิ่มกลับ");
    await expect(step).toContainText("180 มิลลิวินาที");
    await step.getByText("ช่วงเก่าที่เพิ่มกลับ").scrollIntoViewIfNeeded();
    await page.screenshot({ path: `${SHOTS}/22b-trace-${width}.png` });
    expect(await panel(page).evaluate((el) => el.scrollWidth - el.clientWidth)).toBeLessThanOrEqual(0);
  });

for (const width of [1440, 1024])
  test(`FR-BRAIN-08_10_the_trace_says_that_it_went_silent_at_${width}`, async ({ page }) => {
    await page.setViewportSize({ width, height: 900 });
    await toolCore(page, { hasTraces: true, script: [{ pieces: ["hello"] }, { pieces: ["the answer"] }] });
    await ask(page, "tell me of football", "hello");
    await addsFootball(page);
    await page.evaluate(() => {
      const outcome = window.__fake.brain.outcome as { decision: object };
      Object.assign(outcome.decision, { contextReason: "paused", contextMs: 0, contextCount: null });
    });

    await ask(page, "why so", "the answer");

    if (!(await panel(page).isVisible()))
      await page.getByRole("banner").getByRole("button", { name: "แผงภาพรวม" }).click();
    await panel(page).getByRole("button", { name: "รายละเอียด" }).click();
    await panel(page).getByText("ร่องรอยของข้อความนี้").click();
    const step = panel(page).getByRole("region", { name: "Mini Brain" });
    await expect(step).toContainText("ตอบไม่ทันสองครั้งติดกัน จึงหยุดถามไว้ก่อน");
    await step.getByText("ช่วงเก่าที่เพิ่มกลับ").scrollIntoViewIfNeeded();
    await page.screenshot({ path: `${SHOTS}/22b-paused-${width}.png` });
    expect(await panel(page).evaluate((el) => el.scrollWidth - el.clientWidth)).toBeLessThanOrEqual(0);
  });
