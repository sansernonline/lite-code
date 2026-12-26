import type { PendingDecision } from "../../core/status/models";
import type { PendingRequest } from "../../core/tools/commands";

// Mock requests copied from the mockup round 23 (APVS, R5_APVS) plus a few level-1 ones for the batch. No core calls yet.
/** `isQuiet`: only telling, so it is not drawn as a warning. */
export type Notice = { text: string; isQuiet?: boolean };
export type DiffLine = [sign: "+" | "-" | " ", text: string];
export type AskText = {
  title: string;
  agent: string;
  job: string;
  say: string;
  body?: string;
  files?: { path: string; lines: DiffLine[] }[];
  why: string;
  /** In the app: what core holds. The mock requests have none. */
  request?: PendingRequest;
};

const START = Date.now();
const request = (
  id: string,
  workItemId: string,
  source: PendingDecision["source"],
  kind: PendingDecision["kind"],
  risk: number,
  waitSeconds: number,
  flags: Partial<PendingDecision> = {},
): PendingDecision => ({
  id,
  workItemId,
  source,
  kind,
  risk,
  usesNetwork: false,
  touchesOutsideFolder: false,
  waitingSince: START - waitSeconds * 1000,
  resolvedAt: null,
  outcome: null,
  ...flags,
});

export const ASK_DECISIONS: PendingDecision[] = [
  request("r5a3", "c11", "swarm", "command_approval", 3, 130, { usesNetwork: true }),
  request("a1", "c1", "chat", "write_approval", 2, 40),
  request("l2", "c11", "loop", "command_approval", 1, 25),
  request("n1", "c11", "swarm", "command_approval", 1, 20, { usesNetwork: true }),
  request("l1", "c1", "loop", "command_approval", 1, 18),
  request("r5a4", "c1", "chat", "command_approval", 3, 15),
  request("a2", "c1", "chat", "command_approval", 1, 5),
];

