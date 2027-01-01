/** Row 14d: what was seen wrong in the real window. */
import { expect, test, type Page } from "@playwright/test";
import { input, send, thread } from "./fake-app";
import { asked, settle, toolCore, write } from "./tool-core";
import { askPage, chatCard, goTo, openAsk, request } from "./tool-screens";

const FILES = "โฟลเดอร์และสิทธิ์ไฟล์";
const SAFE = "ระดับความระวัง";
const WIDTHS = [1024, 1280, 1440];
const rail = (page: Page) => page.getByRole("navigation", { name: "เมนูหลัก" });
/** 200 characters and no place a browser would break by itself. */
const LONG = `C:\\${"a".repeat(197)}`;

/** The window and every box in it: nothing is wider than the room it has. */
const tooWide = (page: Page) =>
  page.evaluate(() => {
    const wide = [...document.querySelectorAll<HTMLElement>("body *")].filter((el) => {
      const flow = getComputedStyle(el).overflowX;
      return (flow === "auto" || flow === "scroll") && el.scrollWidth > el.clientWidth + 1;
    });
    const names = wide.map((el) => el.className || el.tagName);
    if (document.documentElement.scrollWidth > window.innerWidth) names.push("window");
    // A box pushed past the right edge of the window.
    for (const el of document.querySelectorAll<HTMLElement>("main *, [role=dialog] *"))
      if (el.getBoundingClientRect().right > window.innerWidth + 1)
        return [...names, `past: ${el.className || el.tagName}`];
    return names;
  });

async function fitsEveryWidth(page: Page) {
  for (const width of WIDTHS) {
    await page.setViewportSize({ width, height: 800 });
    expect(await tooWide(page), `at ${width}`).toEqual([]);
  }
}

const longRequest = (id: string) =>
  request(id, {
    args: { path: LONG, content: LONG },
    target: LONG,
    title: LONG,
  });

test("D2_a_long_path_keeps_expiry_and_revoke_on_screen", async ({ page }) => {
  await toolCore(page, { grants: [{ path: LONG }, { id: "g2", path: LONG, status: "expired" }] });
  await goTo(page, FILES);
  const row = page.getByRole("row", { name: LONG, exact: true }).first();

  for (const width of WIDTHS) {
    await page.setViewportSize({ width, height: 800 });
    await expect(row.getByRole("combobox")).toBeInViewport({ ratio: 1 });
    await expect(row.getByRole("button", { name: "เพิกถอน" })).toBeInViewport({ ratio: 1 });
  }
  await fitsEveryWidth(page);
});

test("D2_a_long_path_fits_the_ask_page_and_the_batch_box", async ({ page }) => {
  await askPage(page, [longRequest("p1"), longRequest("p2")]);

  await fitsEveryWidth(page);
  await page.getByRole("button", { name: "อนุมัติทั้งชุด" }).click();
  await expect(page.getByRole("dialog")).toBeVisible();
  await fitsEveryWidth(page);
});

test("D2_a_long_path_fits_the_chat_card_the_tool_rows_and_the_drawer", async ({ page }) => {
  await toolCore(page, {
    script: [{ calls: [write("c1", LONG, LONG), write("c2", LONG, LONG)] }, { pieces: ["เสร็จแล้ว"] }],
    asks: ["fs_write"],
    rules: [{ kind: "path", value: LONG }],
  });
  await input(page).fill(LONG);
  await send(page).click();
  const card = page.getByRole("group", { name: "คำขออนุญาต" });
  await expect(card).toBeVisible();
  await fitsEveryWidth(page);

  await settle(page);
  await card.getByRole("button", { name: "อนุญาต", exact: true }).click();
  await settle(page);
  await card.getByRole("button", { name: "อนุญาต", exact: true }).click();
  await expect(thread(page)).toContainText("เสร็จแล้ว");
  await fitsEveryWidth(page);
  await thread(page).locator("details.r14-call summary").first().click();
  await fitsEveryWidth(page);

  await goTo(page, "กฎอนุญาตคำสั่ง");
  await fitsEveryWidth(page);
  await page.getByRole("button", { name: "เพิ่มรายการ" }).click();
  await expect(page.getByRole("dialog")).toBeVisible();
  await fitsEveryWidth(page);
});

