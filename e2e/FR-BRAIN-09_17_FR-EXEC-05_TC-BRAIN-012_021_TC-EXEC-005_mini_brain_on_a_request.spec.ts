import { expect, test } from "@playwright/test";
import { askPage, openAsk, request } from "./tool-screens";
import { settle, toolCore } from "./tool-core";

const command = (id: string, extra: Record<string, unknown>) =>
  request(id, {
    toolKey: "builtin:shell",
    args: { command: "npx knex migrate:latest" },
    title: "npx knex migrate:latest",
    target: "C:\\work",
    ...extra,
  });

for (const width of [1440, 1024]) {
  test(`FR-EXEC-05_TC-EXEC-005_the_request_says_what_raised_it_at_${width}`, async ({ page }) => {
    await page.setViewportSize({ width, height: 900 });
    const advice = { kind: "raised", concern: "deletes_data" };
    await askPage(page, [command("p1", { risk: 3, advice, asksEveryTime: true })]);

    const card = page.getByRole("article");
    await expect(card).toContainText("ความเสี่ยง สูงมาก");
    await expect(card.getByText("เสี่ยงกว่าที่กฎอ่านได้: อาจลบหรือเขียนทับข้อมูล")).toBeVisible();
    await expect(card.getByText("แชตนี้จึงกลับไปถามทุกครั้งจนกว่าจะปิดแอป")).toBeVisible();
    await card.getByText("ทำไมต้องขออนุญาต และตัดสินจากอะไร").click();
    await expect(card).toContainText("Mini Brain ยกระดับได้ ลดไม่ได้");
    expect(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth)).toBe(true);
    if (process.env.SHOTS) await page.screenshot({ path: `${process.env.SHOTS}/ask-${width}.png`, fullPage: true });
  });
}

test("FR-BRAIN-09_TC-BRAIN-012_a_failed_look_says_why_it_is_at_the_top_level", async ({ page }) => {
  await askPage(page, [command("p1", { risk: 3, advice: { kind: "failed", reason: "timeout" } })]);

  await expect(page.getByRole("article")).toContainText("จึงถือว่าเสี่ยงสูงสุดไว้ก่อน — ไม่ตอบทันเวลาที่ตั้งไว้");
});

test("FR-EXEC-05_no_concern_adds_nothing_to_the_request", async ({ page }) => {
  await toolCore(page, { pending: [command("p1", { risk: 2, advice: { kind: "no_concern" } })] });
  await openAsk(page);
  await settle(page);

  const card = page.getByRole("article");
  await expect(card).toContainText("ความเสี่ยง สูง");
  await expect(card.locator(".r5-ext")).toHaveCount(0);
});
