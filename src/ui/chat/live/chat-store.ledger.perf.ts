/** Run by `npm run test:perf:context`, alone: beside the other test files it would measure them. */
import { describe, expect, it } from "vitest";
import { planCompaction } from "../../../core/context/compaction/plan";
import type { ContextItems } from "../../../core/obs/store";
import { setup } from "./tool-rig";

/** Tokens as the app counts them: 4 letters each. */
const TOKENS = 200_000;
const LIMIT_MS = 400;

type Rig = ReturnType<typeof setup>;

/** Brings back every turn left out, so that the whole chat goes. */
async function restoreAll(rig: Rig) {
  for (let i = 0; i < 4; i++) await rig.send("q");
  const turnId = `turn-${rig.fake.named("turn_begin").length}`;
  const { dropped } = (await rig.fake.core.invoke("context_items_get", { turnId })) as ContextItems;
  for (const { itemRef } of dropped) await rig.chats.restoreTurn("chat-1", itemRef!, 1_000_000);
}

/** From pressing send with a chat of that size to the request leaving, everything in the app's own hands. */
async function assembleTimes(count: number, question: string, prepare = async (_: Rig) => {}) {
  const rig = setup();
  const answer = "word ".repeat(4_000);
  const turns = TOKENS / (2 * (answer.length / 4));
  for (let i = 0; i < turns; i++) {
    rig.fake.provider.script.push({ pieces: [answer] });
    await rig.send(answer.trim());
  }
  await prepare(rig);
  const rows = rig.thread().rows.map((m) => ({
    id: m.id,
    role: m.role,
    origin: m.origin,
    blocks: JSON.parse(m.contentJson),
  }));
  const times: number[] = [];
  for (let i = 0; i < count; i++) {
    let leftAt = 0;
    const invoke = rig.fake.core.invoke;
    rig.fake.core.invoke = async (command, args) => {
      if (command === "provider_request") leftAt = performance.now();
      return invoke(command, args);
    };
    rig.fake.provider.script = [{ pieces: ["ok"] }];
    const startedAt = performance.now();
    planCompaction(rows as never, 1_000_000);
    await rig.send(question);
    times.push(leftAt - startedAt);
    rig.fake.core.invoke = invoke;
  }
  const size = rig.fake.named("provider_request").at(-1)!.request.body.length / 4;
  return { times, size };
}

describe("NFR-PERF-05_a_context_of_200000_tokens_is_put_together_in_400_ms", () => {
  // Again when another program held the processor: the limit is for this app's own work.
  it("TC-NFR-005_median_of_10_and_TC-NFR-045_longest_of_20", { retry: 2, timeout: 60_000 }, async () => {
    const { times, size } = await assembleTimes(20, "q", restoreAll);
    const median = times.slice(0, 10).sort((a, b) => a - b)[5];
    console.info(
      `context ${Math.round(size)} tokens: median ${median.toFixed(0)} ms, max ${Math.max(...times).toFixed(0)} ms`,
    );

    // A clock that never saw the request leave would pass with a negative time.
    expect(Math.min(...times)).toBeGreaterThan(0);
    expect(size).toBeGreaterThanOrEqual(TOKENS);
    expect(median).toBeLessThanOrEqual(LIMIT_MS);
    expect(Math.max(...times)).toBeLessThanOrEqual(LIMIT_MS);
  });

  it("FR-CTX-17_also_when_the_turns_that_matter_are_picked_out_of_it", { retry: 2, timeout: 60_000 }, async () => {
    const { times, size } = await assembleTimes(20, "another word about it");
    console.info(`picked ${Math.round(size)} tokens: max ${Math.max(...times).toFixed(0)} ms`);

    expect(Math.min(...times)).toBeGreaterThan(0);
    expect(size).toBeLessThan(TOKENS / 4);
    expect(Math.max(...times)).toBeLessThanOrEqual(LIMIT_MS);
  });
});
