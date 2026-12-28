/** A chat store over the fake core with one local model and tools, for the tool loop's tests. */
import { expect } from "vitest";
import { fakeCore } from "../../../core/chat/fake-core";
import { modelChoices } from "../../../core/chat/models";
import type { Dialect } from "../../../core/providers/connections/types";
import { runsHere } from "../../../core/providers/connections/test-helpers";
import { storedConnection } from "../../../core/providers/connections/stored";
import type { ToolGroup } from "../../../core/tools/commands";
import { createChats } from "./chat-store";
import { threadView } from "./thread-view";

const summary = {
  id: "conn-1",
  name: "Ollama",
  dialect: "openai_compat" as const,
  baseUrl: "http://localhost:11434/v1",
  presetId: "ollama",
  dataRoute: "on_device" as const,
  status: "ready" as const,
  hasSecret: false,
  secretHint: null,
};
const routeOf = (dialect: Dialect) =>
  modelChoices([storedConnection({ ...summary, dialect }, [])], { "conn-1": runsHere("llama3") })[0].route;

export const group = (toolKey: string, name: string, enabled = true): ToolGroup => ({
  toolKey,
  enabled,
  schemaTokens: 10,
  functions: [
    { name, description: name, parameters: { type: "object" }, toolKey, policy: "ask_every", changes: false },
  ],
});
export const read = (id: string, path = "a.txt"): [string, string, string] => [id, "fs_read", JSON.stringify({ path })];
const STOP_LATER = 1000;

export function setup(dialect: Dialect = "openai_compat") {
  const route = routeOf(dialect);
  const fake = fakeCore();
  fake.tools.list = { tools: [group("builtin:fs", "fs_read")], toolSchemaTokens: 10 };
  const chats = createChats(fake.core);
  const thread = () => chats.store.get().threads["chat-1"];
  const view = () => threadView(thread().rows, thread().live);
  const send = (text = "q") => chats.send({ chatId: thread() ? "chat-1" : null, text, route }, () => {});
  const bodies = () => fake.named("provider_request").map((a) => JSON.parse(a.request.body));
  const stored = () =>
    fake.messages["chat-1"].map((m) => ({ role: m.role, origin: m.origin, blocks: JSON.parse(m.contentJson) }));
  const results = () => stored().flatMap((m) => (m.role === "tool" ? [m.blocks[0].content[0].text] : []));
  const stop = () => chats.stop("chat-1", Date.now() + STOP_LATER);
  return { fake, chats, route, thread, view, send, bodies, stored, results, stop };
}

/** Every call of a request body is followed by its result, or a provider refuses the chat. */
export function expectSendable(messages: { role: string; tool_calls?: { id: string }[]; tool_call_id?: string }[]) {
  const asked = messages.flatMap((m) => m.tool_calls?.map((c) => c.id) ?? []);
  const answered = messages.flatMap((m) => (m.tool_call_id ? [m.tool_call_id] : []));
  expect(answered).toEqual(asked);
}