test("D3_the_safety_page_says_what_setup_changes_and_starts_it", async ({ page }) => {
  await toolCore(page, { isSandboxOff: true });
  await goTo(page, SAFE);
  const block = page.getByRole("region", { name: "กล่องจำกัดสิทธิ์ของ Windows" });

  await expect(block).toContainText("ยังใช้ไม่ได้");
  for (const change of ["LiteCodeSandbox", "ProgramData", "ไฟร์วอลล์", "สิทธิ์", "วิธีเลิกใช้"])
    await expect(block).toContainText(change);
  await expect(block).toContainText("& 'C:\\Apps\\lite-code.exe' sandbox setup");
  await expect(block).toContainText("& 'C:\\Apps\\lite-code.exe' sandbox uninstall");
  await expect(block.getByRole("button", { name: "คัดลอกคำสั่งตั้งค่า" })).toBeVisible();
  await block.getByRole("button", { name: "ตั้งค่ากล่องจำกัดสิทธิ์" }).click();

  await expect(block).toContainText("พร้อมใช้");
  expect(await asked(page, "sandbox_setup")).toHaveLength(1);
  await expect(block.getByRole("button", { name: "ตั้งค่ากล่องจำกัดสิทธิ์" })).toHaveCount(0);
});

test("D3_the_banner_leads_to_the_safety_page", async ({ page }) => {
  await toolCore(page, { isSandboxOff: true });

  await page.getByRole("status").getByRole("button", { name: "ไปตั้งค่า" }).click();

  await expect(page.getByRole("heading", { name: SAFE })).toBeVisible();
});

test("D3_a_refusal_that_names_a_page_leads_there", async ({ page }) => {
  await toolCore(page, {
    script: [{ calls: [write("c1")] }, { pieces: ["จบ"] }],
    refusal: `เขียนไฟล์ไม่ได้ — ดูวิธีแก้ที่หน้า “${SAFE}”`,
  });
  await input(page).fill("เขียน");
  await send(page).click();
  await expect(thread(page)).toContainText("จบ");

  await thread(page).locator("details.r14-call summary").click();
  await thread(page)
    .getByRole("button", { name: `ไปที่${SAFE}` })
    .click();

  await expect(page.getByRole("heading", { name: SAFE })).toBeVisible();
});

test("D4_a_grant_that_ends_with_a_chat_names_that_chat_also_in_the_tables_choice", async ({ page }) => {
  const ending = { expiryKind: "conversation" } as const;
  await toolCore(page, {
    grants: [
      { ...ending, id: "g1", conversationId: "chat-1", path: "C:\\work\\one" },
      { ...ending, id: "g2", conversationId: "chat-2", path: "C:\\work\\two" },
      { ...ending, id: "g3", conversationId: "gone", path: "C:\\work\\three" },
    ],
  });
  await input(page).fill("ย้าย billing");
  await send(page).click();
  await expect(thread(page)).toContainText("สวัสดีครับ");
  await rail(page).getByRole("button", { name: "แชตใหม่" }).click();
  await input(page).fill("งาน” หรือครบ 1 ชั่วโมง “ของรายงานประจำเดือนที่ยาวมาก");
  await send(page).click();
  await expect(thread(page)).toContainText("สวัสดีครับ");
  await goTo(page, FILES);

  const choice = (name: string) => page.getByLabel(`อายุสิทธิ์ของ C:\\work\\${name}`).locator("option:checked");

  await expect(choice("one")).toHaveText("จบแชต “ย้าย billing”");
  // Quote marks in a title cannot close ours, and a long one is cut.
  await expect(choice("two")).toHaveText("จบแชต “งาน' หรือครบ 1 ชั่วโมง 'ของราย…”");
  await expect(choice("three")).toHaveText("จบแชต “แชตที่ลบแล้ว”");
  await page.locator(".pghead").getByRole("button", { name: "ให้สิทธิ์โฟลเดอร์" }).click();
  const dialog = page.getByRole("dialog");
  await expect(dialog.getByLabel("อายุสิทธิ์")).toContainText("จบแชต “งาน'");
  await expect(dialog).toContainText("หมดเมื่อปิดแอป");
});

test("D6_the_still_answering_note_goes_when_the_answer_ends", async ({ page }) => {
  await toolCore(page);
  await input(page).fill("หนึ่ง");
  await send(page).click();
  await expect(page.getByRole("button", { name: "ลองใหม่" })).toBeVisible();
  await page.evaluate(() => void (window.__fake.provider.isHeld = true));
  await input(page).fill("สอง");
  await send(page).click();
  // Typed words now join the queue; asking an earlier answer again is still refused.
  await page.getByRole("button", { name: "ลองใหม่" }).first().click();
  const note = page.getByText("กำลังตอบอยู่");
  await expect(note).toBeVisible();

  // A stop pressed right after the send does not count.
  await settle(page);
  await page.getByRole("button", { name: "หยุด", exact: true }).click();

  await expect(send(page)).toBeVisible();
  await expect(note).toHaveCount(0);
});

