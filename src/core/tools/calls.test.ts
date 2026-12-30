import { describe, expect, it } from "vitest";
import { readFileSync } from "node:fs";
import type { ContentBlock, ResultState } from "../schema/content";
import type { Tools } from "./commands";
import { APPROVED_ALREADY, runCall } from "./run-call";
import { callsOf, MAY_HAVE_RUN_TEXTS, NOT_RUN_TEXTS } from "./calls";

const use = (callId: string): ContentBlock => ({ type: "tool_use", callId, name: "fs_read", args: { path: "a" } });
const result = (callId: string, text: string, state?: ResultState, page?: string): ContentBlock => ({
  type: "tool_result",
  callId,
  content: [{ type: "text", text }],
  ...(state && { state }),
  ...(page && { page }),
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

describe("D1 a call that never ran is not shown as done", () => {
  const stateOf = (text: string, state?: ResultState) => callsOf([use("1"), result("1", text, state)])[0].state;

  it("keeps the state that was stored", () => {
    expect(stateOf("x", "unknown")).toBe("unknown");
  });

  it.each(NOT_RUN_TEXTS)("reads a stored result without a state as refused: %s", (text) => {
    expect(stateOf(text)).toBe("refused");
  });

  it.each(MAY_HAVE_RUN_TEXTS)("reads a stored result without a state as unknown: %s", (text) => {
    expect(stateOf(text)).toBe("unknown");
  });

  it("knows every not-run text core writes", () => {
    const store = readFileSync("src-tauri/src/store/chat.rs", "utf8");
    const rust = (name: string) => store.match(new RegExp(`const ${name}: &str =\\s*"([^"]+)"`))![1];

    expect(NOT_RUN_TEXTS).toContain(rust("NOT_RUN"));
    expect(MAY_HAVE_RUN_TEXTS).toContain(rust("MAY_HAVE_RUN"));
  });

  it("knows how core words an approval already given", () => {
    const messages = readFileSync("src-tauri/src/tools/messages.rs", "utf8");
    const sentence = messages.match(/format!\("([^"]*\{verdict\}[^"]*)"\)/)![1];

    expect(sentence.replace("{verdict}", "อนุญาต")).toContain(APPROVED_ALREADY);
  });
});

describe("14d a stored state wins over what the text says", () => {
  const call = (text: string, state?: ResultState) => callsOf([use("1"), result("1", text, state)])[0];

  it.each([...NOT_RUN_TEXTS, ...MAY_HAVE_RUN_TEXTS])("a success that prints core's words is done: %s", (text) => {
    const shown = call(text, "done");

    expect([shown.state, shown.page]).toEqual(["done", undefined]);
  });

  it("matches a row without a state only by the whole text", () => {
    expect(call("deleted 40 files — ไม่มีอะไรถูกเขียนหรือรัน").state).toBe("done");
  });

  it.each(MAY_HAVE_RUN_TEXTS)("reads a stored failure that was stopped midway as unknown: %s", (text) => {
    expect(call(text, "failed").state).toBe("unknown");
  });

  it("takes the page from the stored result, never from its text", () => {
    const said = result("1", "ดูที่หน้า “กฎอนุญาตคำสั่ง”", "failed");
    const sent = result("2", "x", "refused", "safe");

    const pages = callsOf([use("1"), use("2"), said, sent]).map((c) => c.page);

    expect(pages).toEqual([undefined, "safe"]);
  });
});

describe("14d a command that was not seen to its end", () => {
  it("is unknown, not done", async () => {
    const result = { origin: "tool_result", content: "ตัด", truncated: false, unfinished: true };
    const tools = { call: async () => ({ state: "done", result }) } as unknown as Tools;
    const call = { conversationId: "c", runId: "r", callId: "1", name: "shell", args: {} };

    const answered = await runCall(call, { tools, approvals: {} as never }, new AbortController().signal);

    expect(answered.state).toBe("unknown");
  });
});

describe("FR-EXEC-16 a stop while Mini Brain looks at the command", () => {
  it("tells core which call to end", async () => {
    const stopped: unknown[] = [];
    const tools = {
      call: () => new Promise(() => {}),
      stopLook: async (call: { callId: string }) => void stopped.push(call.callId),
    } as unknown as Tools;
    const call = { conversationId: "c", runId: "r", callId: "1", name: "shell", args: {} };
    const stop = new AbortController();

    const answered = runCall(call, { tools, approvals: {} as never }, stop.signal);
    stop.abort();

    expect((await answered).state).toBe("unknown");
    expect(stopped).toEqual(["1"]);
  });
});

describe("14d a call the loop has not reached does not read as running", () => {
  it("names the first one without a result running and the ones behind it queued", () => {
    const calls = callsOf([use("1"), use("2"), use("3"), use("4"), result("1", "ok")]);

    expect(calls.map((c) => c.state)).toEqual(["done", "open", "queued", "queued"]);
  });
});
