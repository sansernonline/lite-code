import { describe, expect, it } from "vitest";
import type { CanonicalMessage, CanonicalRequest } from "../../schema/content";
import { anthropic } from "./anthropic";
import { prepare } from "./turns";

const call = (callId: string) => ({ type: "tool_use" as const, callId, name: "fs_read", args: {} });
const result = (callId: string, origin: "tool_result" | "web_content" = "tool_result"): CanonicalMessage => ({
  id: callId,
  role: "tool",
  origin,
  blocks: [{ type: "tool_result", callId, content: [{ type: "text", text: `out ${callId}` }] }],
});
const chat: CanonicalRequest = {
  messages: [
    { id: "q", role: "user", origin: "user", blocks: [{ type: "text", text: "q" }] },
    { id: "a", role: "assistant", origin: "model", blocks: [call("c1"), call("c2")] },
    result("c1"),
    result("c2", "web_content"),
  ],
  tools: [{ name: "fs_read", description: "read", inputSchema: { type: "object" } }],
  params: {},
};
const body = (request: CanonicalRequest) =>
  anthropic.buildRequest(prepare(request, "anthropic"), "m", {}).body as {
    system?: string;
    tools?: unknown[];
    messages: { role: string; content: { type: string; tool_use_id?: string; text?: string }[] }[];
  };

describe("FR-MDL-02_tool_results_are_data", () => {
  it("go to Anthropic as one user turn of tool_result blocks, apart from any text", () => {
    const sent = body(chat);

    expect(sent.messages.map((m) => m.role)).toEqual(["user", "assistant", "user"]);
    expect(sent.messages[2].content.map((c) => [c.type, c.tool_use_id])).toEqual([
      ["tool_result", "c1"],
      ["tool_result", "c2"],
    ]);
    expect(sent.system).toBeUndefined();
  });

  it("travel as labelled text when the request offers no tool", () => {
    const sent = body({ ...chat, tools: undefined, flattenTools: true });

    expect(sent).not.toHaveProperty("tools.0");
    expect(JSON.stringify(sent.messages)).not.toContain('"tool_use"');
    expect(JSON.stringify(sent.messages)).toContain("ข้อมูลจาก web_content");
  });

  it("fences flattened text with a delimiter of its own for each request", () => {
    const flat = () => JSON.stringify(body({ ...chat, tools: undefined, flattenTools: true }).messages);
    const fenceOf = (sent: string) => /<data ([0-9a-f-]{36})>/.exec(sent)?.[1];
    const first = flat();
    const fence = fenceOf(first)!;

    expect(first).toContain(`out c1\\n</data ${fence}>`);
    expect(fenceOf(flat())).not.toBe(fence);
  });

  it("leaves out a result whose call is no longer in the history", () => {
    const cut = body({ ...chat, messages: [chat.messages[0], result("gone")] });

    expect(cut.messages).toHaveLength(1);
  });
});
