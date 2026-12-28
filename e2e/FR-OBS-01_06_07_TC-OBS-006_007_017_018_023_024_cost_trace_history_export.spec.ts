import { expect, test, type Page } from "@playwright/test";

/** Stands in for the Rust core: answers by command name from `window.core`, which a test may change. */
async function fakeCore(page: Page, answers: Record<string, unknown>) {
  await page.addInitScript((initial) => {
    const w = window as unknown as { core: Record<string, unknown>; __TAURI__: unknown };
    w.core = initial;
    const invoke = async (command: string) => {
      const answer = w.core[command];
      if (typeof answer === "string") throw answer;
      // One thing, not a list: no tool list, and a core without Mini Brain.
      return answer ?? (command === "tool_list" || command.startsWith("brain_") ? null : []);
    };
    w.__TAURI__ = { core: { invoke, Channel: class {} } };
  }, answers);
  await page.goto("/");
  await expect(page.getByRole("heading", { name: /วันนี้อยากให้ช่วยอะไร/ })).toBeVisible();
}

const panel = (page: Page) => page.getByRole("complementary", { name: "ภาพรวม", exact: true });
const goTo = async (page: Page, label: string) => {
  await page.keyboard.press("ControlOrMeta+k");
  await page.getByRole("dialog", { name: "หน้าทั้งหมด" }).getByRole("searchbox").fill(label);
  await page.keyboard.press("Enter");
};
const openCost = async (page: Page) => {
  await page.getByRole("banner").getByRole("button", { name: "แผงภาพรวม" }).click();
  await panel(page).getByRole("button", { name: "รายละเอียด" }).click();
  await panel(page).getByText("ค่าใช้จ่ายแชต").click();
};
const model = (modelLabel: string, costUsdMicros: number) => ({
  modelLabel,
  requests: 1,
  costUsdMicros,
  unknownCost: 0,
});
const request = (i: number) => ({
  id: `u${i}`,
  routeLabel: "yolo1",
  modelLabel: `Model ${i}`,
  tokensIn: 1000,
  tokensOut: 500,
  estimated: false,
  costUsdMicros: 30_000,
  ttftMs: 410,
  totalMs: 2500,
  status: "ok",
  createdAt: 0,
});

test("FR-OBS-07_TC-OBS-007_the_detail_view_shows_cost_by_model_and_the_exact_total", async ({ page }) => {
  await fakeCore(page, { usage_cost_by_model: [model("Model A", 36_111), model("Model B", 22_222)] });

  await openCost(page);

  await expect(panel(page).getByRole("row", { name: /Model A/ })).toContainText("฿1.30");
  await expect(panel(page).getByRole("row", { name: /Model B/ })).toContainText("฿0.80");
  await expect(panel(page).getByRole("row", { name: /รวม/ })).toContainText("฿2.10");
});

test("FR-OBS-07_TC-OBS-024_zero_with_no_model_row_then_one_row_equal_to_the_total", async ({ page }) => {
  await fakeCore(page, { usage_cost_by_model: [] });
  await openCost(page);
  await expect(panel(page).getByRole("row", { name: /รวม/ })).toContainText("฿0.00");
  await expect(panel(page).getByRole("row")).toHaveCount(2);

  await panel(page).getByRole("button", { name: "‹ ภาพรวม" }).click();
  await page.evaluate(
    (row) => {
      (window as unknown as { core: Record<string, unknown> }).core.usage_cost_by_model = [row];
    },
    model("Model A", 36_111),
  );
  await panel(page).getByRole("button", { name: "รายละเอียด" }).click();
  await panel(page).getByText("ค่าใช้จ่ายแชต").click();

  await expect(panel(page).getByRole("row")).toHaveCount(3);
  await expect(panel(page).getByRole("row", { name: /Model A/ })).toContainText("฿1.30");
  await expect(panel(page).getByRole("row", { name: /รวม/ })).toContainText("฿1.30");
});

