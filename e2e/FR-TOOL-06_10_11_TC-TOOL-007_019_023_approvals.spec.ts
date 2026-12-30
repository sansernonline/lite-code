/** Approvals, tool results and tool switches on screen, over the fake core. */
import { expect, test, type Page } from "@playwright/test";
import { input, rail, send, thread } from "./fake-app";
import { asked, settle, toolCore, write, type ToolSetup } from "./tool-core";

const card = (page: Page) => page.getByRole("group", { name: "คำขออนุญาต" });
const openAsk = (page: Page) =>
  rail(page)
    .getByRole("button", { name: /^รออนุมัติ/ })
    .click();
/** The panel stays open from chat to chat; its detail view does not. */
const openDetail = async (page: Page) => {
  await page.getByRole("button", { name: "รายละเอียด", exact: true }).click();
  await page.getByText("เครื่องมือของแชตนี้").click();
};
const goTo = async (page: Page, label: string) => {
  await page.keyboard.press("ControlOrMeta+k");
  const menu = page.getByRole("dialog", { name: "หน้าทั้งหมด" });
  await menu.getByRole("searchbox").fill(label);
  await menu.getByRole("searchbox").press("Enter");
};
async function say(page: Page, text = "เขียนไฟล์ให้หน่อย") {
  await input(page).fill(text);
  await send(page).click();
}
/** A chat where the model has asked to write `calls` files, waiting. */
async function waiting(page: Page, setup: ToolSetup = {}, calls = [write("c1")]) {
  await toolCore(page, { asks: ["fs_write"], script: [{ calls }], ...setup });
  await say(page);
  await expect(card(page)).toBeVisible();
}

test("FR-TOOL-06_TC-TOOL-007_the_card_shows_every_argument_and_the_page_has_three_ways_to_allow", async ({ page }) => {
  const content = `บรรทัดแรก\n${"ย".repeat(3000)}\u202Etxt.exe`;

  await waiting(page, {}, [write("c1", "C:\\work\\erp\\note.txt", content)]);

  // The question that is being answered is not also shown as unanswered.
  await expect(thread(page)).not.toContainText("ยังไม่ได้รับคำตอบของคำถามนี้");

  const args = card(page).getByLabel("อาร์กิวเมนต์ทั้งหมด");
  await expect(args).toContainText("ย".repeat(3000));
  await expect(args).toContainText("\\u{202E}txt.exe");
  await expect(card(page)).toContainText("เขียนไฟล์ fs_write");
  await expect(card(page)).toContainText("C:\\work\\erp\\note.txt");
  await expect(card(page)).toContainText(/ความเสี่ยง ปานกลาง · รอมา \d+ วินาที/);
  await expect(card(page).getByRole("button", { name: "อนุญาต", exact: true })).toBeVisible();
  await expect(card(page).getByRole("button", { name: "ไม่อนุญาต" })).toBeVisible();

  await openAsk(page);

  for (const name of ["อนุญาตครั้งเดียว", "อนุญาตตลอดรอบนี้", "อนุญาตเสมอสำหรับเครื่องมือนี้"])
    await expect(page.getByRole("button", { name })).toBeVisible();
  await expect(page.getByRole("button", { name: /ปิด.*ถาม.*ทั้งหมด/ })).toHaveCount(0);
});