test("D7_enter_on_a_command_of_the_menu_closes_it", async ({ page }) => {
  await toolCore(page);

  await goTo(page, "ธีม: มืด");

  await expect(page.locator("html")).toHaveAttribute("data-theme", "dark");
  await expect(page.getByRole("dialog", { name: "หน้าทั้งหมด" })).toHaveCount(0);
});

test("web_reads_without_asking_only_after_a_confirm_that_says_what_it_means", async ({ page }) => {
  await toolCore(page);
  await goTo(page, "กฎอนุญาตคำสั่ง");
  const select = page.getByLabel("การอนุมัติของเปิดหน้าเว็บ");
  const confirm = page.getByRole("dialog", { name: "เปิดหน้าเว็บโดยไม่ถาม?" });

  await select.selectOption("allow_always");
  await expect(confirm).toContainText("ส่งข้อมูลออกไป");
  await confirm.getByRole("button", { name: "ยกเลิก" }).click();
  await expect(select).toHaveValue("ask_every");
  expect(await asked(page, "tool_policy_set")).toEqual([]);

  await select.selectOption("allow_always");
  await confirm.getByRole("button", { name: "ไม่ต้องถาม" }).click();
  await expect(select).toHaveValue("allow_always");
  expect(await asked(page, "tool_policy_set")).toHaveLength(1);
});

const block = (page: Page) => page.getByRole("region", { name: "กล่องจำกัดสิทธิ์ของ Windows" });
const setUpButton = (page: Page) => block(page).getByRole("button", { name: "ตั้งค่ากล่องจำกัดสิทธิ์" });

test("14d_the_safety_page_lists_what_the_app_does_today", async ({ page }) => {
  await toolCore(page);
  await goTo(page, SAFE);

  const rows = page.getByRole("list", { name: "อะไรทำได้ อะไรทำไม่ได้" }).getByRole("listitem");

  await expect(rows).toHaveText([
    /อ่านไฟล์.*โฟลเดอร์ที่คุณให้สิทธิ์.*ทำได้เลย ไม่ถาม/,
    /เขียนหรือแก้ไฟล์.*กล่องจำกัดสิทธิ์.*ถามก่อน/,
    /รันคำสั่งเชลล์.*กล่องจำกัดสิทธิ์.*ถามก่อน/,
    /เปิดหน้าเว็บ.*ถามก่อน/,
    /จัดการโปรเซส.*ทำไม่ได้/,
    /สั่งงานหน้าจอโปรแกรมอื่น.*ทำไม่ได้/,
    /จับภาพหน้าจอ.*ทำไม่ได้/,
  ]);
});

test("D168_the_sandbox_block_is_in_order_and_its_hints_line_up", async ({ page }) => {
  await toolCore(page, { isSandboxOff: true });
  await goTo(page, SAFE);
  await expect(setUpButton(page)).toBeVisible();

  const parts = [
    block(page).getByText("ยังใช้ไม่ได้", { exact: true }),
    block(page).getByText("คำสั่งและการเขียนไฟล์ของผู้ช่วยทำงานในกล่องนี้"),
    setUpButton(page),
    block(page).getByText("การตั้งค่าเปลี่ยนอะไรบนเครื่องนี้"),
    block(page).getByText("sandbox setup"),
    block(page).getByText("วิธีเลิกใช้", { exact: true }),
    block(page).getByText("sandbox uninstall"),
  ];
  const tops = await Promise.all(parts.map(async (part) => (await part.boundingBox())!.y));
  expect(tops).toEqual([...tops].sort((a, b) => a - b));
  const textLeft = (part: ReturnType<typeof block>) =>
    part.evaluate((p) => p.getBoundingClientRect().x + parseFloat(getComputedStyle(p).paddingLeft));
  const lines = block(page).locator("p:not(.note)");
  const lefts = await Promise.all((await lines.all()).map(textLeft));
  expect(new Set(lefts.map(Math.round)).size).toBe(1);
  for (const hint of await block(page).locator("p.hint").all()) await expect(hint).toHaveCSS("padding-left", "0px");
  // The page one is on is not somewhere to be sent.
  await expect(block(page)).not.toContainText("หน้า “ระดับความระวัง”");
  await expect(block(page)).toContainText(".git/objects");
});

test("58_no_setup_button_for_what_setup_does_not_mend", async ({ page }) => {
  await toolCore(page, { isSandboxOff: true, setupInfo: { helps: false } });
  await goTo(page, SAFE);

  await expect(block(page)).toContainText("อัปเดต Lite Code แล้วเปิดแอปใหม่");
  await expect(setUpButton(page)).toHaveCount(0);
  await expect(block(page).getByText("sandbox setup")).toHaveCount(0);
});

