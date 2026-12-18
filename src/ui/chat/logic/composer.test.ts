import { describe, expect, it } from "vitest";
import {
  EMPTY_LOOP_PROMPT,
  LOOP_STOP_OPTIONS,
  RUNTIME_REFUSAL_NOTICE,
  loopStopNote,
  newComposer,
  setMode,
  startLoop,
} from "./composer";

describe("FR-UI-12_TC-UI-012_per_turn_mode_and_loop_stop_conditions", () => {
  it("switches Chat, Agent and Loop and returns to Chat in a new conversation", () => {
    const looped = setMode(newComposer(), "loop");

    expect(looped.mode).toBe("loop");
    expect(setMode(looped, "agent").mode).toBe("agent");
    expect(newComposer().mode).toBe("chat");
  });

  it("shows the stop conditions, round limit and budget only in Loop mode", () => {
    const note = loopStopNote(setMode(newComposer(), "loop"), 5);

    expect(note).toBe("วนจนกว่า เทสต์ผ่านทั้งหมด · สูงสุด 6 รอบ · งบ ฿5");
    expect(LOOP_STOP_OPTIONS).toEqual(["เทสต์ผ่านทั้งหมด", "ไม่มีของใหม่", "ผู้ตรวจอนุมัติ"]);
    expect(loopStopNote(newComposer(), 5)).toBe("");
  });
});

describe("FR-UI-12_TC-UI-055_loop_start_with_empty_input", () => {
  it("refuses with the mockup message, creates no job and keeps focus on the input", () => {
    const state = setMode(newComposer(), "loop");

    const result = startLoop(state, "   ");

    expect(result).toEqual({ started: false, message: EMPTY_LOOP_PROMPT, focus: "input" });
    expect(EMPTY_LOOP_PROMPT).toBe("ยังไม่ได้พิมพ์โจทย์ — พิมพ์สั่งงานด้านบนก่อน หรือเลือกจาก “งานที่คนทำบ่อย”");
    expect(state.mode).toBe("loop");
  });

  it("starts when the input has text", () => {
    expect(startLoop(setMode(newComposer(), "loop"), "แก้เทสต์")).toEqual({ started: true });
  });
});

describe("NFR-SEC-10_TC-NFR-068_runtime_refusal_notice", () => {
  // Runtime part (command written outside scope, blocked by the OS sandbox) waits for row 6a-6c.
  it("says the command was re-checked at run time and never calls the text check a boundary", () => {
    expect(RUNTIME_REFUSAL_NOTICE).toBe(
      "คำสั่งนี้ถูกปฏิเสธตอนรัน แม้ผ่านการอนุมัติแล้ว — ระบบตรวจซ้ำก่อนทำงานจริงเสมอ",
    );
    expect(RUNTIME_REFUSAL_NOTICE).not.toMatch(/ขอบเขตความปลอดภัย|ปลอดภัยแล้ว/);
  });
});