test("FR-TOOL-06_TC-TOOL-019_always_for_a_writing_tool_is_refused_and_leads_to_the_typed_path", async ({ page }) => {
  await waiting(page, {}, [write("c1"), write("c2", "C:\\work\\erp\\second.txt")]);
  await openAsk(page);
  await settle(page);

  await page.getByRole("button", { name: "อนุญาตเสมอสำหรับเครื่องมือนี้" }).click();

  const refusal = page.getByRole("dialog", { name: "อนุญาตเสมอไม่ได้" });
  await expect(refusal).toContainText(
    "เครื่องมือนี้เขียนไฟล์หรือรันคำสั่ง — ระบบอนุญาตเสมอได้เฉพาะรายเส้นทางที่คุณพิมพ์เอง ดูวิธีที่ “ไม่ต้องถามเส้นทางนี้อีก”",
  );
  await refusal.getByRole("button", { name: "ไม่ต้องถามเส้นทางนี้อีก" }).click();
  const drawer = page.getByRole("dialog", { name: "ปิดคำถามนี้เฉพาะเส้นทางนี้" });
  await expect(drawer.getByRole("textbox")).toHaveValue("");
  expect(await asked(page, "pending_decide")).toEqual([]);
  expect(await asked(page, "tool_policy_set")).toEqual([]);

  await drawer.getByRole("textbox").fill("C:\\work\\erp\\tests");
  await drawer.getByRole("button", { name: "เพิ่มรายการ" }).click();
  await expect(drawer.getByRole("list", { name: "รายการที่ไม่ต้องถาม" })).toContainText("C:\\work\\erp\\tests");
  await drawer.getByRole("button", { name: "ลบรายการ C:\\work\\erp\\tests" }).click();
  await expect(drawer.getByText("ยังไม่มีรายการ")).toBeVisible();
  expect(await asked(page, "policy_rule_upsert")).toEqual([{ rule: { kind: "path", value: "C:\\work\\erp\\tests" } }]);
  await drawer.getByRole("button", { name: "ปิด" }).click();
  await settle(page);
  await page.getByRole("button", { name: "อนุญาตครั้งเดียว" }).click();
  await expect(page.getByRole("article")).toContainText("second.txt");
});

test("FR-TOOL-10_TC-TOOL-023_five_presses_run_the_call_once_and_say_it_is_decided", async ({ page }) => {
  await waiting(page);

  await settle(page);

  // Five presses before the screen can redraw.
  await card(page)
    .getByRole("button", { name: "อนุญาต", exact: true })
    .evaluate((button: HTMLButtonElement) => {
      for (let i = 0; i < 5; i++) button.click();
    });

  await expect(page.getByRole("status").filter({ hasText: "คำขอนี้ตัดสินไปแล้ว" })).toBeVisible();
  await expect(card(page)).toHaveCount(0);
  await expect(thread(page)).toContainText("สวัสดีครับ");
  await thread(page).getByText("เขียนไฟล์", { exact: false }).first().click();
  await expect(thread(page).getByText("approved run")).toHaveCount(1);
  // D168: your own repeat is told quietly, and the note leaves by itself.
  await expect(page.getByRole("status").filter({ hasText: "คำขอนี้ตัดสินไปแล้ว" })).toHaveCount(0, {
    timeout: 10_000,
  });
});

test("FR-TOOL-10_TC-TOOL-023_the_repeat_note_is_neutral", async ({ page }) => {
  await waiting(page);
  await settle(page);
  await card(page)
    .getByRole("button", { name: "อนุญาต", exact: true })
    .evaluate((button: HTMLElement) => {
      for (let i = 0; i < 5; i++) button.click();
    });
  const note = page.getByText("คำขอนี้ตัดสินไปแล้ว");
  await expect(note).toHaveCount(1);
  await expect(note).not.toHaveClass(/warm/);
});

test("FR-TOOL-10_TC-TOOL-023_a_press_on_a_request_decided_elsewhere_warns_and_says_when", async ({ page }) => {
  await waiting(page);
  await settle(page);
  await page.evaluate(() => {
    window.__fake.fail.pending_decide = () => "คำขอนี้ตัดสินไปแล้ว (อนุญาตเมื่อ 10:00:00)";
  });
  await card(page).getByRole("button", { name: "อนุญาต", exact: true }).click();

  await expect(page.getByText("คำขอนี้ตัดสินไปแล้ว (อนุญาตเมื่อ 10:00:00)")).toHaveClass(/warm/);
});

test("FR-TOOL-06_the_scope_chosen_is_the_scope_sent_and_a_refusal_is_shown_as_not_done", async ({ page }) => {
  await waiting(page, {}, [write("c1"), write("c2")]);
  await openAsk(page);
  await settle(page);

  await page.getByRole("button", { name: "อนุญาตตลอดรอบนี้" }).click();
  const confirm = page.getByRole("dialog", { name: "อนุญาตตลอดรอบนี้" });
  await expect(confirm).toContainText("ถ้าแชตอ่านเนื้อหาภายนอกหลังจากนี้ จะถามใหม่");
  await confirm.getByRole("button", { name: "ตกลง" }).click();
  await expect(page.getByRole("article")).toContainText("fs_write");
  await settle(page);
  await page.getByRole("button", { name: "ไม่อนุญาต" }).click();

  await expect(page.getByText("ไม่มีอะไรรอคุณอยู่")).toBeVisible();
  expect((await asked(page, "pending_decide")).map((a) => [a.decision, a.scope])).toEqual([
    ["approve", "this_run"],
    ["reject", "this_call"],
  ]);
  await rail(page).getByRole("button", { name: "เขียนไฟล์ให้หน่อย" }).click();
  await expect(thread(page).locator(".r14-call .chip")).toHaveText(["เสร็จ", "ไม่ได้ทำ"]);
});

