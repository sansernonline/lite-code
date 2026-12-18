import type { WorkStatus } from "../../core/status/models";
import type { ChatRef } from "./logic/sidebar";

// Mock data copied from the mockup round 23 (CONVS, AG_PROJ). No core calls in piece 10.
export type ChatRow = ChatRef & { status: WorkStatus; approvals: number };
export type Project = { id: string; name: string; initial: string; tone: string; chats: ChatRow[] };

const chat = (id: string, title: string, status: WorkStatus, approvals = 0, pinned = false): ChatRow => ({
  id,
  title,
  status,
  approvals,
  pinned,
});

export const PROJECTS: Project[] = [
  {
    id: "billing",
    name: "billing-service",
    initial: "B",
    tone: "--g1",
    chats: [chat("c5", "ตรวจโค้ดโมดูลใบเสนอราคา", "failed")],
  },
  {
    id: "mig",
    name: "งานย้ายระบบ",
    initial: "M",
    tone: "--g2",
    chats: [chat("c6", "วางแผนย้ายอีเมลองค์กร", "idle"), chat("c9", "ไล่หาสาเหตุหน้าจอค้าง", "idle")],
  },
  {
    id: "docs",
    name: "เอกสารและสรุป",
    initial: "D",
    tone: "--g3",
    chats: [chat("c2", "สรุปประชุมสัปดาห์นี้", "idle"), chat("c10", "รายงานรายเดือน", "idle")],
  },
];

export const PINNED_AND_OTHER: ChatRow[] = [
  chat("c1", "ย้าย billing service ไป Rust", "awaiting_approval", 2, true),
  chat("c11", "ทำหน้ารายงานยอดขาย", "awaiting_approval", 1),
  chat("c12", "แก้บั๊กหน้า login", "awaiting_decision"),
  chat("c13", "เลือกไลบรารีกราฟ", "done_unseen"),
  chat("c4", "ร่างอีเมลตอบลูกค้า", "running"),
  chat("c14", "แปลคู่มือผู้ใช้ 40 หน้า", "idle"),
  chat("c3", "เทียบฐานข้อมูลสำหรับงาน ERP", "idle"),
  chat("c15", "ร่างสัญญาเช่า", "idle"),
  chat("c16", "สรุปรายรับรายจ่าย", "idle"),
];

export const PENDING_APPROVALS = 3;

// D86: the connection chip is mock data in this piece.
export const MOCK_CONNECTION = { name: "Server ออฟฟิศ", status: "เชื่อมต่อแล้ว" };
export const OPEN_CHAT_TITLE = "แชตใหม่";
export const OPEN_PROJECT = PROJECTS[0];
