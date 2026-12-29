/** Row 16f: every page has its five states, in plain words, a few clicks away. */
import { expect, test, type Page } from "@playwright/test";
import { PAGE_GROUPS, pageLabel } from "../src/ui/shell/logic/nav";
import { addOllama, fakeCore, input, rail, send, thread } from "./fake-app";
import { toolCore, write } from "./tool-core";
import { openAsk } from "./tool-screens";

const PAGES = PAGE_GROUPS.flatMap((group) => group.pages).filter(({ id }) => id !== "home");
const main = (page: Page) => page.getByRole("main");
const goTo = async (page: Page, id: string) => {
  await rail(page).getByRole("button", { name: "เพิ่มเติม" }).click();
  const menu = page.getByRole("dialog", { name: "หน้าทั้งหมด" });
  await menu.getByRole("button", { name: pageLabel(id), exact: true }).click();
  await expect(page.getByRole("heading", { name: pageLabel(id), level: 2, exact: true })).toBeVisible();
};
const breakRead = (page: Page, command: string) =>
  page.evaluate((name) => void (window.__fake.fail[name] = "db_failed"), command);
const mend = (page: Page, command: string) => page.evaluate((name) => void delete window.__fake.fail[name], command);
const CODE = /\b(FR|BR|UC|TC|EASE|NFR|CON)-[A-Z0-9]|\b[a-z]+_(failed|record|range|only)\b/;

async function sweep(page: Page, pages: typeof PAGES) {
  for (const { id, label } of pages) {
    await goTo(page, id);
    await expect(main(page).locator("[aria-busy=true]")).toHaveCount(0);
    const words = await page.locator("body").innerText();
    expect(words, label).not.toMatch(CODE);
    expect(words, label).not.toContain("ชิ้นงานนี้");
    // The legend is a page to read: nothing to press there.
    if (id !== "legend") await expect(main(page).getByRole("button").first(), label).toBeVisible();
  }
}

test("FR-EASE-09_TC-EASE-012_no_page_of_the_easy_mode_shows_a_code_or_is_a_dead_end", async ({ page }) => {
  test.setTimeout(180_000);
  await toolCore(page);
  // The tool fake has no Mini Brain: the next test opens that page.
  await sweep(
    page,
    PAGES.filter(({ id }) => id !== "brain"),
  );
});

test("FR-EASE-09_TC-EASE-012_the_mini_brain_page_shows_no_code", async ({ page }) => {
  await fakeCore(page, { brain: {} });
  await sweep(
    page,
    PAGES.filter(({ id }) => id === "brain"),
  );
});

test("FR-EASE-07_TC-EASE-009_a_page_not_built_yet_says_so_and_leads_to_the_chat", async ({ page }) => {
  await toolCore(page);
  await goTo(page, "out");

  await expect(main(page)).toContainText("ยังใช้ไม่ได้ในรุ่นนี้");
  await main(page).getByRole("button", { name: "ไปที่แชต" }).click();

  await expect(input(page)).toBeVisible();
});

const READS = [
  {
    id: "conn",
    command: "connection_list",
    failed: "อ่านรายการเชื่อมต่อไม่ได้",
    ready: "ยังไม่มีการเชื่อมต่อ",
    next: "เริ่มตั้งค่า",
  },
  { id: "hist", command: "usage_record_list", failed: "อ่านประวัติไม่ได้", ready: "ยังไม่มีประวัติ", next: "ไปที่แชต" },
  {
    id: "files",
    command: "grant_list",
    failed: "อ่านรายการสิทธิ์ไม่ได้",
    ready: "ยังไม่ได้ให้สิทธิ์โฟลเดอร์ใด",
    next: "ให้สิทธิ์โฟลเดอร์",
  },
  { id: "ask", command: "pending_list", failed: "อ่านคำขอไม่ได้", ready: "ไม่มีอะไรรอคุณอยู่", next: "ดูงานที่ทำอยู่" },
];
for (const { id, command, failed, ready, next } of READS) {
  test(`FR-EASE-07_TC-EASE-009_${id}_is_a_skeleton_while_it_reads_then_says_it_is_empty`, async ({ page }) => {
    await fakeCore(page, { held: [command] });
    await goTo(page, id);
    await expect(main(page).locator("[aria-busy=true] .skel").first()).toBeVisible();
    await expect(main(page)).not.toContainText(ready);

    await page.evaluate(() => {
      (window as any).__config.held = [];
      (window as any).__release();
    });

    await expect(main(page)).toContainText(ready);
    await expect(main(page).getByRole("button", { name: next }).last()).toBeVisible();
    await expect(main(page).locator("[aria-busy=true]")).toHaveCount(0);
  });

  test(`FR-EASE-07_TC-EASE-009_${id}_says_what_failed_and_reads_again`, async ({ page }) => {
    await fakeCore(page, { fail: { [command]: "db_failed" } });
    await goTo(page, id);
    const problem = main(page).getByRole("alert");
    await expect(problem).toContainText(failed);
    await expect(problem).not.toContainText(CODE);
    await expect(main(page)).not.toContainText(ready);
    await expect(problem.getByRole("button", { name: "กลับไปหน้าแรก" })).toBeVisible();

    await page.evaluate(() => void ((window as any).__config.fail = {}));
    await problem.getByRole("button", { name: "ลองอีกครั้ง" }).click();

    await expect(main(page)).toContainText(ready);
  });
}

