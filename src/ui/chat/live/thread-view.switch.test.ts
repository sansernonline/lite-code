import { describe, expect, it } from "vitest";
import type { StoredMessage } from "../../../core/chat/history";
import { lastAuthor, threadView, withSwitchTo } from "./thread-view";

let n = 0;
const row = (role: "user" | "assistant", text: string, modelLabel: string | null = null): StoredMessage => ({
  id: `m${++n}`,
  role,
  origin: role === "user" ? "user" : "model",
  contentJson: JSON.stringify([{ type: "text", text }]),
  status: "complete",
  createdAt: 0,
  modelLabel,
  turnStatus: role === "user" ? null : "done",
  errorCode: null,
  usage: null,
});
const turn = (text: string, model: string | null) => [row("user", text), row("assistant", `ตอบ ${text}`, model)];
const shape = (rows: ReturnType<typeof threadView>) =>
  rows.map((m) => (m.kind === "ai" ? m.modelLabel : m.kind === "me" ? "คุณ" : m.text));

const TO_B = "สลับจาก A เป็น B";
const ALL_SENT = " · ส่งบทสนทนาเดิมต่อครบ";

describe("FR-MDL-06_TC-MDL-006_17a_the_place_of_a_switch_is_marked", () => {
  it("marks it before the question the new model answered, and names every author (TC-CTX-012)", () => {
    const rows = [...turn("1", "A"), ...turn("2", "A"), ...turn("3", "B"), ...turn("4", "C")];

    expect(shape(threadView(rows, null))).toEqual([
      ...["คุณ", "A", "คุณ", "A", TO_B + ALL_SENT, "คุณ", "B"],
      ...["สลับจาก B เป็น C · ส่งบทสนทนาเดิมต่อครบ", "คุณ", "C"],
    ]);
  });

  it("does not say the chat was sent when the new model never took it", () => {
    const failed = { ...row("assistant", "", "B"), status: "error" as const, turnStatus: "error" as const };

    expect(shape(threadView([...turn("1", "A"), row("user", "2"), failed], null))).toContain(TO_B);
  });

  it("does not guess where an older answer does not say who wrote it", () => {
    expect(shape(threadView([...turn("1", null), ...turn("2", "B")], null))).toEqual(["คุณ", "โมเดล", "คุณ", "B"]);
  });

  it("shows a switch as soon as it is picked, at the end of the chat", () => {
    const view = threadView(turn("1", "A"), null);

    expect(shape(withSwitchTo(view, "B"))).toEqual(["คุณ", "A", TO_B]);
    expect(withSwitchTo(view, "A")).toBe(view);
    expect(withSwitchTo([], "B")).toEqual([]);
  });

  it("keeps it before the question while the new model answers", () => {
    const asked = threadView([...turn("1", "A"), row("user", "2")], null).slice(0, 3);

    expect(shape(withSwitchTo(asked, "B"))).toEqual(["คุณ", "A", TO_B, "คุณ"]);
  });
});

describe("FR-CTX-18_the_line_says_what_is_true_of_its_own_question", () => {
  const asked = (text: string, more: Partial<StoredMessage>) => ({ ...row("user", text), ...more });
  const lines = (rows: StoredMessage[]) => threadView(rows, null).flatMap((m) => (m.kind === "switch" ? [m.text] : []));
  const compaction = { id: "S", messageCount: 4 };

  it("gives no count of the oldest messages when some of those are left out", () => {
    const rows = [...turn("1", "A"), asked("2", { compaction, hasCut: true }), row("assistant", "ตอบ", "A")];

    expect(lines(rows)).toEqual([
      "สรุปย่อข้อความเก่าแล้ว · ฉบับเต็มอยู่ในประวัติ · ตัดบางรายการออก ดูได้ที่ “รายการที่ส่ง / ที่ตัดออก”",
    ]);
  });

  it("points to the list only from the latest question, which is the one it shows", () => {
    const rows = [...turn("1", "A"), asked("2", { hasCut: true }), row("assistant", "ตอบ", "B"), ...turn("3", "B")];

    expect(lines(rows)).toEqual(["สลับจาก A เป็น B · ส่งเฉพาะบางส่วนของบทสนทนาเดิม"]);
    expect(lines(rows.slice(0, -2))[0]).toContain("ดูได้ที่ “รายการที่ส่ง / ที่ตัดออก”");
  });
});

describe("FR-CTX-01_only_a_model_that_finished_an_answer_is_the_last_author", () => {
  const failed = () => ({ ...row("assistant", "", "B"), status: "error" as const, turnStatus: "error" as const });

  it("marks the switch at the first question the new model really answers", () => {
    const rows = [...turn("1", "A"), row("user", "2"), failed(), ...turn("3", "B")];

    expect(lastAuthor(rows.slice(0, 4))).toBe("A");
    expect(shape(threadView(rows, null)).at(-3)).toBe(TO_B + ALL_SENT);
  });

  it("goes back to the model before it without a line", () => {
    const view = threadView([...turn("1", "A"), row("user", "2"), failed()], null);

    expect(withSwitchTo(view, "A")).toBe(view);
    expect(withSwitchTo(view, "B")).toBe(view);
  });
});