test("FR-STAT-08_badge_chat_row_and_page_count_the_same_and_follow_a_decision_made_elsewhere", async ({ page }) => {
  await waiting(page);
  const badge = rail(page).getByRole("button", { name: /^รออนุมัติ/ });
  const row = rail(page).getByRole("button", { name: /เขียนไฟล์ให้หน่อย/ });
  await expect(badge).toHaveText("รออนุมัติ1");
  await expect(row.locator(".ag-cnt")).toHaveText("1");
  await openAsk(page);
  await expect(page.getByRole("article")).toHaveCount(1);

  await page.evaluate(() => {
    const [{ pendingId }] = window.__fake.tools.pending.splice(0);
    window.__fake.emit("pending:resolved", { pendingId, resolution: "approved" });
  });

  await expect(page.getByRole("article")).toHaveCount(0);
  await expect(badge).toHaveText("รออนุมัติ0");
  await expect(row.locator(".ag-cnt")).toHaveCount(0);
});

test("FR-STAT-08_the_batch_takes_only_level_1_reads", async ({ page }) => {
  const request = (pendingId: string, toolKey: string, risk: number) => ({
    pendingId,
    conversationId: "chat-9",
    toolKey,
    args: { path: pendingId },
    title: pendingId,
    target: pendingId,
    outside: false,
    advice: null,
    asksEveryTime: false,
    risk,
    waitingSince: 1,
  });
  await toolCore(page, {
    pending: [
      request("read-1", "builtin:fs_read", 0),
      request("read-2", "builtin:fs_read", 1),
      request("shell-1", "builtin:shell", 0),
    ],
  });
  await openAsk(page);

  await page.getByRole("button", { name: "อนุมัติทั้งหมดที่ความเสี่ยงระดับ 1" }).click();
  await page.getByRole("button", { name: "อนุมัติ 1 รายการ" }).click();

  await expect(page.getByRole("article")).toHaveCount(2);
  expect((await asked(page, "pending_decide")).map((a) => a.pendingId)).toEqual(["read-1"]);
});

test("FR-UI-06_14c_deciding_by_keyboard_moves_to_the_next_request_and_escape_approves_nothing", async ({ page }) => {
  const request = (pendingId: string, waitingSince: number) => ({
    pendingId,
    conversationId: "chat-9",
    toolKey: "builtin:fs_write",
    args: { path: pendingId },
    title: pendingId,
    target: pendingId,
    outside: false,
    advice: null,
    asksEveryTime: false,
    risk: 1,
    waitingSince,
  });
  await toolCore(page, { pending: [request("first", 1), request("second", 2)] });
  await openAsk(page);
  const cards = page.getByRole("article");

  await settle(page);
  await cards.first().getByRole("button", { name: "อนุญาตครั้งเดียว" }).focus();
  await page.keyboard.press("Escape");
  expect(await asked(page, "pending_decide")).toEqual([]);
  await cards.first().getByRole("button", { name: "อนุญาตครั้งเดียว" }).press("Enter");

  await expect(cards).toHaveCount(1);
  await expect(cards.first()).toBeFocused();
  await page.keyboard.press("Enter");
  expect(await asked(page, "pending_decide")).toHaveLength(1);
});

test("FR-TOOL-06_a_web_result_is_shown_as_text_and_never_as_markup", async ({ page }) => {
  const result = '<a href="https://x.test">กด</a><img src=x onerror="window.__ran=1">';
  await toolCore(page, {
    result,
    isCut: true,
    script: [{ calls: [["c1", "web", JSON.stringify({ url: "https://x.test/" })]] }],
  });
  await say(page, "เปิดเว็บ");
  await expect(thread(page)).toContainText("สวัสดีครับ");

  await thread(page).getByText("เปิดหน้าเว็บ", { exact: false }).first().click();

  await expect(thread(page).getByText(result)).toBeVisible();
  await expect(thread(page).locator(".r14-call summary")).toContainText("ผลถูกตัด");
  await expect(thread(page).locator(".r14-call a, .r14-call img")).toHaveCount(0);
});

