import { describe, expect, it } from "vitest";
import { textOf, type StoredMessage } from "../../../core/chat/history";
import { threadView } from "./thread-view";

const stored = (patch: Partial<StoredMessage>): StoredMessage => ({
  id: "a",
  role: "assistant",
  origin: "model",
  contentJson: '[{"type":"text","text":"ครึ่ง"}]',
  status: "complete",
  createdAt: 0,
  modelLabel: "m",
  turnStatus: "done",
  errorCode: null,
  usage: null,
  ...patch,
});
const answers = (...rows: StoredMessage[]) => threadView(rows, null).flatMap((m) => (m.kind === "ai" ? [m] : []));

describe("FR-UI-06_13b_an_answer_that_did_not_end_by_itself_says_so", () => {
  it.each([
    ["max_tokens", "ความยาวสูงสุด"],
    ["context_full", "บริบทเต็ม"],
    ["refusal", "ปฏิเสธ"],
  ])("%s keeps the text and adds a notice", (errorCode, words) => {
    const [answer] = answers(stored({ errorCode }));

    expect(answer).toMatchObject({ text: "ครึ่ง", status: "complete" });
    expect(answer.notice).toContain(words);
  });

  it("says when the answer is empty", () => {
    const [answer] = answers(stored({ contentJson: "[]" }));

    expect(answer.notice).toContain("ว่างเปล่า");
    expect(answer.retryLabel).toBe("ลองใหม่");
  });

  it("gives a question with no answer a notice and a retry", () => {
    const question = stored({ id: "q", role: "user", origin: "user", turnStatus: null });

    const [answer] = answers(question);

    expect(answer.notice).toContain("ยังไม่ได้รับคำตอบ");
    expect(answer.retryLabel).toBe("ลองใหม่");
  });

  it.each([
    ["context_too_long", "ย่อบริบท"],
    ["stream_cut", "ลองต่อ"],
  ])("%s does not name an action that is not offered", (errorCode, action) => {
    const first = stored({ status: "partial", turnStatus: "error", errorCode });

    const [answer] = answers(first, stored({ id: "b" }));

    expect(answer.notice).not.toContain(action);
  });

  it("FR-CTX-15_reads_a_damaged_row_as_empty_text", () => {
    for (const contentJson of ["not json", "{}", '[1,null,{"type":"text"}]']) {
      expect(textOf(stored({ contentJson }))).toBe("");
    }
  });
});
