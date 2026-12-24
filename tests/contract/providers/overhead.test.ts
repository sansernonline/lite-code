// Time to first token through the TypeScript path against calling the mock directly.
// Not covered: the Rust core, IPC and screen rendering, which do not exist for this path yet.
import { afterAll, beforeAll, describe, expect, it } from "vitest";
import { streamChat } from "../../../src/core/providers/stream/chat";
import { answerFrames, ask, targetFor, WIRE } from "./fixtures";
import { startMock } from "./mock-server";
import type { Mock } from "./mock-server";
import { nodeClient } from "./node-client";

const LIMIT_MS = 150;
const client = nodeClient();
let mock: Mock;
beforeAll(async () => (mock = await startMock(() => ({ frames: answerFrames("openai_compat", ["ok"]) }))));
afterAll(() => mock.close());

const median = (values: number[]) => [...values].sort((a, b) => a - b)[Math.floor(values.length / 2)];

async function direct(text: string) {
  const startedAt = performance.now();
  const response = await fetch(mock.url + WIRE.openai_compat.chatPath, {
    method: "POST",
    body: JSON.stringify({ messages: [{ role: "user", content: text }] }),
  });
  const reader = response.body!.getReader();
  await reader.read();
  const elapsed = performance.now() - startedAt;
  await reader.cancel();
  return elapsed;
}

async function throughApp(text: string) {
  const startedAt = performance.now();
  for await (const event of streamChat(targetFor("openai_compat", mock.url), ask(text), { client }))
    if (event.type === "text") return performance.now() - startedAt;
  throw new Error("no token");
}

async function overheadMs(text: string, runs: number) {
  const base: number[] = [];
  const app: number[] = [];
  for (let i = 0; i < runs; i++) {
    base.push(await direct(text));
    app.push(await throughApp(text));
  }
  const overhead = median(app) - median(base);
  console.log(`overhead ${text.length} chars x${runs}: ${overhead.toFixed(2)} ms`);
  return overhead;
}

// Hundreds of loopback calls need longer than the default 5 s on a loaded machine.
describe("NFR-PERF-01 overhead", { timeout: 60_000 }, () => {
  it("NFR-PERF-01_TC-NFR-001_median_first_token_overhead_over_20_runs_is_within_150ms", async () => {
    expect(await overheadMs("hello", 20)).toBeLessThanOrEqual(LIMIT_MS);
  });

  it.each([1, 10_000])("NFR-PERF-01_TC-NFR-041_%i_characters_over_100_runs_is_within_150ms", async (length) => {
    expect(await overheadMs("ก".repeat(length), 100)).toBeLessThanOrEqual(LIMIT_MS);
  });
});
