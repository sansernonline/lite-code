/** Row 16a: what a request will do, what it was judged by, and a second press on it. */
import { expect, test, type Page } from "@playwright/test";
import { input, send, thread } from "./fake-app";
import { asked, settle, toolCore, write } from "./tool-core";
import { approved, askPage, centre, chatCard, openAsk, request } from "./tool-screens";

const card = (page: Page) => page.getByRole("group", { name: "คำขออนุญาต" });
const DECIDED = "คำขอนี้ตัดสินไปแล้ว (อนุญาตเมื่อ 09:05:00)";
/** As core: a request already decided is refused with the time of the first answer. */
const refuseWithTime = (page: Page) =>
  page.evaluate((text) => {
    const { fail, tools } = window.__fake;
    fail.pending_decide = ({ pendingId }) => (tools.pending.some((p) => p.pendingId === pendingId) ? undefined : text);
  }, DECIDED);

async function waiting(page: Page, calls = [write("c1")]) {
  await toolCore(page, { asks: ["fs_write", "shell"], script: [{ calls }] });
  await refuseWithTime(page);
  await input(page).fill("เขียนไฟล์ให้หน่อย");
  await send(page).click();
  await expect(card(page)).toBeVisible();
  await settle(page);
}

// 0: both presses before the screen redraws. 150: a hand, when the card has left already.
for (const gapMs of [0, 150])
  test(`FR-EASE-06_TC-EASE-024_a_double_click_${gapMs}_ms_apart_says_when_it_was_allowed_and_runs_once`, async ({
    page,
  }) => {
    await waiting(page);
    const [x, y] = await centre(card(page).getByRole("button", { name: "อนุญาต", exact: true }));

    await page.mouse.dblclick(x, y, { delay: gapMs / 2 });

    await expect(page.getByRole("status").filter({ hasText: DECIDED })).toBeVisible();
    await expect(card(page)).toHaveCount(0);
    await expect(thread(page)).toContainText("สวัสดีครับ");
    await thread(page).getByText("เขียนไฟล์", { exact: false }).first().click();
    await expect(thread(page).getByText("approved run")).toHaveCount(1);
    expect(await approved(page)).toHaveLength(1);
  });

test("FR-EASE-06_TC-EASE-024_a_double_click_on_the_ask_page_says_so_and_leaves_the_next_request", async ({ page }) => {
  await askPage(page, [request("p1"), request("p2")]);
  await refuseWithTime(page);
  const [x, y] = await centre(page.getByRole("button", { name: "อนุญาตครั้งเดียว" }).first());

  await page.mouse.dblclick(x, y, { delay: 75 });

  await expect(page.locator(".askstack")).toContainText(DECIDED);
  await expect(page.getByRole("article")).toHaveCount(1);
  await expect(page.getByRole("article")).toContainText("p2.txt");
  expect(await approved(page)).toEqual(["p1"]);
});

for (const name of ["ไม่อนุญาต", "อนุญาตตลอดรอบนี้"])
  test(`FR-EASE-06_TC-EASE-024_a_double_click_on_${name}_only_repeats_the_same_answer`, async ({ page }) => {
    await askPage(page, [request("p1"), request("p2")]);
    const button = page.getByRole("button", { name, exact: true }).first();
    const isWider = name !== "ไม่อนุญาต";
    // The wider answer is given in the box that asks once more.
    if (isWider) await button.click();
    const [x, y] = await centre(isWider ? page.getByRole("dialog").getByRole("button", { name: "ตกลง" }) : button);

    await page.mouse.dblclick(x, y, { delay: 75 });

    await expect.poll(async () => (await asked(page, "pending_decide")).length).toBe(2);
    const [first, second] = await asked(page, "pending_decide");
    expect(first).toMatchObject({ pendingId: "p1", decision: isWider ? "approve" : "reject" });
    if (isWider) expect(first?.scope).toBe("this_run");
    expect(second).toEqual(first);
    await expect(page.getByRole("article")).toHaveCount(1);
  });

test("FR-EASE-06_TC-EASE-024_a_later_double_click_elsewhere_sends_nothing", async ({ page }) => {
  await waiting(page);
  await card(page).getByRole("button", { name: "อนุญาต", exact: true }).click();
  await expect(thread(page)).toContainText("สวัสดีครับ");

  await thread(page).getByText("สวัสดีครับ").first().dblclick();

  await settle(page);
  expect(await asked(page, "pending_decide")).toHaveLength(1);
});

test("FR-EASE-06_TC-EASE-007_the_card_and_the_page_name_each_file_its_folder_and_the_kept_copy", async ({ page }) => {
  const names = ["หนึ่ง.txt", "สอง.txt", "สาม.txt"];
  const target = (name: string) => `C:\\work\\erp\\${name}`;
  await waiting(page, [write("c1", target(names[0]!))]);
  const says = (name: string) => `จะเขียนไฟล์ “${name}” ในโฟลเดอร์ C:\\work\\erp`;
  await expect(card(page)).toContainText(says(names[0]!));
  await expect(card(page)).toContainText("เก็บสำเนา");

  await askPage(
    page,
    names.map((name, i) => request(`p${i + 1}`, { target: target(name) })),
  );

  const requests = page.getByRole("article");
  for (const [i, name] of names.entries()) {
    await expect(requests.nth(i)).toContainText(says(name));
    await expect(requests.nth(i)).toContainText("เก็บสำเนา");
  }
  await expect(page.locator("main")).not.toContainText(/ย้อนกลับ|กู้คืน/);
});

test("FR-EASE-06_TC-EASE-008_the_explanation_names_the_rule_the_level_and_who_decides", async ({ page }) => {
  await waiting(page, [["c1", "shell", JSON.stringify({ command: "npm test", cwd: "C:\\work\\erp" })]]);
  const opened = async (place: ReturnType<typeof card>) => {
    await place.getByText("ทำไมต้องขออนุญาต และตัดสินจากอะไร").click();
    const why = place.locator("details.why .wb");
    await expect(why).toBeVisible();
    await expect(why).toContainText("การรันคำสั่งเปลี่ยนแปลงเครื่องได้ จึงถามก่อน");
    await expect(why).toContainText("ความเสี่ยงระดับ 2 จาก 4 (ปานกลาง)");
    await expect(why).toContainText("ยังไม่ได้อ่านเนื้อหาภายนอก");
    await expect(why).toContainText("กฎที่คุณตั้งไว้ ตัดสินแบบตายตัว — ไม่ใช่โมเดล");
  };

  await opened(card(page));
  await openAsk(page);
  await opened(page.getByRole("article"));
});

for (const width of [1024, 1440])
  test(`FR-EASE-06_the_opened_explanation_fits_a_${width}_wide_window`, async ({ page }) => {
    await page.setViewportSize({ width, height: 900 });
    await chatCard(page);
    await card(page).getByText("ทำไมต้องขออนุญาต และตัดสินจากอะไร").click();
    await card(page)
      .getByText("กฎที่คุณตั้งไว้")
      .evaluate((el) => el.scrollIntoView({ block: "center" }));
    const shots = process.env.SHOTS_16A;
    if (shots) await page.screenshot({ path: `${shots}/card-${width}.png` });
    const isCut = () =>
      page.locator("details.why .wb").evaluateAll((all) => all.some((el) => el.scrollWidth > el.clientWidth));
    expect(await isCut()).toBe(false);

    await openAsk(page);
    await page.getByText("ทำไมต้องขออนุญาต และตัดสินจากอะไร").first().click();

    if (shots) await page.screenshot({ path: `${shots}/ask-${width}.png` });
    expect(await isCut()).toBe(false);
    expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(width);
  });
