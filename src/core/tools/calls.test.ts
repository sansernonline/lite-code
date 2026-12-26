import { describe, expect, it } from "vitest";
import type { ContentBlock } from "../schema/content";
import { callsOf } from "./calls";

const use = (callId: string): ContentBlock => ({ type: "tool_use", callId, name: "fs_read", args: { path: "a" } });
const result = (callId: string, text: string, state?: "refused" | "failed"): ContentBlock => ({
  type: "tool_result",
  callId,
  content: [{ type: "text", text }],
  ...(state && { state }),
});

describe("FR-TOOL-06 14c what the conversation shows of a call", () => {
  it("pairs each call with its result and its state", () => {
    const calls = callsOf([
      use("1"),
      use("2"),
      use("3"),
      use("4"),
      result("1", "ok"),
      result("2", "no", "refused"),
      result("3", "boom", "failed"),
    ]);

    expect(calls.map((c) => [c.callId, c.state, c.result])).toEqual([
      ["1", "done", "ok"],
      ["2", "refused", "no"],
      ["3", "failed", "boom"],
      ["4", "open", undefined],
    ]);
  });
});
