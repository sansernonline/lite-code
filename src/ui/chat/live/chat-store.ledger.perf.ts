/** Run by `npm run test:perf:context`, alone: beside the other test files it would measure them. */
import { describe, expect, it } from "vitest";
import { planCompaction } from "../../../core/context/compaction/plan";
import { setup } from "./tool-rig";

/** Tokens as the app counts them: 4 letters each. */
const TOKENS = 200_000;
const LIMIT_MS = 400;

/** From pressing send with a chat of that size to the request leaving, everything in the app's own hands. */
async function assembleTimes(count: number) {
  const rig = setup();
  const answer = "word ".repeat(4_000);
  const turns = TOKENS / (2 * (answer.length / 4));
  for (let i = 0; i < turns; i++) {
    rig.fake.provider.script.push({ pieces: [answer] });
    await rig.send(answer.trim());
  }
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
    await rig.send("q");
    times.push(leftAt - startedAt);
    rig.fake.core.invoke = invoke;
  }
  const size = rig.fake.named("provider_request").at(-1)!.request.body.length / 4;
  return { times, size };
}

describe("NFR-PERF-05_a_context_of_200000_tokens_is_put_together_in_400_ms", () => {
  // Again when another program held the processor: the limit is for this app's own work.
  it("TC-NFR-005_median_of_10_and_TC-NFR-045_longest_of_20", { retry: 2, timeout: 60_000 }, async () => {
    const { times, size } = await assembleTimes(20);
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
});
