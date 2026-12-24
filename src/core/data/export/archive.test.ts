import { describe, expect, it } from "vitest";
import { exportAll, importArchive } from "./archive";

const failing = (code: string) => async () => {
  throw code;
};

describe("FR-DATA-02_TC-DATA-017_export_to_a_folder_that_cannot_be_written", () => {
  it.each([
    ["export_denied", "ไม่มีสิทธิ์เขียนในโฟลเดอร์นี้"],
    ["export_disk_full", "พื้นที่ในดิสก์ไม่พอ"],
    ["export_failed", "เขียนไฟล์ไม่ได้"],
  ])("tells the cause of %s and that nothing was touched", async (code, cause) => {
    const message = await exportAll(failing(code));

    expect(message).toBe(
      `ส่งออกไม่สำเร็จ: ${cause} — เลือกโฟลเดอร์อื่นหรือเว้นพื้นที่ แล้วลองใหม่ ข้อมูลเดิมไม่ถูกแตะ`,
    );
  });
});

describe("FR-DATA-02_TC-DATA-003_import_result", () => {
  it("says that imported connections need their keys again", async () => {
    const result = { imported: 9, skipped: 0, connections: 2, refusedConnections: 0, auditSkipped: 0 };

    const message = await importArchive(async () => result, "merge");

    expect(message).toBe(
      "นำเข้าแล้ว 9 รายการ · นำเข้าการเชื่อมต่อ 2 รายการ · ไฟล์ไม่มีกุญแจ รายการที่เครื่องนี้ยังไม่มีกุญแจต้องใส่ใหม่",
    );
  });

  it("sends only the mode: the web view names no path", async () => {
    const calls: unknown[] = [];

    await importArchive(async (...call) => void calls.push(call), "replace");
    await exportAll(async (...call) => void calls.push(call));

    expect(calls).toEqual([
      ["data_import_archive", { mode: "replace" }],
      ["data_export_all", {}],
    ]);
  });
});

describe("FR-DATA-02_what_the_user_is_told", () => {
  it.each([
    ["archive_too_large", "ข้อมูลรวมกันใหญ่เกิน 2 GB ซึ่งจะนำกลับเข้ามาไม่ได้"],
    ["archive_line_too_long", "มีข้อความหรือรายการหนึ่งยาวเกิน 64 MB"],
    ["archive_too_many_rows", "มีรายการเกิน 1,000,000 รายการ"],
    ["archive_too_many_connections", "มีการเชื่อมต่อเกิน 100 รายการ ลบรายการที่ไม่ใช้ก่อน"],
  ])("why the export was refused (%s), without advice about folders", async (code, cause) => {
    expect(await exportAll(failing(code))).toBe(`ส่งออกไม่สำเร็จ: ${cause} · ข้อมูลเดิมไม่ถูกแตะ`);
  });

  it("that a too long path is a failure, not a cancel", async () => {
    expect(await exportAll(failing("path_too_long"))).toContain("เส้นทางไฟล์ยาวเกินไป");
    expect(await importArchive(failing("path_too_long"), "merge")).toContain("เส้นทางไฟล์ยาวเกินไป");
  });

  it("that the file exists even when the audit log could not record it", async () => {
    const message = await exportAll(async () => ({ rows: 4, isAudited: false }));

    expect(message).toContain("ส่งออกแล้ว 4 รายการ");
    expect(message).toContain("ไฟล์ถูกสร้างแล้ว แต่จดลงบันทึกตรวจสอบไม่ได้");
  });

  it("how many rows came in and how many were skipped", async () => {
    const result = { imported: 3, skipped: 5, connections: 0, refusedConnections: 0, auditSkipped: 0 };

    const message = await importArchive(async () => result, "merge");

    expect(message).toBe("นำเข้าแล้ว 3 รายการ · ข้าม 5 รายการที่มีอยู่แล้ว");
  });
});
