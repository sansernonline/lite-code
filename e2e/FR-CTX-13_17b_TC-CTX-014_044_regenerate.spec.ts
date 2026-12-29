import { expect, test, type Page } from "@playwright/test";
import { input, send, thread } from "./fake-app";
import { asked, toolCore } from "./tool-core";

const answers = (page: Page) => thread(page).locator(".msg:not(.me)");
const counter = (page: Page) => page.getByRole("group", { name: /^กิ่งคำตอบ/ });

async function chatWithAnswer(page: Page, script: object[]) {
  await toolCore(page, { models: ["llama3", "qwen3"], script: [{ pieces: ["คำตอบแรก"] }, ...script] });
  await page.locator("#model-pick").click();
  await page.getByRole("menuitemradio", { name: /^llama3/ }).click();
  await input(page).fill("ถาม");
  await send(page).click();
  await expect(answers(page)).toContainText("คำตอบแรก");
  await expect(send(page)).toBeVisible();
}

async function again(page: Page, model: RegExp) {
  await answers(page).first().hover();
  await page.getByRole("button", { name: "ลองด้วยโมเดลอื่น" }).click();
  await page.getByRole("menuitem", { name: model }).click();
}

for (const width of [1440, 1024])
  test(`TC-CTX-014 another model answers beside the first one, and either goes on, at ${width}`, async ({ page }) => {
    await page.setViewportSize({ width, height: 900 });
    await chatWithAnswer(page, [{ pieces: ["คำตอบที่สอง"] }, { pieces: ["ต่อจากคำตอบแรก"] }]);
    await expect(counter(page)).toHaveCount(0);

    await again(page, /^qwen3/);

    await expect(answers(page)).toHaveCount(1);
    await expect(answers(page)).toContainText("คำตอบที่สอง");
    await expect(counter(page)).toContainText("2/2 · qwen3");
    await page.mouse.move(0, 0);
    // Seen without pointing at it: nothing else says that the first answer is still there.
    await expect(counter(page)).toHaveCSS("opacity", "1");
    await answers(page).first().hover();
    await expect(page.locator(".macts > .btn").first()).toHaveCSS("opacity", "1");
    await page.screenshot({ path: `test-results/17b-branch-${width}.png` });

    await page.getByRole("button", { name: "กิ่งก่อนหน้า" }).click();
    await expect(counter(page)).toContainText("1/2 · llama3");
    await expect(answers(page)).toContainText("คำตอบแรก");
    await expect(page.getByRole("button", { name: "กิ่งก่อนหน้า" })).toBeDisabled();
    await expect(page.getByRole("button", { name: "กิ่งถัดไป" })).toBeFocused();

    await input(page).fill("ไปต่อ");
    await send(page).click();
    await expect(answers(page)).toHaveCount(2);
    const [last] = (await asked(page, "provider_request")).slice(-1);
    expect(last.request.body).toContain("คำตอบแรก");
    expect(last.request.body).not.toContain("คำตอบที่สอง");
  });

test("TC-CTX-044 a new answer that fails leaves the old one, says so and makes no branch", async ({ page }) => {
  const failed = { status: 500 };
  await chatWithAnswer(page, [failed, failed, failed, failed]);

  await again(page, /^qwen3/);

  await expect(page.getByRole("alert")).toHaveText(
    "สร้างคำตอบใหม่ไม่สำเร็จ — คำตอบเดิมยังอยู่ ลองอีกครั้ง หรือเลือกโมเดลอื่น",
    { timeout: 30_000 },
  );
  await expect(answers(page)).toHaveCount(1);
  await expect(answers(page)).toContainText("คำตอบแรก");
  await expect(counter(page)).toHaveCount(0);
  await page.screenshot({ path: "test-results/17b-failed.png" });
});

test("FR-CTX-13 the same model answers again from the keyboard", async ({ page }) => {
  await chatWithAnswer(page, [{ pieces: ["คำตอบที่สอง"] }]);
  await page.getByRole("button", { name: "ลองใหม่" }).focus();
  await page.keyboard.press("Enter");
  await expect(counter(page)).toContainText("2/2 · llama3");
});
