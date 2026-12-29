import { expect, test, type Page } from "@playwright/test";
import { input, send, thread } from "./fake-app";
import { asked, toolCore } from "./tool-core";

const long = (name: string) => `${name} ${"word ".repeat(2400)}`;
const dialog = (page: Page) => page.getByRole("dialog", { name: "โมเดลนี้รับบริบทได้น้อยกว่า" });
const lines = (page: Page) => thread(page).getByText(/^สลับจาก/);

async function pick(page: Page, model: RegExp) {
  await page.locator("#model-pick").click();
  await page.getByRole("menuitemradio", { name: model }).click();
}
async function ask(page: Page, text: string) {
  await input(page).fill(text);
  await send(page).click();
}
async function longChat(page: Page, script: object[]) {
  const turns = ["one", "two", "three"].map((name) => ({ pieces: [long(name)] }));
  await toolCore(page, { models: ["big", "small"], windows: { small: 8000 }, script: [...turns, ...script] });
  await pick(page, /^big/);
  for (const [i, name] of ["one", "two", "three"].entries()) {
    await ask(page, `q${i + 1}`);
    await expect(thread(page).locator(".msg:not(.me)").nth(i)).toContainText(`${name} word`);
    await expect(send(page)).toBeVisible();
  }
}
const bodies = async (page: Page) =>
  (await asked(page, "provider_request")).flatMap((a) => (a.request.body ? [JSON.parse(a.request.body)] : [])).slice(3);

for (const width of [1440, 1024])
  test(`TC-CTX-003 TC-CTX-004 the user agrees to a summary, and the larger model gets every word, at ${width}`, async ({
    page,
  }) => {
    await page.setViewportSize({ width, height: 900 });
    await longChat(page, [{ pieces: ["the summary"] }, { pieces: ["short answer"] }, { pieces: ["whole answer"] }]);

    await pick(page, /^small/);
    await expect(dialog(page)).toContainText("ข้อความเก่าสุด 4 ข้อความ");
    await expect(dialog(page)).toContainText("ผู้สรุป: big · Ollama");
    await page.screenshot({ path: `test-results/17c-dialog-${width}.png` });
    await dialog(page).getByRole("button", { name: "ยกเลิก" }).click();
    await expect(dialog(page)).toHaveCount(0);
    await expect(page.locator("#model-pick")).toContainText("big");
    expect(await bodies(page)).toEqual([]);

    await pick(page, /^small/);
    await dialog(page).getByRole("button", { name: "ตกลง" }).click();
    await expect(page.locator("#model-pick")).toContainText("small");
    await ask(page, "q4");
    // Agreed to a moment ago: not asked twice.
    await expect(thread(page)).toContainText("short answer");
    await expect(lines(page)).toHaveText(
      "สลับจาก big เป็น small · สรุปย่อข้อความเก่าสุด 4 ข้อความ · ฉบับเต็มอยู่ในประวัติ",
    );
    await expect(thread(page)).toContainText("one word");
    await page.screenshot({ path: `test-results/17c-marker-${width}.png` });

    await pick(page, /^big/);
    await ask(page, "q5");
    await expect(thread(page)).toContainText("whole answer");
    await expect(lines(page).last()).toHaveText("สลับจาก small เป็น big · กลับมาใช้ต้นฉบับครบแล้ว");
    const sent = await bodies(page);
    expect(sent.map((b) => b.model)).toEqual(["big", "small", "big"]);
    expect(JSON.stringify(sent[2].messages)).toContain("one word");
  });

test("TC-CTX-031 a summary that fails says so, and the small model is sent nothing", async ({ page }) => {
  const failed = { status: 400 };
  await longChat(page, [failed, failed, failed, failed]);
  await pick(page, /^small/);
  await dialog(page).getByRole("button", { name: "ตกลง" }).click();
  await ask(page, "q4");

  await expect(
    page
      .getByText(
        "สรุปบริบทไม่สำเร็จ จึงยังไม่ได้ส่ง — ข้อความทั้งหมดยังอยู่ครบ ลองใหม่ หรือเลือกโมเดลที่หน้าต่างบริบทใหญ่กว่า",
      )
      .first(),
  ).toBeVisible({ timeout: 30_000 });
  expect((await bodies(page)).filter((b) => b.model === "small")).toEqual([]);
  await expect(thread(page)).toContainText("one word");
  await page.screenshot({ path: "test-results/17c-failed.png" });
});