test("FR-OBS-01_TC-OBS-018_the_history_page_lists_5_requests_with_every_figure", async ({ page }) => {
  await fakeCore(page, { usage_record_list: [1, 2, 3, 4, 5].map(request) });

  await goTo(page, "ประวัติงาน");

  const rows = page.getByRole("region", { name: "รายการคำขอ" }).getByRole("row");
  await expect(rows).toHaveCount(6);
  for (const cell of ["Model 5", "1,000 / 500", "฿1.08", "0.41 วิ", "2.50 วิ"])
    await expect(rows.nth(5)).toContainText(cell);
});

const trace = {
  turnId: "t1",
  status: "done",
  errorCode: null,
  routingRule: "auto-route: งานโค้ด",
  destinations: ["api.anthropic.com · yolo1"],
  context: [{ category: "attachments", tokens: 900, itemCount: 1 }],
  masking: [{ kind: "api_key", count: 2 }],
  requests: [request(1)],
};

async function openTrace(page: Page, turn: unknown) {
  await fakeCore(page, { turn_trace_list: [turn] });
  await page.getByRole("banner").getByRole("button", { name: "แผงภาพรวม" }).click();
  await panel(page).getByRole("button", { name: "รายละเอียด" }).click();
  await panel(page).getByText("ร่องรอยของข้อความนี้").click();
}

test("FR-OBS-06_TC-OBS-006_the_trace_shows_every_step_of_a_turn", async ({ page }) => {
  await openTrace(page, trace);

  for (const text of [
    "auto-route: งานโค้ด",
    "ไฟล์แนบ 900 โทเค็น",
    "2 รายการ (กุญแจ 2)",
    "api.anthropic.com · yolo1",
    "TTFT 0.41 วิ",
  ])
    await expect(panel(page)).toContainText(text);
});

test("FR-OBS-06_TC-OBS-023_a_failed_summary_shows_the_context_and_no_destination", async ({ page }) => {
  await openTrace(page, {
    ...trace,
    status: "error",
    errorCode: "compaction_failed",
    destinations: [],
    requests: [],
  });

  await expect(panel(page).getByRole("alert")).toHaveText(
    "สรุปบริบทไม่สำเร็จ จึงยังไม่ได้ส่ง — ข้อความทั้งหมดยังอยู่ครบ ลองใหม่ หรือเลือกโมเดลที่หน้าต่างบริบทใหญ่กว่า",
  );
  await expect(panel(page)).toContainText("ไฟล์แนบ 900 โทเค็น");
  await expect(panel(page).locator("dt:text('ปลายทางที่เรียก') + dd")).toHaveText("0 รายการ");
});

test("FR-DATA-02_TC-DATA-017_a_folder_that_cannot_be_written_is_explained_on_the_settings_page", async ({ page }) => {
  await fakeCore(page, { data_export_all: "export_denied" });
  await goTo(page, "ตั้งค่าทั่วไป");

  await page.getByRole("button", { name: "ส่งออกข้อมูลของฉันทั้งหมด" }).click();

  await expect(page.getByRole("status")).toHaveText(
    "ส่งออกไม่สำเร็จ: ไม่มีสิทธิ์เขียนในโฟลเดอร์นี้ — เลือกโฟลเดอร์อื่นหรือเว้นพื้นที่ แล้วลองใหม่ ข้อมูลเดิมไม่ถูกแตะ",
  );
});

test("FR-OBS-07_the_footer_reads_again_when_a_request_finishes_and_never_calls_unknown_zero", async ({ page }) => {
  await fakeCore(page, { usage_cost_by_model: [] });
  await page.getByRole("banner").getByRole("button", { name: "แผงภาพรวม" }).click();
  await expect(panel(page)).toContainText("บริบท 0% · ฿0.00");

  await page.evaluate(
    (row) => {
      (window as unknown as { core: Record<string, unknown> }).core.usage_cost_by_model = [row];
      window.dispatchEvent(new Event("lite-code:usage-recorded"));
    },
    { ...model("Model A", 0), unknownCost: 1 },
  );

  await expect(panel(page)).toContainText("บริบท 0% · ไม่ทราบราคา");
});
