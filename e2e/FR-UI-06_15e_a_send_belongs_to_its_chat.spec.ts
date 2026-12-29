import { expect, test, type Page } from "@playwright/test";
import { addOllama, calls, fakeCore, input, rail, send, thread } from "./fake-app";

const configure = (page: Page, change: object) =>
  page.evaluate((next) => void Object.assign((window as any).__config, next), change);
const go = (page: Page, name: string) => rail(page).getByRole("button", { name }).click();
const REFUSED = "ไม่ได้รันที่เดิมแล้ว";

/** Leaves a message of a new chat waiting for the runtime, and goes to the chat "แชตแรก". */
async function leaveWhileChecking(page: Page) {
  await fakeCore(page);
  await addOllama(page);
  await go(page, "แชตใหม่");
  await input(page).fill("แชตแรก");
  await send(page).click();
  await expect(thread(page)).toContainText("สวัสดีจากโมเดลจริง");
  await go(page, "แชตใหม่");
  await configure(page, { held: ["model_places"] });
  await input(page).fill("ข้อความที่สอง");
  await send(page).click();
  await expect.poll(async () => (await calls(page)).at(-1)).toBe("model_places");
  await go(page, "แชตแรก");
  await configure(page, { held: [] });
}
const release = (page: Page) => page.evaluate(() => (window as any).__release());

test("FR-UI-06_15e_why_a_message_was_not_sent_is_shown_in_its_own_chat", async ({ page }) => {
  await leaveWhileChecking(page);
  await configure(page, { remote: ["llama3"] });

  await release(page);

  await go(page, "แชตใหม่");
  await expect(page.getByText(REFUSED)).toBeVisible();
  await expect(input(page)).toHaveValue("ข้อความที่สอง");
  await go(page, "แชตแรก");
  await expect(thread(page)).toContainText("แชตแรก");
  await expect(page.getByText(REFUSED)).toBeHidden();
});

test("FR-UI-06_15e_a_chat_that_was_left_does_not_open_by_itself", async ({ page }) => {
  await leaveWhileChecking(page);

  await release(page);

  await expect(rail(page).getByRole("button", { name: "ข้อความที่สอง" })).toBeVisible();
  await expect(thread(page)).toContainText("แชตแรก");
  await expect(thread(page)).not.toContainText("ข้อความที่สอง");
});

test("FR-UI-06_15e_a_new_chat_opens_when_the_user_came_back_to_it", async ({ page }) => {
  await leaveWhileChecking(page);
  await go(page, "แชตใหม่");

  await release(page);

  await expect(thread(page)).toContainText("ข้อความที่สอง");
});

test("FR-UI-06_15f_why_a_message_was_not_sent_is_not_hidden_by_an_older_line", async ({ page }) => {
  await fakeCore(page);
  await addOllama(page);
  await go(page, "แชตใหม่");
  await configure(page, { fail: { message_save: "db_failed" } });
  await input(page).fill("แชตแรก");
  await send(page).click();
  await expect(page.getByText("จึงยังไม่ได้ส่งให้โมเดล")).toBeVisible();
  await configure(page, { fail: {}, remote: ["llama3"] });

  await input(page).fill("ข้อความที่สอง");
  await send(page).click();

  await expect(page.getByText(REFUSED)).toBeVisible();
});

/** A message of a new chat waits for the runtime, and more is typed meanwhile. */
async function typeWhileChecking(page: Page) {
  await leaveWhileChecking(page);
  await go(page, "แชตใหม่");
  await input(page).fill("พิมพ์ต่อระหว่างรอ");
}

test("FR-UI-06_15f_text_typed_while_a_new_chat_is_checked_goes_with_it", async ({ page }) => {
  await typeWhileChecking(page);

  await release(page);

  await expect(thread(page)).toContainText("ข้อความที่สอง");
  await expect(input(page)).toHaveValue("พิมพ์ต่อระหว่างรอ");
  await go(page, "แชตใหม่");
  await expect(input(page)).toHaveValue("");
});

test("FR-UI-06_15f_text_typed_in_a_new_chat_that_was_left_stays_there", async ({ page }) => {
  await typeWhileChecking(page);
  await go(page, "แชตแรก");

  await release(page);

  await expect(rail(page).getByRole("button", { name: "ข้อความที่สอง" })).toBeVisible();
  await expect(input(page)).toHaveValue("");
  await go(page, "แชตใหม่");
  await expect(input(page)).toHaveValue("พิมพ์ต่อระหว่างรอ");
});