test("55_a_program_others_can_change_is_offered_no_setup_and_no_command", async ({ page }) => {
  const refusal = "ตั้งค่าจากตัวโปรแกรมนี้ไม่ได้ เพราะผู้ใช้อื่นบนเครื่องนี้แก้ได้";
  const uninstallRefusal = "รหัสผ่านที่เก็บไว้ยังอยู่ — ติดตั้ง Lite Code ด้วยตัวติดตั้ง";
  await toolCore(page, { isSandboxOff: true, setupInfo: { refusal, uninstallRefusal } });
  await goTo(page, SAFE);

  await expect(block(page)).toContainText(refusal);
  await expect(setUpButton(page)).toHaveCount(0);
  await expect(block(page).getByRole("button", { name: /คัดลอก/ })).toHaveCount(0);
  await expect(block(page)).toContainText("วิธีเลิกใช้");
  await expect(block(page)).toContainText(uninstallRefusal);
});

test("55_a_ready_sandbox_with_a_program_others_can_change_says_so", async ({ page }) => {
  const refusal = "ตั้งค่าจากตัวโปรแกรมนี้ไม่ได้ เพราะผู้ใช้อื่นบนเครื่องนี้แก้ได้";
  await toolCore(page, { setupInfo: { refusal, uninstallRefusal: "เลิกใช้จากตัวโปรแกรมนี้ไม่ได้" } });
  await goTo(page, SAFE);

  await expect(block(page)).toContainText("พร้อมใช้");
  await expect(block(page)).toContainText(refusal);
  await expect(block(page)).toContainText("เลิกใช้จากตัวโปรแกรมนี้ไม่ได้");
});

test("14d_the_safety_list_follows_a_changed_default", async ({ page }) => {
  await toolCore(page);
  await goTo(page, "กฎอนุญาตคำสั่ง");
  await page.getByLabel("การอนุมัติของอ่านไฟล์").selectOption("ask_every");
  await page.getByLabel("การอนุมัติของเปิดหน้าเว็บ").selectOption("allow_always");
  await page.getByRole("dialog").getByRole("button", { name: "ไม่ต้องถาม" }).click();
  await goTo(page, SAFE);

  const rows = page.getByRole("list", { name: "อะไรทำได้ อะไรทำไม่ได้" }).getByRole("listitem");

  await expect(rows.filter({ hasText: "อ่านไฟล์" }).first()).toContainText("ถามบางอย่าง");
  const web = rows.filter({ hasText: "เปิดหน้าเว็บ" });
  await expect(web).toContainText("ทำได้เลย ไม่ถาม");
  await expect(web).toContainText("แชตที่อ่านเนื้อหาภายนอกแล้วยังถาม");
});

test("D2_the_path_stays_readable_beside_a_long_chat_title", async ({ page }) => {
  const path = "C:\\Users\\me\\Projects\\billing-service";
  await toolCore(page, { grants: [{ expiryKind: "conversation", conversationId: "chat-1", path }] });
  await input(page).fill("ย้ายระบบเรียกเก็บเงินไปเครื่องใหม่ก่อนสิ้นเดือน");
  await send(page).click();
  await expect(thread(page)).toContainText("สวัสดีครับ");
  await goTo(page, FILES);
  await page.setViewportSize({ width: 1024, height: 800 });

  const row = page.getByRole("row", { name: path }).first();
  const cell = await row.getByRole("cell").first().boundingBox();

  expect(cell!.width).toBeGreaterThanOrEqual(240);
  // The permission beside it still reads in two lines, not three.
  expect((await row.getByRole("cell").nth(2).boundingBox())!.width).toBeGreaterThanOrEqual(90);
  await expect(row.getByRole("button", { name: "เพิกถอน" })).toBeInViewport({ ratio: 1 });
  expect(await page.evaluate(() => document.documentElement.scrollWidth - window.innerWidth)).toBeLessThanOrEqual(0);
});

test("a_rule_that_no_longer_works_says_why_in_the_list", async ({ page }) => {
  const why = "ไม่พบโฟลเดอร์หรือไฟล์นี้แล้ว · ลบรายการนี้";
  await toolCore(page, {
    rules: [
      { kind: "path", value: "C:\\work\\gone", unusable: why },
      { kind: "path", value: "C:\\work\\here", unusable: null },
    ],
  });
  await goTo(page, "กฎอนุญาตคำสั่ง");
  const rows = page.getByRole("list", { name: "รายการที่ไม่ต้องถาม" }).getByRole("listitem");

  await expect(rows.first()).toContainText(`ใช้ไม่ได้แล้ว — ${why}`);
  await expect(rows.first()).not.toContainText("เขียนได้ไม่ต้องถาม");
  await expect(rows.last()).toContainText("เขียนได้ไม่ต้องถาม");
});