test("FR-EASE-07_TC-EASE-009_requests_on_screen_stay_when_the_list_cannot_be_read_again", async ({ page }) => {
  await toolCore(page, { asks: ["fs_write"], script: [{ calls: [write("w1")] }] });
  await input(page).fill("เขียนไฟล์");
  await send(page).click();
  await expect(page.getByRole("group", { name: "คำขออนุญาต" })).toBeVisible();
  await openAsk(page);
  await breakRead(page, "pending_list");
  await page.evaluate(() => window.__fake.emit("pending:created", {}));

  await expect(main(page).getByRole("alert")).toContainText("ส่วนหนึ่งของหน้านี้อ่านไม่ได้ตอนนี้");
  await expect(main(page).getByRole("article")).toHaveCount(1);
  await mend(page, "pending_list");
  await main(page).getByRole("button", { name: "ลองอ่านอีกครั้ง" }).click();

  await expect(main(page).getByRole("alert")).toHaveCount(0);
});

test("FR-EASE-07_TC-EASE-009_the_rules_page_claims_nothing_it_has_not_read", async ({ page }) => {
  await toolCore(page);
  await breakRead(page, "policy_rule_list");
  await goTo(page, "policy");

  await expect(main(page).getByRole("alert")).toContainText("รายการที่ไม่ต้องถาม");
  await expect(main(page)).not.toContainText("ยังไม่มีรายการ");
  await mend(page, "policy_rule_list");
  await main(page).getByRole("button", { name: "ลองอ่านอีกครั้ง" }).click();

  await expect(main(page)).toContainText("ยังไม่มีรายการ");
});

test("FR-EASE-07_TC-EASE-009_the_warning_leaves_when_the_grants_are_read_some_other_way", async ({ page }) => {
  await toolCore(page);
  await breakRead(page, "grant_list");
  await goTo(page, "files");
  await expect(main(page).getByRole("alert")).toHaveCount(1);
  await mend(page, "grant_list");

  await page.evaluate(() => window.__fake.emit("grant:expired", {}));

  await expect(main(page).getByRole("table")).toBeVisible();
  await expect(main(page).getByRole("alert")).toHaveCount(0);
});

for (const id of ["safe", "policy"])
  test(`FR-EASE-07_TC-EASE-009_${id}_says_once_that_the_settings_are_unread`, async ({ page }) => {
    await toolCore(page);
    await breakRead(page, "tool_list");
    await goTo(page, id);

    await expect(main(page).getByRole("alert")).toHaveCount(1);
    await expect(main(page).getByRole("alert")).not.toContainText(CODE);
    await mend(page, "tool_list");
    await main(page).getByRole("button", { name: "ลองอ่านอีกครั้ง" }).click();

    await expect(main(page).getByRole("alert")).toHaveCount(0);
  });

