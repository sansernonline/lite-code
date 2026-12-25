/** Export and import of all data (FR-DATA-02). The core opens the file boxes, so no path is named here. */
import type { Invoke } from "../../secrets";

export type ImportMode = "merge" | "replace";

interface ExportResult {
  rows: number;
  isAudited: boolean;
}

interface ImportResult {
  imported: number;
  skipped: number;
  connections: number;
  refusedConnections: number;
  auditSkipped: number;
}

/** Causes another folder or more space can cure. */
const FOLDER_CAUSES: Record<string, string> = {
  export_denied: "ไม่มีสิทธิ์เขียนในโฟลเดอร์นี้",
  export_disk_full: "พื้นที่ในดิสก์ไม่พอ",
  export_no_folder: "ไม่พบโฟลเดอร์ปลายทาง",
  export_app_folder: "เลือกโฟลเดอร์ข้อมูลของแอปไม่ได้",
  export_failed: "เขียนไฟล์ไม่ได้",
};

const DIALOG_CAUSES: Record<string, string> = {
  path_too_long: "เส้นทางไฟล์ยาวเกินไป ย้ายไปโฟลเดอร์ที่สั้นกว่า",
  dialog_failed: "เปิดกล่องเลือกไฟล์ไม่ได้",
  busy: "มีกล่องเลือกไฟล์เปิดอยู่แล้ว",
};

const EXPORT_CAUSES: Record<string, string> = {
  ...DIALOG_CAUSES,
  archive_too_large: "ข้อมูลรวมกันใหญ่เกิน 2 GB ซึ่งจะนำกลับเข้ามาไม่ได้",
  archive_line_too_long: "มีข้อความหรือรายการหนึ่งยาวเกิน 64 MB",
  archive_too_many_rows: "มีรายการเกิน 1,000,000 รายการ",
  archive_too_many_connections: "มีการเชื่อมต่อเกิน 100 รายการ ลบรายการที่ไม่ใช้ก่อน",
};

const BROKEN = "ไฟล์เสียหายหรือไม่ใช่ไฟล์ส่งออกของ Lite Code";
const TOO_LARGE = "ไฟล์ใหญ่เกินกำหนด";
const IMPORT_CAUSES: Record<string, string> = {
  ...DIALOG_CAUSES,
  invalid_archive: BROKEN,
  invalid_record: BROKEN,
  archive_version: "ไฟล์มาจาก Lite Code รุ่นที่อ่านไม่ได้",
  archive_too_large: TOO_LARGE,
  archive_line_too_long: TOO_LARGE,
  archive_too_many_rows: TOO_LARGE,
  archive_too_many_connections: TOO_LARGE,
};

function exportFailure(code: string): string {
  if (code in EXPORT_CAUSES) return `ส่งออกไม่สำเร็จ: ${EXPORT_CAUSES[code]} · ข้อมูลเดิมไม่ถูกแตะ`;
  const cause = FOLDER_CAUSES[code] ?? FOLDER_CAUSES.export_failed;
  return `ส่งออกไม่สำเร็จ: ${cause} — เลือกโฟลเดอร์อื่นหรือเว้นพื้นที่ แล้วลองใหม่ ข้อมูลเดิมไม่ถูกแตะ`;
}

/** The message to show; empty when the user closed the box. */
export async function exportAll(invoke: Invoke): Promise<string> {
  try {
    const result = (await invoke("data_export_all", {})) as ExportResult | null;
    if (!result) return "";
    const done = `ส่งออกแล้ว ${result.rows} รายการ · ไฟล์ไม่ได้เข้ารหัส เก็บให้ปลอดภัยเหมือนเอกสารลับ`;
    return result.isAudited ? done : `${done} · ไฟล์ถูกสร้างแล้ว แต่จดลงบันทึกตรวจสอบไม่ได้`;
  } catch (code) {
    return exportFailure(String(code));
  }
}

/** Fired on the window after an import, so screens read the data again. */
export const DATA_IMPORTED = "lite-code:data-imported";

export async function importArchive(invoke: Invoke, mode: ImportMode): Promise<string> {
  try {
    const result = (await invoke("data_import_archive", { mode })) as ImportResult | null;
    if (!result) return "";
    globalThis.dispatchEvent?.(new Event(DATA_IMPORTED));
    const { imported, skipped, connections, refusedConnections, auditSkipped } = result;
    return [
      `นำเข้าแล้ว ${imported} รายการ`,
      skipped && `ข้าม ${skipped} รายการที่มีอยู่แล้ว`,
      connections &&
        `นำเข้าการเชื่อมต่อ ${connections} รายการ · ไฟล์ไม่มีกุญแจ รายการที่เครื่องนี้ยังไม่มีกุญแจต้องใส่ใหม่`,
      refusedConnections && `ไม่ได้นำเข้าการเชื่อมต่อ ${refusedConnections} รายการ เพราะคุณไม่อนุญาตปลายทาง`,
      auditSkipped &&
        `ไม่ได้นำบันทึกตรวจสอบ ${auditSkipped} รายการกลับเข้ามา เพราะไม่ตรงกับบันทึกและกุญแจของเครื่องนี้`,
    ]
      .filter(Boolean)
      .join(" · ");
  } catch (code) {
    const cause = IMPORT_CAUSES[String(code)] ?? "อ่านหรือบันทึกข้อมูลไม่ได้";
    return `นำเข้าไม่สำเร็จ: ${cause} — ข้อมูลเดิมไม่ถูกแตะ`;
  }
}
