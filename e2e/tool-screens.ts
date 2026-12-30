/** How the tool screen specs reach a page with requests waiting. */
import { expect, type Locator, type Page } from "@playwright/test";
import { input, rail, send, thread } from "./fake-app";
import { settle, toolCore } from "./tool-core";

export const openAsk = (page: Page) =>
  rail(page)
    .getByRole("button", { name: /^รออนุมัติ/ })
    .click();
export const goTo = async (page: Page, label: string) => {
  await page.keyboard.press("ControlOrMeta+k");
  const menu = page.getByRole("dialog", { name: "หน้าทั้งหมด" });
  await menu.getByRole("searchbox").fill(label);
  await menu.getByRole("searchbox").press("Enter");
};
export const request = (pendingId: string, extra: Record<string, unknown> = {}) => ({
  pendingId,
  conversationId: "chat-9",
  runId: "r",
  callId: pendingId,
  toolKey: "builtin:fs_write",
  args: { path: `C:\\work\\${pendingId}.txt`, content: `เนื้อหา ${pendingId}` },
  title: pendingId,
  target: `C:\\work\\${pendingId}.txt`,
  outside: false,
  advice: null,
  asksEveryTime: false,
  risk: 1,
  waitingSince: Number(pendingId.replace(/\D/g, "")) || 1,
  ...extra,
});
/** What was approved and ran, one entry a run. */
export const approved = (page: Page) => page.evaluate(() => window.__ran);
export const cancel = (page: Page, id: string) =>
  page.evaluate((pendingId) => {
    const { tools, emit } = window.__fake;
    tools.pending.splice(
      tools.pending.findIndex((p) => p.pendingId === pendingId),
      1,
    );
    emit("pending:resolved", { pendingId, resolution: "cancelled" });
  }, id);
export const centre = async (button: Locator) => {
  await button.scrollIntoViewIfNeeded();
  const box = (await button.boundingBox())!;
  return [box.x + box.width / 2, box.y + box.height / 2] as const;
};

export async function askPage(page: Page, pending: ReturnType<typeof request>[]) {
  await toolCore(page, { pending });
  await openAsk(page);
  await expect(page.getByRole("article")).toHaveCount(pending.length);
  await settle(page);
}

/** A chat whose card has two requests behind it. */
export async function chatCard(page: Page) {
  await toolCore(page);
  await input(page).fill("สวัสดี");
  await send(page).click();
  await expect(thread(page)).toContainText("สวัสดีครับ");
  await page.evaluate(
    (two) => {
      const conversationId = window.__fake.named("turn_begin")[0].conversationId ?? "chat-1";
      window.__fake.tools.pending.push(...two.map((p) => ({ ...p, conversationId })));
      window.__fake.emit("pending:created", { pendingId: two[0].pendingId });
    },
    [request("p1"), request("p2")],
  );
  const card = page.getByRole("group", { name: "คำขออนุญาต" });
  await expect(card).toBeVisible();
  await settle(page);
  return card;
}
