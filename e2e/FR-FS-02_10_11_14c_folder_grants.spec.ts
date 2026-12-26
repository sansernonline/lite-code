/** The folder page and the notices that lead to it. */
import { expect, test, type Page } from "@playwright/test";
import { asked, toolCore } from "./tool-core";

const toFiles = (page: Page) => page.getByRole("button", { name: "ให้สิทธิ์โฟลเดอร์" }).first().click();
const revokedRows = [
  { id: "g1", path: "C:\\work\\erp" },
  { id: "g2", path: "C:\\work\\old", status: "expired" as const },
  { id: "g3", path: "C:\\work\\gone", status: "moved" as const },
  { id: "g4", path: "C:\\work\\no", status: "revoked" as const },
];

test("FR-FS-02_a_chat_without_a_folder_says_so_and_leads_to_the_folder_page", async ({ page }) => {
  await toolCore(page, { grants: [] });

  await expect(page.getByText("ยังไม่ได้ให้สิทธิ์โฟลเดอร์ เครื่องมือจึง")).toBeVisible();
  await toFiles(page);

  await expect(page.getByRole("heading", { name: "โฟลเดอร์และสิทธิ์ไฟล์" })).toBeVisible();
  await expect(page.getByText("ยังไม่ได้ให้สิทธิ์โฟลเดอร์ใด")).toBeVisible();
});

test("FR-SBX-03_a_chat_says_when_the_sandbox_is_not_set_up", async ({ page }) => {
  await toolCore(page, { isSandboxOff: true });

  const note = page.getByRole("status").filter({ hasText: "กล่องจำกัดสิทธิ์ใช้ไม่ได้" });
  await expect(note).toContainText("อัปเดต Lite Code แล้วเปิดแอปใหม่");
  await expect(note.getByRole("button", { name: "ตรวจอีกครั้ง" })).toBeVisible();
});

test("FR-FS-01_giving_access_sends_level_and_expiry_and_no_path", async ({ page }) => {
  await toolCore(page, { grants: [] });
  await toFiles(page);

  await page.locator(".pghead").getByRole("button", { name: "ให้สิทธิ์โฟลเดอร์" }).click();
  const dialog = page.getByRole("dialog", { name: "ให้สิทธิ์โฟลเดอร์" });
  await expect(dialog.getByRole("textbox")).toHaveCount(0);
  await dialog.getByLabel("ระดับสิทธิ์").selectOption("read_only");
  await dialog.getByLabel("อายุสิทธิ์").selectOption("24h");
  await dialog.getByRole("button", { name: "เลือกโฟลเดอร์…" }).click();

  await expect(dialog).toBeHidden();
  expect(await asked(page, "grant_create")).toEqual([{ level: "read_only", expiry: "24h", localOnly: false }]);
});

test("FR-FS-10_11_grants_say_why_they_ended_and_revoking_asks_first", async ({ page }) => {
  await toolCore(page, { grants: revokedRows });
  await page.keyboard.press("ControlOrMeta+k");
  await page.getByRole("searchbox").fill("โฟลเดอร์และสิทธิ์ไฟล์");
  await page.getByRole("searchbox").press("Enter");
  const row = (name: string) => page.getByRole("row", { name, exact: true });
  await expect(row("C:\\work\\old")).toContainText("หมดอายุ");
  await expect(row("C:\\work\\gone")).toContainText("โฟลเดอร์ถูกย้าย หรือไม่อนุญาตให้ใช้แล้ว");
  await expect(row("C:\\work\\no")).toContainText("ถูกเพิกถอน");
  await expect(page.getByRole("button", { name: "เพิกถอน" })).toHaveCount(2);

  await row("C:\\work\\erp").getByRole("button", { name: "เพิกถอน" }).click();
  const confirm = page.getByRole("dialog", { name: "เพิกถอนสิทธิ์โฟลเดอร์นี้?" });
  await confirm.getByRole("button", { name: "ยกเลิก" }).click();
  expect(await asked(page, "grant_revoke")).toEqual([]);
  await row("C:\\work\\erp").getByRole("button", { name: "เพิกถอน" }).click();
  await confirm.getByRole("button", { name: "เพิกถอน" }).click();

  await expect(row("C:\\work\\erp")).toContainText("ถูกเพิกถอน");
});
