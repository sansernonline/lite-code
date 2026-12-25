/** Test stand-in for the Rust core: a tiny in-memory database and a provider that streams what it is told. */
import type { TauriCore } from "../providers/connections/tauri-client";
import type { StoredMessage } from "./history";

export interface FakeProvider {
  status: number;
  /** Text pieces of one OpenAI-style stream. */
  pieces: string[];
  /** `false`: the stream stops without saying it finished. */
  isFinished: boolean;
  /** `true`: the pieces arrive and the call then stays open until cancelled. */
  isHeld: boolean;
  /** `true`: the model list never arrives, as while a connection is being tested. */
  isListHeld: boolean;
  finishReason: string;
  models: string[];
}

/** The arguments of each command, as the Rust signatures name them; an unknown name is refused. */
export const COMMAND_ARGS: Record<string, string[]> = {
  connection_list: [],
  connection_add: ["name", "dialect", "baseUrl", "presetId"],
  connection_set_secret: ["connectionId", "secret"],
  connection_confirm: ["connectionId", "status"],
  connection_remove: ["connectionId"],
  provider_request: ["request", "onEvent"],
  provider_cancel: ["requestId"],
  provider_ack: ["requestId", "bytes"],
  conversation_list: [],
  conversation_create: ["title"],
  message_list: ["conversationId"],
  turn_begin: ["conversationId", "contentJson"],
  message_save: ["turnId", "contentJson", "status", "modelLabel"],
  usage_record_add: ["record"],
  usage_record_list: ["limit"],
  usage_cost_by_model: ["conversationId"],
  turn_trace_save: ["turnId", "trace"],
  turn_trace_list: ["conversationId"],
  params_load: ["conversationId"],
  params_save: ["conversationId", "paramsJson"],
  data_export_all: [],
  data_import_archive: ["mode"],
  emergency_stop: [],
};

const sse = (data: unknown) => `data: ${typeof data === "string" ? data : JSON.stringify(data)}\n\n`;

export function fakeCore() {
  const calls: [string, Record<string, unknown>][] = [];
  const provider: FakeProvider = {
    status: 200,
    pieces: ["สวัส", "ดีครับ"],
    isFinished: true,
    isHeld: false,
    isListHeld: false,
    finishReason: "stop",
    models: ["llama3"],
  };
  const connections: Record<string, unknown>[] = [];
  const conversations: { id: string; title: string; updatedAt: number }[] = [];
  const messages: Record<string, StoredMessage[]> = {};
  const turns: Record<string, { conversationId: string; status: string; errorCode: string | null }> = {};
  type Args = Record<string, any>;
  /** A code to fail with, or a function deciding from the arguments. */
  const fail: Record<string, string | ((args: Args) => string | undefined)> = {};

  const row = (id: string, role: string, contentJson: string, status: string, modelLabel: string | null) =>
    ({
      id,
      role,
      origin: role === "user" ? "user" : "model",
      contentJson,
      status,
      modelLabel,
      createdAt: 0,
      turnStatus: null,
      errorCode: null,
      usage: null,
    }) as StoredMessage;

  const withOutcome = (message: StoredMessage) => {
    const turn = message.role === "assistant" ? turns[message.id.slice("a-".length)] : undefined;
    return turn
      ? { ...message, turnStatus: turn.status as StoredMessage["turnStatus"], errorCode: turn.errorCode }
      : message;
  };

  const handlers: Record<string, (args: Args) => unknown> = {
    connection_list: () => connections,
    connection_add: (a) => {
      const id = `conn-${connections.length + 1}`;
      connections.push({ id, ...a, dataRoute: "on_device", status: "ready", hasSecret: false, secretHint: null });
      return { connection: { id } };
    },
    connection_set_secret: (a) => ({ hasSecret: true, secretHint: `…${String(a.secret).slice(-4)}` }),
    connection_confirm: () => null,
    connection_remove: (a) =>
      void connections.splice(
        connections.findIndex((c) => c.id === a.connectionId),
        1,
      ),
    conversation_list: () => [...conversations].reverse(),
    conversation_create: (a) => {
      const id = `chat-${conversations.length + 1}`;
      conversations.push({ id, title: a.title, updatedAt: 0 });
      messages[id] = [];
      return id;
    },
    message_list: (a) => structuredClone((messages[a.conversationId] ?? []).map(withOutcome)),
    turn_begin: (a) => {
      const turnId = `turn-${Object.keys(turns).length + 1}`;
      turns[turnId] = { conversationId: a.conversationId, status: "running", errorCode: null };
      messages[a.conversationId].push(row(`q-${turnId}`, "user", a.contentJson, "complete", null));
      return { turnId, messageId: `q-${turnId}` };
    },
    message_save: (a) => {
      const turn = turns[a.turnId];
      if (!turn) throw "invalid_record";
      const thread = messages[turn.conversationId];
      const answer = row(`a-${a.turnId}`, "assistant", a.contentJson, a.status, a.modelLabel);
      const at = thread.findIndex((m) => m.id === answer.id);
      if (at < 0 && turn.status !== "running") throw "invalid_record";
      if (at >= 0 && thread[at].status !== "streaming") throw "append_only";
      if (at < 0) thread.push(answer);
      else thread[at] = answer;
      if (a.status !== "streaming" && turn.status === "running")
        turn.status = a.status === "complete" ? "done" : "error";
    },
    turn_trace_save: (a) => void Object.assign(turns[a.turnId], a.trace),
  };

  const cancels = new Map<string, () => void>();
  function stream({ request, onEvent }: Args) {
    const send = (message: unknown) => onEvent.onmessage(message);
    const hold = () => void cancels.set(request.requestId, () => send({ type: "error", kind: "cancelled" }));
    if (request.method === "GET") {
      if (provider.isListHeld) return hold();
      send({ type: "status", status: provider.status });
      send(new TextEncoder().encode(JSON.stringify({ data: provider.models.map((id) => ({ id })) })).buffer);
      return send({ type: "end" });
    }
    send({ type: "status", status: provider.status });
    const chunks = provider.pieces.map((content) => sse({ choices: [{ delta: { content } }] }));
    if (provider.isFinished && !provider.isHeld)
      chunks.push(sse({ choices: [{ delta: {}, finish_reason: provider.finishReason }] }), sse("[DONE]"));
    for (const chunk of chunks) send(new TextEncoder().encode(chunk).buffer);
    if (provider.isHeld) return hold();
    send({ type: "end" });
  }

  const core: TauriCore = {
    invoke: async (command, args = {}) => {
      calls.push([command, args]);
      const unknown = Object.keys(args).filter((name) => !COMMAND_ARGS[command]?.includes(name));
      if (!COMMAND_ARGS[command] || unknown.length) throw new Error(`${command}: unknown ${unknown.join(", ")}`);
      const failure = fail[command];
      const code = typeof failure === "function" ? failure(args as Args) : failure;
      if (code) throw code;
      if (command === "provider_request") return stream(args);
      if (command === "provider_cancel") return cancels.get((args as Args).requestId)?.();
      return handlers[command]?.(args as Args) ?? null;
    },
    Channel: class {
      onmessage = (_message: unknown) => {};
    },
  };
  const named = (command: string) => calls.filter(([name]) => name === command).map(([, args]) => args as Args);
  return { core, calls, named, provider, connections, conversations, messages, fail };
}
