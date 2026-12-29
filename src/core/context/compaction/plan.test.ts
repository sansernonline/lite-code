import { describe, expect, it } from "vitest";
import type { CanonicalMessage } from "../../schema/content";
import { planCompaction, tokensIn, withSummary, type Compaction } from "./plan";

/** `turns` questions with answers of about `size` tokens each, and one more question. */
function chat(turns: number, size: number): CanonicalMessage[] {
  const say = (id: string, role: "user" | "assistant", text: string): CanonicalMessage => ({
    id,
    role,
    origin: role === "user" ? "user" : "model",
    blocks: [{ type: "text", text }],
  });
  const rounds = Array.from({ length: turns }, (_, i) => [
    say(`q${i + 1}`, "user", `question ${i + 1}`),
    say(`a${i + 1}`, "assistant", "x".repeat(size * 4)),
  ]);
  return [...rounds.flat(), say("q", "user", "the next question")];
}
const kept = (throughMessageId: string, messageCount: number, summary = "short"): Compaction => ({
  id: `c-${throughMessageId}`,
  throughMessageId,
  messageCount,
  summary,
});

describe("FR-CTX-03_17c_only_the_oldest_turns_make_room", () => {
  it("TC-CTX-003_150k_tokens_into_32k_keeps_the_newest_turns_whole", () => {
    const messages = chat(15, 10_000);

    const plan = planCompaction(messages, 32_000)!;

    expect(plan.tokens).toBeGreaterThan(150_000);
    // One turn of 10k is left beside the question; two would pass half of the window.
    expect(messages[plan.count].id).toBe("q15");
    expect(withSummary(messages, plan.count, "สรุป").map((m) => m.id)).toEqual(["summary", "q15", "a15", "q"]);
  });

  it("does nothing when the chat fits or the window is unknown", () => {
    expect(planCompaction(chat(15, 10_000), 1_000_000)).toBeNull();
    expect(planCompaction(chat(15, 10_000), null)).toBeNull();
  });

  it("never summarises the question being asked, however long", () => {
    const [question] = chat(0, 0);
    const long = { ...question, blocks: [{ type: "text" as const, text: "x".repeat(400_000) }] };
    expect(planCompaction([long], 8_000)).toBeNull();
    expect(planCompaction([...chat(1, 10).slice(0, 2), long], 8_000)).toMatchObject({ count: 2 });
  });

  it("counts Thai as more tokens than as many English letters", () => {
    expect(tokensIn("ก".repeat(300))).toBe(200);
    expect(tokensIn("x".repeat(300))).toBe(75);
  });
});

describe("FR-CTX-03_17c_a_summary_is_used_again", () => {
  const messages = chat(15, 10_000);

  it("as long as it and the rest still fit, with the most original text", () => {
    const summaries = [kept("a15", 30), kept("a14", 28), kept("a2", 4)];
    expect(planCompaction(messages, 32_000, summaries)).toMatchObject({ count: 28, saved: { id: "c-a14" } });
  });

  it("is where a longer one starts when it no longer does", () => {
    expect(planCompaction(messages, 32_000, [kept("a2", 4), kept("a5", 10)])).toMatchObject({
      count: 28,
      base: { id: "c-a5" },
    });
  });

  it("not when it was made in another branch", () => {
    const plan = planCompaction(messages, 32_000, [kept("a14-of-another-branch", 28)])!;
    expect(plan).not.toHaveProperty("saved");
    expect(plan).not.toHaveProperty("base");
  });
});