test("FR-EASE-07_TC-EASE-009_a_setting_never_read_is_not_drawn_as_off", async ({ page }) => {
  await fakeCore(page, { fail: { tool_list: "db_failed" } });
  await goTo(page, "policy");

  await expect(main(page).getByRole("alert").first()).toContainText("ค่าเริ่มต้นของเครื่องมือ");
  await expect(main(page).getByRole("switch", { name: /ถามทุกครั้ง/ })).toBeVisible();
  await expect(main(page).getByRole("switch", { name: "อ่านโดยไม่ถาม" })).toHaveCount(0);
});

// The words of the third follow the menu: the page is called “ประวัติงาน” (D188).
test("FR-EASE-09_TC-EASE-026_the_three_problems_are_in_plain_words", async ({ page }) => {
  await fakeCore(page);
  await goTo(page, "new");
  const start = main(page).getByRole("button", { name: "เริ่มงาน" });
  await start.click();
  await expect(page.getByRole("alert")).toContainText("ยังไม่ได้พิมพ์โจทย์");
  await expect(page.locator("body")).not.toContainText(CODE);

  await main(page).getByRole("textbox").first().fill("สรุปไฟล์นี้");
  await start.click();
  await expect(page.getByRole("alert")).toContainText("ยังไม่มีโมเดลที่ใช้ได้");
  await expect(page.locator("body")).not.toContainText(CODE);

  // Its own page: the first one is wired to a core.
  const sample = await page.context().newPage();
  await sample.goto("/?mock=spend");
  await goTo(sample, "run");
  await expect(main(sample)).toContainText("อ่านยอดค่าใช้จ่ายไม่ได้ เพราะต่อบัญชี yolo1 ไม่ติด");
  await expect(sample.locator("body")).not.toContainText(CODE);
});

test("FR-EASE-09_TC-EASE-012_a_term_has_its_meaning_in_the_same_place", async ({ page }) => {
  await toolCore(page);
  await input(page).fill("สวัสดี");
  await send(page).click();
  await expect(thread(page)).toContainText("สวัสดีครับ");
  await page.getByRole("banner").getByRole("button", { name: "แผงภาพรวม" }).click();
  const panel = page.getByRole("complementary");
  await panel.getByRole("button", { name: "รายละเอียด" }).click();
  await panel.getByText("เครื่องมือของแชตนี้").click();
  await expect(panel).toContainText("schema = คำอธิบายเครื่องมือ");
  await expect(panel).toContainText("โทเค็น = หน่วยนับข้อความ");
});

test("FR-EASE-09_TC-EASE-012_the_history_says_what_its_columns_mean", async ({ page }) => {
  await fakeCore(page);
  await addOllama(page);
  await rail(page)
    .getByRole("button", { name: /^แชตใหม่/ })
    .click();
  await input(page).fill("สวัสดี");
  await send(page).click();
  await expect(thread(page)).toContainText("สวัสดีจากโมเดลจริง");

  await goTo(page, "hist");
  await expect(main(page)).toContainText("TTFT = เวลาที่รอคำแรก");
  await expect(main(page)).toContainText("โทเค็น = หน่วยนับข้อความ");
});

test("FR-EASE-01_TC-EASE-019_a_new_account_starts_at_the_message_box_with_nothing_waiting", async ({ page }) => {
  await toolCore(page);

  await expect(input(page)).toBeVisible();
  await expect(rail(page).getByRole("button", { name: /^รออนุมัติ/ })).toHaveText(/รออนุมัติ\s*0$/);
  await expect(page.getByRole("alert")).toHaveCount(0);
  await goTo(page, "out");
});

/** Counts the clicks from the chat to `done`. */
async function clicks(page: Page, steps: (() => Promise<void>)[], done: () => Promise<void>) {
  await page.evaluate(() => {
    const isCounting = "__clicks" in window;
    (window as any).__clicks = 0;
    if (!isCounting) addEventListener("click", (e) => e.isTrusted && e.detail > 0 && (window as any).__clicks++, true);
  });
  for (const step of steps) await step();
  await done();
  return page.evaluate(() => (window as any).__clicks as number);
}

