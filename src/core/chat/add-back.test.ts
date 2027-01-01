import { describe, expect, it } from "vitest";
import { tokensOfAll, type Compaction } from "../context/compaction/plan";
import type { CanonicalMessage, ContentBlock } from "../schema/content";
import { offerOf } from "./add-back";
import { assemble } from "./assemble";

const words = [
  ...["database", "holidays", "football", "invoices", "painting", "sculpture", "airplane", "keyboard"],
  ...["zucchini", "mountain", "elephant", "umbrella", "gigantic", "velocity"],
];
const said = (id: string, role: "user" | "assistant", text: string): CanonicalMessage => ({
  id,
  role,
  origin: role === "user" ? "user" : "model",
  blocks: [{ type: "text", text }],
});
/** Each turn takes about `tokens` with a word of its own. */
const chat = (turns: number, tokens: number, ask = (word: string) => `ask ${word}`) => [
  ...words
    .slice(0, turns)
    .flatMap((word, i) => [
      said(`q${i + 1}`, "user", ask(word)),
      said(`a${i + 1}`, "assistant", `${word} `.repeat((tokens * 4) / (word.length + 1))),
    ]),
  said("q", "user", "why so"),
];
const file = (id: string, tokens: number): ContentBlock => ({
  type: "attachment",
  attachmentId: id,
  name: `${id}.txt`,
  mime: "text/plain",
  tokens,
  isPartial: false,
});
const summary: Compaction = { id: "S", throughMessageId: "a3", messageCount: 6, summary: "short", isByUser: true };

function offered(
  whole: CanonicalMessage[],
  { contextWindow = null as number | null, compactions = [] as Compaction[] } = {},
) {
  const asking = { contextWindow, question: "why so", compactions, keep: [] };
  const made = assemble(whole, asking);
  return { made, offer: offerOf(whole, asking, made) };
}
const ids = (messages: readonly { id: string }[]) => messages.map((m) => m.id);

describe("FR-CTX-17_FR-BRAIN-03_what_mini_brain_may_add_back", () => {
  it("offers the turns left behind, the newest first, with their first words", () => {
    const { made, offer } = offered(chat(9, 2_900));

    expect(ids(offer!.turns)).toEqual(ids(made.dropped).reverse());
    expect(offer!.turns[0]).toEqual({ id: "q6", words: "ask sculpture", tokens: made.dropped.at(-1)!.tokens });
    // A third of the 12,000 for the history.
    expect(offer!.budget).toBe(4_000);
  });

  it("offers nothing when no turn is left behind", () => {
    expect(offered(chat(3, 1_000)).offer).toBeNull();
  });

  it("offers nothing when the chat has to be summed up first", () => {
    const { made, offer } = offered(chat(14, 2_900), { contextWindow: 8_000 });

    expect(made.plan?.saved).toBeUndefined();
    expect(made.dropped.length).toBeGreaterThan(0);
    expect(offer).toBeNull();
  });

  it("does not offer a turn too large to add", () => {
    expect(offered(chat(9, 4_500)).offer).toBeNull();
  });

  it("leaves no more room than the window has", () => {
    const contextWindow = 12_000;
    const { made, offer } = offered(chat(12, 1_500), { contextWindow });

    expect(offer!.budget).toBe(Math.floor(contextWindow * 0.75 - tokensOfAll(made.messages)));
    expect(offer!.budget).toBeLessThan(4_000);
  });

  it("cuts long words, and names the files without what is in them", () => {
    const whole = chat(9, 2_900, (word) => `${word}\n\n `.repeat(200));
    whole[10].blocks.unshift({ ...file("plan", 30), text: "SECRET-IN-FILE" } as ContentBlock);

    const [first] = offered(whole).offer!.turns;

    expect(first.words).toBe(`${"sculpture ".repeat(10).trim()} · plan.txt`);
  });

  it("adds what was named in its place, and takes nothing away", () => {
    const { made, offer } = offered(chat(9, 2_900));

    const wider = offer!.withTurns(["q2"])!;

    expect(ids(wider.messages)).toEqual(["q1", "a1", "q2", "a2", ...ids(made.messages).slice(2)]);
    expect(ids(wider.dropped)).toEqual(ids(made.dropped).filter((id) => id !== "q2"));
  });

  it("keeps the code's choice when the turns named are together above the budget", () => {
    const { offer } = offered(chat(9, 2_900));

    expect(offer!.withTurns(["q2", "q3"])).toBeNull();
  });

  it("keeps the code's choice when a turn that goes would change", () => {
    const whole = chat(9, 2_900);
    whole[0].blocks.unshift(file("plan", 40));
    whole[10].blocks.unshift(file("plan", 40));
    const { made, offer } = offered(whole);
    expect(made.messages[0].blocks[0]).toMatchObject({ type: "attachment", name: "plan.txt" });

    // The file would go with the newer turn, and no more with the one the code chose.
    expect(offer!.withTurns(["q6"])).toBeNull();
    expect(offer!.withTurns(["q5"])).not.toBeNull();
  });

  it("goes on with the same saved summary, and offers nothing it stands for", () => {
    const { made, offer } = offered(chat(14, 2_900), { contextWindow: 100_000, compactions: [summary] });
    expect(made.plan?.saved?.id).toBe("S");

    expect(ids(offer!.turns)).not.toContain("q2");
    const wider = offer!.withTurns([offer!.turns[0].id])!;

    expect(wider.plan?.saved?.id).toBe("S");
    expect(ids(wider.messages)).toContain(offer!.turns[0].id);
  });
});
