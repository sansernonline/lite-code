import { describe, expect, it } from "vitest";
import type { StoredMessage } from "../../../core/chat/history";
import { threadView, withSwitchTo } from "./thread-view";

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