test("FR-EASE-01_TC-EASE-018_everyday_work_takes_three_clicks_or_fewer", async ({ page }) => {
  await toolCore(page, { asks: ["fs_write"], script: [{ calls: [write("w1")] }, { pieces: ["เสร็จแล้ว"] }] });
  const press = (name: string | RegExp) => () => page.getByRole("button", { name }).first().click();

  const first = await clicks(page, [() => input(page).fill("เขียนไฟล์"), () => send(page).click()], () =>
    expect(page.getByRole("group", { name: "คำขออนุญาต" })).toBeVisible(),
  );
  await page.waitForTimeout(700);
  const allow = await clicks(
    page,
    [
      () =>
        page
          .getByRole("group", { name: "คำขออนุญาต" })
          .getByRole("button", { name: /^อนุญาต/ })
          .first()
          .click(),
    ],
    () => expect(thread(page)).toContainText("เสร็จแล้ว"),
  );
  const model = await clicks(
    page,
    [press(/^โมเดล ตอนนี้/), () => page.getByRole("menuitemradio").first().click()],
    () => expect(page.getByRole("menuitemradio")).toHaveCount(0),
  );
  await page.evaluate(() => void (window.__fake.provider.isHeld = true));
  await input(page).fill("งานยาว");
  await send(page).click();
  await expect(thread(page).locator("[aria-busy=true]")).toHaveCount(1);
  const stop = await clicks(page, [press("หยุดทุกงาน")], () =>
    expect(thread(page).locator("[aria-busy=true]")).toHaveCount(0),
  );
  const permission = await clicks(page, [press(/^สิทธิ์/), () => page.getByRole("menuitemradio").first().click()], () =>
    expect(page.getByRole("menuitemradio")).toHaveCount(0),
  );
  const anyPage = await clicks(page, [() => goTo(page, "files")], async () => {});

  expect({ first, allow, model, stop, permission, anyPage }).toEqual({
    first: 1,
    allow: 1,
    model: 2,
    stop: 1,
    permission: 2,
    anyPage: 2,
  });
});

test("FR-EASE-01_TC-EASE-018_the_form_for_a_key_is_three_clicks_away_or_fewer", async ({ page }) => {
  await fakeCore(page);

  const count = await clicks(
    page,
    [
      () =>
        rail(page)
          .getByRole("button", { name: /^การเชื่อมต่อ:/ })
          .click(),
      () => page.getByRole("button", { name: "เพิ่มการเชื่อมต่อ" }).click(),
    ],
    () => expect(page.getByRole("dialog")).toBeVisible(),
  );

  // One more saves it.
  expect(count).toBe(2);
});

test("FR-EASE-09_a_connection_that_cannot_be_removed_shows_no_code", async ({ page }) => {
  await fakeCore(page, { fail: { connection_remove: "db_failed" } });
  await addOllama(page);
  await page.getByRole("button", { name: "จัดการ Ollama" }).click();
  await page.getByRole("button", { name: "เอาออก Ollama" }).click();
  await page.getByRole("dialog").getByRole("button", { name: "เอาออก" }).click();

  await expect(main(page)).toContainText("ออกไม่สำเร็จ");
  await expect(main(page)).not.toContainText("db_failed");
});

const SHOTS = process.env.SHOTS_16F;
for (const width of [1440, 1024]) {
  test(`shots_16f_${width}`, async ({ page }) => {
    test.skip(!SHOTS, "SHOTS_16F not set");
    await page.setViewportSize({ width, height: 900 });
    const shot = (name: string) => page.screenshot({ path: `${SHOTS}/${name}-${width}.png` });
    await fakeCore(page, { held: ["usage_record_list"], fail: { grant_list: "db_failed" } });
    for (const id of ["hist", "files", "conn", "ask", "out"]) {
      await goTo(page, id);
      await shot(id);
    }
  });
}

test("FR-EASE-07_TC-EASE-009_the_side_bar_does_not_count_requests_it_could_not_read", async ({ page }) => {
  await toolCore(page);
  const inbox = rail(page).getByRole("button", { name: /^รออนุมัติ/ });
  await expect(inbox).toHaveText("รออนุมัติ0");

  await breakRead(page, "pending_list");
  await openAsk(page);
  await page.evaluate(() => window.__fake.emit("pending:created", {}));
  await expect(inbox).toHaveText("รออนุมัติอ่านไม่ได้");

  await mend(page, "pending_list");
  await main(page).getByRole("button", { name: "ลองอีกครั้ง" }).click();
  await expect(inbox).toHaveText("รออนุมัติ0");
});
