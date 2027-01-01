import { describe, expect, it } from "vitest";
import type { Round } from "../chat/live/chat-store";
import { jobsOf, queuedOnly } from "./run-view";

const round = (patch: Partial<Round> = {}): Round => ({
  state: "done",
  isPreparing: false,
  notice: "",
  storeNotice: "",
  errorCode: null,
  retryLabel: null,
  modelLabel: "llama3",
  account: "Ollama",
  startedAt: 1,
  endedAt: 2,
  isSeen: false,
  ...patch,
});
const chats = ["done", "live", "asks", "broke", "seen"].map((id) => ({ id, title: id }));
const jobs = (rounds: Record<string, Round>, requests: [string, string][] = []) =>
  jobsOf(
    chats,
    rounds,
    requests.map(([conversationId, title]) => ({ conversationId, title })),
  );

describe("FR-EASE-05_TC-EASE-006_a_sentence_says_whose_turn_it_is", () => {
  it("puts what waits for the user on top", () => {
    const all = jobs(
      {
        seen: round({ isSeen: true }),
        done: round(),
        live: round({ state: "running", endedAt: null }),
        asks: round({ state: "running", endedAt: null }),
        broke: round({ state: "failed", errorCode: "auth" }),
      },
      [["asks", "ขอเขียนไฟล์"]],
    );

    expect(all.map((j) => j.chatId)).toEqual(["asks", "broke", "live", "done", "seen"]);
    expect(all[0].say).toBe("ถึงตาคุณ — มีคำขอ “ขอเขียนไฟล์” รอให้อนุญาตหรือไม่อนุญาต");
    expect(all[2].say).toBe("โมเดลกำลังตอบ — คุณยังไม่ต้องทำอะไร");
    expect(all[3].say).toBe("ตอบเสร็จแล้ว — ถึงตาคุณเปิดอ่าน");
  });

  it("counts the other requests of the same chat", () => {
    const [job] = jobs({}, [
      ["asks", "ขอเขียนไฟล์"],
      ["asks", "ขอรันคำสั่ง"],
    ]);

    expect(job.say).toContain("และอีก 1 คำขอ");
  });

  it("names the account that failed, then what still works", () => {
    const [job] = jobs({ broke: round({ state: "failed", errorCode: "auth", notice: "ตรวจกุญแจ" }) });

    expect(job.say).toBe("คำตอบจากบัญชี Ollama ไม่สำเร็จ: ตรวจกุญแจ");
    expect(job.also).toBe("ถึงตาคุณ · งานในแชตอื่นไม่ถูกหยุด และแชตนี้ยังเปิดอ่านได้");
  });

  it("does not blame an account for what never left the machine", () => {
    const [job] = jobs({ broke: round({ state: "failed", notice: "บันทึกลงเครื่องไม่สำเร็จ" }) });

    expect(job.say).toBe("บันทึกลงเครื่องไม่สำเร็จ");
  });

  it("does not ask to read again what was read", () => {
    const [job] = jobs({ done: round({ notice: "คำตอบว่าง", isSeen: true }) });

    expect(job.say).toBe("คำตอบว่าง — คุณเปิดอ่านแล้ว");
  });

  it("tells a failure from a save that did not work, and says both", () => {
    const failed = round({ state: "failed", errorCode: "auth", notice: "ตรวจกุญแจ", storeNotice: "บันทึกไม่สำเร็จ" });

    const [job] = jobs({ broke: failed });

    expect(job.say).toBe("คำตอบจากบัญชี Ollama ไม่สำเร็จ: ตรวจกุญแจ");
    expect(job.also).toContain("บันทึกไม่สำเร็จ");
    expect(job.also).toContain("งานในแชตอื่นไม่ถูกหยุด");
  });

  it("says the model has nothing yet while the message is being prepared", () => {
    const [job] = jobs({ live: round({ state: "running", isPreparing: true }) });

    expect(job.say).toBe("กำลังเตรียมข้อความ ยังไม่ได้ส่งให้โมเดล — คุณยังไม่ต้องทำอะไร");
  });

  it("says what can be done after a stop", () => {
    const [job] = jobs({ done: round({ state: "stopped", notice: "หยุดตามที่คุณสั่ง" }) });

    expect(job.say).toBe("หยุดตามที่คุณสั่ง — เปิดแชตเพื่อสั่งต่อได้");
  });

  it("is never without words", () => {
    const all = jobs({ broke: round({ state: "failed" }), done: round({ state: "stopped" }) });

    expect(all.map((j) => j.say)).toEqual(["คำตอบไม่สำเร็จ", "หยุดตามที่คุณสั่ง — เปิดแชตเพื่อสั่งต่อได้"]);
  });

  it("leaves out a chat that is not there", () => {
    expect(jobs({}, [["gone", "ขอเขียนไฟล์"]])).toEqual([]);
  });
});

describe("FR-QUEUE-07 a chat whose only business is its queue", () => {
  const counts = {
    live: { waiting: 2, paused: false },
    seen: { waiting: 1, paused: true },
    gone: { waiting: 1, paused: true },
  };

  it("TC-QUEUE-019 is listed beside the jobs, never twice and never a deleted one", () => {
    const listed = queuedOnly(chats, jobs({ live: round({ state: "running" }) }), counts);

    expect(listed).toEqual([{ chatId: "seen", title: "seen", count: { waiting: 1, paused: true } }]);
  });

  it("TC-QUEUE-019 keeps a chat older than the list under the title core gave", () => {
    const old = { waiting: 1, paused: true, title: "แชตเก่า" };

    const listed = queuedOnly(chats, [], { old, seen: { ...old, title: "ชื่อก่อนเปลี่ยน" } });

    expect(listed.map((q) => [q.chatId, q.title])).toEqual([
      ["seen", "seen"],
      ["old", "แชตเก่า"],
    ]);
  });

  it("TC-QUEUE-019 lists in the order of the chats, whichever was counted last", () => {
    const one = { waiting: 1, paused: true };

    const first = queuedOnly(chats, [], { live: one, done: one });
    const second = queuedOnly(chats, [], { done: one, live: one });

    expect(first.map((q) => q.chatId)).toEqual(["done", "live"]);
    expect(second).toEqual(first);
  });
});
