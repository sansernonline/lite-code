import { expect, test, type Page } from "@playwright/test";

const request = (tokensIn: number, estimated = false) => ({
  id: "u1",
  routeLabel: "yolo1",
  modelLabel: "Model A",
  tokensIn,
  tokensOut: 5,
  estimated,
  costUsdMicros: 0,
  ttftMs: 1,
  totalMs: 2,
  status: "ok",
  createdAt: 0,
});
const turn = (requests: unknown[]) => ({
  turnId: "t1",
  status: "done",
  errorCode: null,
  routingRule: "",
  destinations: ["host · yolo1"],
  context: [
    { category: "memory_items", tokens: 100, itemCount: 2 },
    { category: "tool_schemas", tokens: 300, itemCount: 3 },
    { category: "history", tokens: 600, itemCount: 4 },
  ],
  masking: [],
  requests,
});

const item = (name: string, reason: string | null) => ({
  itemRef: name,
  itemType: "message",
  name,
  tokens: 300,
  reason,
  isRestored: false,
});
const ITEMS = {
  sent: [item("คำถามแรก", null), item("คำถามล่าสุด", null)],
  dropped: [item("เรื่องวันหยุด", "ไม่มีเนื้อหาตรงกับคำถาม"), item("เรื่องฟุตบอล", "ไม่มีเนื้อหาตรงกับคำถาม")],
};

/** Stands in for the Rust core: answers by command name. */
async function openLedger(page: Page, traces: unknown[]) {
  await page.addInitScript(
    ({ turns, items }) => {
      const invoke = async (command: string) => {
        if (command === "turn_trace_list") return turns;
        if (command === "context_items_get") return items;
        return command === "tool_list" || command.startsWith("brain_") ? null : [];
      };
      (window as unknown as { __TAURI__: unknown }).__TAURI__ = { core: { invoke, Channel: class {} } };
    },
    { turns: traces, items: ITEMS },
  );
  await page.goto("/");
  await page.getByRole("banner").getByRole("button", { name: "แผงภาพรวม" }).click();
  const panel = page.getByRole("complementary", { name: "ภาพรวม", exact: true });
  await panel.getByRole("button", { name: "รายละเอียด" }).click();
  await panel.getByText("บริบทที่ใช้อยู่").click();
  return panel;
}
const OFF = "ตัวเลขบริบทอาจคลาดเคลื่อน — ระบบจะใช้ตัวนับของผู้ให้บริการเมื่อมี และทำเครื่องหมายว่าเป็นค่าประมาณ";

test("FR-CTX-02_TC-CTX-002_every_kind_of_context_and_a_total_equal_to_what_was_sent", async ({ page }) => {
  const panel = await openLedger(page, [turn([request(1000)])]);

  await expect(panel.getByRole("row")).toHaveCount(10);
  await expect(panel.getByRole("row", { name: /รายการความจำ/ })).toContainText("10010%");
  await expect(panel.getByRole("row", { name: /คำอธิบายเครื่องมือ/ })).toContainText("เกิน 8%");
  await expect(panel.getByRole("row", { name: /รวม/ })).toContainText("1,000100%");
  await expect(panel.getByText(/กิน 30% เกินเกณฑ์เตือน 8%/)).toBeVisible();
  await expect(panel.getByText(OFF)).toHaveCount(0);
});

test("FR-CTX-02_TC-CTX-030_an_empty_chat_holds_nothing", async ({ page }) => {
  const panel = await openLedger(page, []);

  for (const name of [/ประวัติแชต/, /ไฟล์แนบ/, /ทักษะ/])
    await expect(panel.getByRole("row", { name })).toContainText("00%");
  await expect(panel.getByText(/ยังไม่ได้ส่งข้อความ/)).toBeVisible();
});

for (const [why, sent] of [
  ["does_not_add_up", request(1200)],
  ["was_not_counted_by_the_provider", request(1000, true)],
] as const)
  test(`FR-CTX-18_TC-CTX-049_a_ledger_that_${why}_says_so_and_still_shows_everything`, async ({ page }) => {
    const panel = await openLedger(page, [turn([sent])]);

    await expect(panel.getByText(OFF)).toBeVisible();
    await expect(panel.getByRole("row")).toHaveCount(10);
    await panel.getByText("รายการที่ส่ง / ที่ตัดออก").click();
    for (const { name } of [...ITEMS.sent, ...ITEMS.dropped])
      await expect(panel.getByRole("listitem").filter({ hasText: name })).toBeVisible();
  });

for (const width of [1440, 1024])
  test(`FR-CTX-02_the_ledger_fits_the_panel_at_${width}`, async ({ page }) => {
    await page.setViewportSize({ width, height: 900 });
    const panel = await openLedger(page, [turn([request(1000, true)])]);

    const table = panel.locator(".tbl-scroll").first();
    expect(await table.evaluate((el) => el.scrollWidth - el.clientWidth)).toBeLessThanOrEqual(0);
    await page.screenshot({ path: `../_to_delete/2026-12-31-row20a/ledger-${width}.png` });
  });