test("FR-TOOL-11_TC-TOOL-013_024_switches_change_the_tokens_of_that_chat_only", async ({ page }) => {
  await toolCore(page);
  await say(page, "แชตที่หนึ่ง");
  await expect(thread(page)).toContainText("สวัสดีครับ");
  await rail(page).getByRole("button", { name: "แชตใหม่" }).click();
  await say(page, "แชตที่สอง");
  await expect(thread(page)).toContainText("สวัสดีครับ");
  await rail(page).getByRole("button", { name: "แชตที่หนึ่ง" }).click();
  await page.getByRole("button", { name: "แผงภาพรวม", exact: true }).click();
  await openDetail(page);
  const total = page.getByText(/^Schema ที่เปิด:/);
  await expect(total).toHaveText("Schema ที่เปิด: 1840 โทเค็น");

  for (const name of ["อ่าน/เขียนไฟล์", "รันคำสั่ง", "เปิดหน้าเว็บ", "รันโปรแกรม"]) {
    await page.getByRole("switch", { name }).click();
    await expect(page.getByRole("switch", { name })).not.toBeChecked();
  }
  await expect(total).toHaveText("Schema ที่เปิด: 0 โทเค็น");

  await rail(page).getByRole("button", { name: "แชตที่สอง" }).click();
  await openDetail(page);
  await expect(total).toHaveText("Schema ที่เปิด: 1840 โทเค็น");
  await rail(page).getByRole("button", { name: "แชตที่หนึ่ง" }).click();
  await openDetail(page);
  await page.getByRole("switch", { name: "รันคำสั่ง" }).click();
  await expect(total).toHaveText("Schema ที่เปิด: 380 โทเค็น");
});

test("FR-TOOL-07_the_policy_page_shows_the_defaults_and_approves_reads_when_switched_on", async ({ page }) => {
  await toolCore(page);
  await goTo(page, "กฎอนุญาตคำสั่ง");
  const row = (name: string) => page.getByRole("row", { name });
  await expect(row("เขียนไฟล์")).toContainText("ถามทุกครั้ง");
  await expect(row("รันคำสั่ง")).toContainText("ถามทุกครั้ง");
  await expect(row("เขียนไฟล์").getByRole("combobox")).toHaveCount(0);
  const reads = page.getByRole("switch", { name: "อ่านโดยไม่ถาม" });
  await expect(reads).toBeChecked();

  await reads.click();
  await expect(reads).not.toBeChecked();
  await reads.click();

  await expect(reads).toBeChecked();
  await expect(page.getByRole("switch", { name: /ถามทุกครั้ง$/ })).toBeDisabled();
  expect((await asked(page, "tool_policy_set")).at(-1)?.policy).toBe("allow_always");
});

for (const width of [1024, 1440])
  test(`FR-UI-05_14c_the_approval_screens_fit_a_${width}_wide_window`, async ({ page }) => {
    await page.setViewportSize({ width, height: 800 });
    const fits = async () =>
      expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(width);
    const inside = async (name: string) => {
      const box = (await page.getByRole("button", { name, exact: true }).first().boundingBox())!;
      expect(box.x + box.width).toBeLessThanOrEqual(width);
    };

    await waiting(page, {}, [write("c1", `C:\\work\\erp\\${"long".repeat(60)}.txt`)]);
    await fits();
    await inside("อนุญาต");
    await openAsk(page);
    await fits();
    await inside("ไม่ต้องถามเส้นทางนี้อีก");
    await goTo(page, "โฟลเดอร์และสิทธิ์ไฟล์");
    await fits();
    await goTo(page, "กฎอนุญาตคำสั่ง");
    await fits();
  });

test("FR-TOOL-06_14c_a_request_after_outside_content_says_so", async ({ page }) => {
  const request = { pendingId: "p", conversationId: "chat-9", toolKey: "builtin:shell", args: { command: "whoami" } };
  await toolCore(page, { pending: [{ ...request, title: "p", target: "", risk: 1, outside: true, waitingSince: 1 }] });

  await openAsk(page);

  await expect(page.getByRole("article").locator(".r5-ext")).toContainText("ภายนอก");
});
