import { describe, expect, it } from "vitest";
import { planCompaction, tokensIn, tokensOfAll } from "../context/compaction/plan";
import { partsOf } from "../context/ledger/ledger";
import type { CanonicalMessage, ContentBlock } from "../schema/content";
import { filled, sized } from "./attachments";

const file = (attachmentId: string, tokens: number, mime = "text/plain"): ContentBlock => ({
  type: "attachment",
  attachmentId,
  name: `${attachmentId}.txt`,
  mime,
  tokens,
});
const user = (id: string, ...blocks: ContentBlock[]): CanonicalMessage => ({
  id,
  role: "user",
  origin: "user",
  blocks,
});
const tokensOfFiles = (messages: CanonicalMessage[]) =>
  messages.flatMap((m) => m.blocks.flatMap((b) => (b.type === "attachment" ? [[b.attachmentId, b.tokens]] : [])));

describe("FR-CTX-09 how much of an attachment a request takes", () => {
  it("FR-CTX-09_TC-CTX-009_a_file_that_fits_beside_the_chat_goes_whole", () => {
    const [message] = sized([user("m1", file("a", 8_000))], 200_000);

    expect(message.blocks[0]).toMatchObject({ tokens: 8_000, isPartial: false });
  });

  it("FR-CTX-09_TC-CTX-010_a_file_over_the_window_gets_a_fixed_share_of_it", () => {
    const [message] = sized([user("m1", file("a", 500_000))], 128_000);

    expect(message.blocks[0]).toMatchObject({ tokens: 38_400, isPartial: true });
  });

  it("FR-CTX-09_the_newer_file_goes_whole_first_and_an_older_one_shrinks", () => {
    const chat = [user("m1", file("old", 60_000)), user("m2", file("new", 60_000))];

    const [[, older], [, newer]] = tokensOfFiles(sized(chat, 100_000));

    expect(newer).toBe(60_000);
    // What is left of three quarters of the window, less the few words of the chat.
    expect(older).toBeGreaterThan(14_900);
    expect(older).toBeLessThanOrEqual(15_000);
  });

  it("FR-CTX-09_compaction_and_the_ledger_count_the_file_and_not_only_its_name", () => {
    const long = "word ".repeat(10_000);
    const contents = new Map([["a", { text: long, data: null, isPartial: false, tokens: tokensIn(long) }]]);
    const chat = [user("m1", file("a", tokensIn(long))), user("m2", { type: "text", text: "q" })];

    const { messages } = filled(chat, contents);

    expect(tokensOfAll(messages)).toBeGreaterThan(tokensIn(long));
    expect(planCompaction(chat, 8_000)?.count).toBe(1);
    expect(partsOf({ messages, params: {} }, {}).find((p) => p.category === "attachments")).toEqual({
      category: "attachments",
      tokens: tokensIn(long),
      itemCount: 1,
    });
  });
});