export const ASK_TEXT: Record<string, AskText> = {
  r5a3: {
    title: "ขอสิทธิ์ผู้ดูแลระบบครั้งเดียว",
    agent: "ผู้ช่วย “ติดตั้งเครื่องมือ” · GPT-5.2",
    job: "ติดตั้งตัวช่วยอ่าน PDF",
    say: "คำสั่งนี้ต้องติดตั้งแพ็กเกจระดับระบบ จึงขอยกระดับสิทธิ์เฉพาะคำสั่งเดียว — เมื่อคำสั่งจบ สิทธิ์หมดอายุทันที ไม่ค้างไว้",
    body: "$ winget install --id Poppler.Poppler\n  สิทธิ์ที่ขอ: ผู้ดูแลระบบ (ครั้งเดียว)\n  หมดอายุ: เมื่อคำสั่งจบ หรือเกิน 300 วินาที\n  เครือข่าย: เปิดเฉพาะโดเมนที่อนุญาต",
    why: "ทุกคำสั่งรันด้วยสิทธิ์ต่ำที่สุดเป็นค่าเริ่มต้น การยกระดับต้องขอคุณทุกครั้ง ปิดการถามไม่ได้ และบันทึกลงบันทึกกิจกรรมเสมอ",
  },
  a1: {
    title: "ขอเขียนไฟล์ 3 ไฟล์",
    agent: "ผู้ช่วย “จัดระเบียบไฟล์” · Ministral-3-3B",
    job: "ย้ายไฟล์รายงานเข้าโฟลเดอร์ใหม่",
    say: "งานนี้จะย้ายไฟล์ 3 ไฟล์เข้าโฟลเดอร์ รายงาน/2026-Q3 ไฟล์เดิมจะไม่ถูกลบ แต่จะถูกเปลี่ยนที่อยู่ — ย้อนกลับได้จากจุดคืนสภาพที่สร้างให้ก่อนย้าย",
    files: [
      {
        path: "รายงาน/2026-Q3/README.md",
        lines: [
          ["+", "# รายงานไตรมาส 3 / 2569"],
          ["+", "ย้ายมาจากโฟลเดอร์ราก เมื่อ 2026-10-02"],
          ["+", "- รายงาน-กรกฎาคม.docx"],
          ["+", "- รายงาน-สิงหาคม.docx"],
          ["+", "- รายงาน-กันยายน.docx"],
        ],
      },
      {
        path: "รายงาน/ดัชนี.md",
        lines: [
          [" ", "## ไตรมาส 2"],
          [" ", "- รายงาน-มิถุนายน.docx"],
          ["-", "## ไฟล์รอจัด"],
          ["-", "- รายงาน-กรกฎาคม.docx"],
          ["-", "- รายงาน-สิงหาคม.docx"],
          ["-", "- รายงาน-กันยายน.docx"],
          ["+", "## ไตรมาส 3"],
          ["+", "- ดูที่ รายงาน/2026-Q3/"],
        ],
      },
    ],
    why: "ทุกครั้งที่จะเขียนหรือแก้ไฟล์ จะถามก่อนเสมอ ปิดคำถามนี้ได้เฉพาะรายเส้นทางที่คุณพิมพ์ใส่รายการอนุญาตด้วยมือเอง — ปิดทั้งหมดในครั้งเดียวไม่ได้",
  },
  l2: {
    title: "ขอดูสถานะการแก้ไขในโฟลเดอร์งาน",
    agent: "งานวนซ้ำ “ตรวจรายวัน” · Claude Sonnet 5",
    job: "ตรวจโค้ดทุกเช้า",
    say: "งานนี้อยากดูว่ามีไฟล์ไหนเปลี่ยนไปบ้าง คำสั่งนี้อ่านอย่างเดียว ไม่แก้ไฟล์",
    body: "$ git status --short\n  ทำงานในโฟลเดอร์: ~/work/erp\n  เครือข่าย: ปิด",
    why: "คำสั่งเชลล์ทุกคำสั่งต้องผ่านการตรวจสิทธิ์และรูปคำสั่งก่อนถามคุณ คำสั่งอ่านอย่างเดียวถูกจัดเป็นความเสี่ยงระดับ 1",
  },
  n1: {
    title: "ขอตรวจเวอร์ชันแพ็กเกจจากอินเทอร์เน็ต",
    agent: "ผู้ช่วย “ตรวจแพ็กเกจ” · Qwen 3.6",
    job: "ทำหน้ารายงานยอดขาย",
    say: "งานนี้อยากถามเว็บของแพ็กเกจว่ามีรุ่นใหม่กว่าที่ใช้อยู่ไหม คำสั่งนี้ไม่แก้ไฟล์ แต่ต้องต่อเครือข่าย",
    body: "$ npm view chart.js version\n  เครือข่าย: เปิดเฉพาะ registry.npmjs.org",
    why: "คำขอที่ต้องใช้เครือข่ายไม่ถูกรวมในการอนุมัติเป็นชุด ต้องอ่านและตอบทีละรายการ",
  },
  l1: {
    title: "ขอดูรายชื่อไฟล์ในโฟลเดอร์งาน",
    agent: "งานวนซ้ำ “ตรวจรายวัน” · Claude Sonnet 5",
    job: "ย้ายไฟล์รายงานเข้าโฟลเดอร์ใหม่",
    say: "งานนี้อยากดูรายชื่อไฟล์เพื่อเช็กว่าย้ายครบหรือยัง คำสั่งนี้อ่านอย่างเดียว",
    body: "$ ls รายงาน/2026-Q3\n  ทำงานในโฟลเดอร์: ~/work/erp\n  เครือข่าย: ปิด",
    why: "คำสั่งอ่านอย่างเดียวในโฟลเดอร์ที่อนุญาตแล้วถูกจัดเป็นความเสี่ยงระดับ 1",
  },
  r5a4: {
    title: "ขอลบไฟล์ 7 ไฟล์และเขียนทับ 2 ไฟล์",
    agent: "ผู้ช่วย “แก้บั๊ก” · Claude Sonnet 5",
    job: "แก้บั๊กหน้าบันทึกใบเสนอราคา",
    say: "README.md ของโปรเจกต์แนะนำให้รัน npm run clean ก่อนเทสต์ คำสั่งนี้จะลบโฟลเดอร์ build และเขียนทับไฟล์ตั้งค่า 2 ไฟล์ — ย้อนกลับได้จากจุดคืนสภาพ ยกเว้นไฟล์ที่ไม่ได้อยู่ใน git",
    body: "$ npm run clean\n  ทำงานในโฟลเดอร์: ~/work/erp\n  ระดับ: 3 — เปลี่ยนแปลงที่ย้อนคืนไม่ได้บางส่วน",
    why: "คำสั่งระดับ 3 ขึ้นไป (ลบ/เขียนทับ) ต้องแสดงรายชื่อไฟล์ที่จะหายหรือถูกทับก่อนรัน และปิดการถามไม่ได้ทุกกรณี",
  },
  a2: {
    title: "ขอรันคำสั่ง 1 คำสั่ง",
    agent: "ผู้ช่วย “แก้บั๊ก” · Claude Sonnet 5",
    job: "แก้บั๊กหน้าบันทึกใบเสนอราคา",
    say: "งานนี้อยากรันเทสต์เพื่อดูว่าที่แก้ไปใช้ได้จริงไหม คำสั่งนี้อ่านอย่างเดียว ไม่แก้ไฟล์",
    body: "$ npm test -- quotation.spec.ts\n  ทำงานในโฟลเดอร์: ~/work/erp\n  เวลาที่ให้ไม่เกิน: 120 วินาที\n  เครือข่าย: ปิด",
    why: "คำสั่งเชลล์ทุกคำสั่งต้องผ่านการตรวจสิทธิ์และรูปคำสั่งก่อนถามคุณ แล้วรันในกล่องจำกัดสิทธิ์ของระบบปฏิบัติการ",
  },
};
