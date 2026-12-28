/** Test stand-in for the Rust core: a tiny in-memory database and a provider that streams what it is told. */
import type { TauriCore } from "../providers/connections/tauri-client";
import type { GrantView, PendingRequest, Rule, ToolCall, ToolList, ToolOutcome } from "../tools/commands";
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
  /** Of `models`, those the runtime sends to a server. */
  remote: string[];
  /** And those it does not say anything about. */
  unplaced: string[];
  /** The core's own refusal of a chat request, by the number of the request; "" lets it go. */
  refusals: string[];
  /** The chat's workspace takes only models of this machine. */
  isLocalOnly: boolean;
  /** One entry per request, used before `pieces`. */
  script: FakeRound[];
}

export interface FakeRound {
  pieces?: string[];
  /** `[id, name, arguments as sent]` */
  calls?: [string, string, string][];
  status?: number;
  finishReason?: string;
  /** Anthropic only. */
  stopReason?: string;
  /** A whole response body, such as an error's. */
  body?: string;
}

export interface FakeTools {
  /** `null`: no tool is offered. */
  list: ToolList | null;
  call: (call: ToolCall) => ToolOutcome | Promise<ToolOutcome>;
  pending: PendingRequest[];
  /** What `pending_decide` refuses with, when set. */
  decideRefusal: string;
  rules: Rule[];
  grants: GrantView[];
}

/** The arguments of each command, as the Rust signatures name them; an unknown name is refused. */
export const COMMAND_ARGS: Record<string, string[]> = {
  connection_list: [],
  connection_add: ["name", "dialect", "baseUrl", "presetId"],
  connection_set_secret: ["connectionId", "secret"],
  connection_confirm: ["connectionId", "status"],
  connection_remove: ["connectionId"],
  provider_request: ["request", "turnId", "place", "onEvent"],
  model_places: ["connectionId", "models"],
  chat_is_local_only: ["conversationId"],
  provider_cancel: ["requestId"],
  provider_ack: ["requestId", "bytes"],
  conversation_list: [],
  conversation_create: ["title"],
  message_list: ["conversationId"],
  turn_begin: ["conversationId", "contentJson"],
  message_save: ["turnId", "contentJson", "status", "modelLabel"],
  brain_config_get: ["conversationId"],
  brain_config_set: ["change"],
  brain_thread_set: ["conversationId", "enabled"],
  brain_run: ["turnId", "directSend"],
  brain_decision_get: ["turnId"],
  brain_cancel: ["turnId"],
  brain_status: [],
  brain_models: ["models"],
  tool_message_save: ["turnId", "contentJson", "origin"],
  tool_list: ["conversationId"],
  tool_call: ["call"],
  thread_tool_set: ["conversationId", "toolKey", "enabled"],
  tool_policy_set: ["toolKey", "policy"],
  pending_list: [],
  pending_decide: ["pendingId", "decision", "scope"],
  policy_rule_list: [],
  policy_rule_upsert: ["rule"],
  policy_rule_delete: ["rule"],
  grant_list: ["workspaceId", "conversationId"],
  grant_create: ["workspaceId", "level", "expiry", "conversationId", "localOnly"],
  grant_update: ["grantId", "level", "expiry", "conversationId", "localOnly"],
  grant_revoke: ["grantId"],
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
  sandbox_setup_info: [],
  sandbox_setup: [],
};

const sse = (data: unknown) => `data: ${typeof data === "string" ? data : JSON.stringify(data)}\n\n`;

/** One Anthropic stream. A `stopReason` of `""` leaves it unfinished. */
function anthropicChunks({ pieces = [], calls = [], stopReason }: FakeRound = {}) {
  const block = (index: number, content_block: object, delta: object) => [
    sse({ type: "content_block_start", index, content_block }),
    sse({ type: "content_block_delta", index, delta }),
    sse({ type: "content_block_stop", index }),
  ];
  const chunks = [sse({ type: "message_start", message: { usage: { input_tokens: 1 } } })];
  for (const text of pieces) chunks.push(...block(0, { type: "text" }, { type: "text_delta", text }));
  calls.forEach(([id, name, args], i) =>
    chunks.push(...block(i + 1, { type: "tool_use", id, name }, { type: "input_json_delta", partial_json: args })),
  );
  const reason = stopReason ?? (calls.length ? "tool_use" : "end_turn");
  if (reason)
    chunks.push(sse({ type: "message_delta", delta: { stop_reason: reason } }), sse({ type: "message_stop" }));
  return chunks;
}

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
    remote: [],
    unplaced: [],
    refusals: [],
    isLocalOnly: false,
    script: [],
  };
  const tools: FakeTools = {
    list: null,
    call: () => ({ state: "done", result: { origin: "tool_result", content: "ok", truncated: false } }),
    pending: [],
    decideRefusal: "",
    rules: [],
    grants: [],
  };
  /** What `brain_run` and `brain_config_get` answer; `null` as a core without Mini Brain. */
  const brain: { outcome: unknown; config: unknown } = { outcome: null, config: null };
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

  const turnOf = new Map<StoredMessage, string>();
  const withOutcome = (message: StoredMessage) => {
    const turn = turns[turnOf.get(message) ?? ""];
    return turn
      ? { ...message, turnStatus: turn.status as StoredMessage["turnStatus"], errorCode: turn.errorCode }
      : message;
  };
  /** As the core finds it: the turn's messages are those between its question and the next one. */
  function endOf(turnId: string) {
    const turn = turns[turnId];
    if (!turn) throw "invalid_record";
    const thread = messages[turn.conversationId];
    let at = thread.findIndex((m) => m.id === `q-${turnId}`);
    while (thread[at + 1] && thread[at + 1].role !== "user") at++;
    return { turn, thread, at, last: thread[at] };
  }

  const handlers: Record<string, (args: Args) => unknown> = {
    connection_list: () => connections,
    connection_add: (a) => {
      const id = `conn-${connections.length + 1}`;
      connections.push({ id, ...a, dataRoute: "on_device", status: "ready", hasSecret: false, secretHint: null });
      return { connection: { id } };
    },
    connection_set_secret: (a) => ({ hasSecret: true, secretHint: `…${String(a.secret).slice(-4)}` }),
    connection_confirm: () => null,
    model_places: (a) =>
      a.models.map((id: string) =>
        provider.remote.includes(id) ? "elsewhere" : provider.unplaced.includes(id) ? "unknown" : "here",
      ),
    chat_is_local_only: () => provider.isLocalOnly,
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
      const { turn, thread, at, last } = endOf(a.turnId);
      if (last.role === "user" && turn.status !== "running") throw "invalid_record";
      if (last.role === "assistant" && last.status !== "streaming") throw "append_only";
      const id = last.role === "assistant" ? last.id : `a-${a.turnId}${last.role === "user" ? "" : `-${at}`}`;
      const answer = row(id, "assistant", a.contentJson, a.status, a.modelLabel);
      turnOf.set(answer, a.turnId);
      if (last.role === "assistant") thread[at] = answer;
      else thread.splice(at + 1, 0, answer);
      const hasCalls = a.contentJson.includes('"tool_use"');
      if (a.status !== "streaming" && !hasCalls && turn.status === "running")
        turn.status = a.status === "complete" ? "done" : "error";
    },
    tool_message_save: (a) => {
      const { thread, at, last } = endOf(a.turnId);
      if (last.role === "user" || last.status === "streaming") throw "invalid_record";
      const result = { ...row(`t-${a.turnId}-${at}`, "tool", a.contentJson, "complete", null), origin: a.origin };
      turnOf.set(result, a.turnId);
      thread.splice(at + 1, 0, result);
    },
    brain_run: () => brain.outcome,
    brain_config_get: () => brain.config,
    tool_list: () => tools.list,
    tool_call: (a) => tools.call(a.call),
    thread_tool_set: (a) => {
      const group = tools.list?.tools.find((g) => g.toolKey === a.toolKey);
      if (group) group.enabled = a.enabled;
      return { toolSchemaTokens: 0 };
    },
    pending_list: () => structuredClone(tools.pending),
    pending_decide: (a) => {
      if (tools.decideRefusal) throw tools.decideRefusal;
      const request = tools.pending.find((p) => p.pendingId === a.pendingId);
      if (!request) throw "คำขอนี้ตัดสินไปแล้ว";
      tools.pending.splice(tools.pending.indexOf(request), 1);
      const outcome: ToolOutcome =
        a.decision === "reject"
          ? { state: "denied", message: "ผู้ใช้ไม่อนุญาตคำขอนี้" }
          : { state: "done", result: { origin: "tool_result", content: "approved run", truncated: false } };
      return { pendingId: a.pendingId, callId: request.callId, outcome };
    },
    turn_trace_save: (a) => void Object.assign(turns[a.turnId], a.trace),
    policy_rule_list: () => structuredClone(tools.rules),
    policy_rule_upsert: (a) => void tools.rules.push(a.rule),
    policy_rule_delete: (a) => void (tools.rules = tools.rules.filter((r) => r.value !== a.rule.value)),
    grant_list: () => structuredClone(tools.grants),
    grant_create: (a) => {
      const grant = { id: `g${tools.grants.length + 1}`, level: a.level, status: "active" };
      tools.grants.push(grant as GrantView);
      return grant;
    },
    grant_update: (a) =>
      Object.assign(
        tools.grants.find((g) => g.id === a.grantId)!,
        { level: a.level },
      ),
    grant_revoke: (a) =>
      !!Object.assign(
        tools.grants.find((g) => g.id === a.grantId)!,
        { status: "revoked" },
      ),
    // As the core: what waits is cancelled, and can no longer be decided.
    emergency_stop: () => {
      for (const { pendingId } of tools.pending.splice(0))
        emit("pending:resolved", { pendingId, resolution: "cancelled" });
    },
  };

  const listeners: Record<string, ((event: { payload: unknown }) => void)[]> = {};
  const emit = (event: string, payload: unknown) => listeners[event]?.forEach((handler) => handler({ payload }));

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
    const kind = provider.refusals.shift();
    if (kind) return send({ type: "error", kind });
    const round = provider.script.shift();
    send({ type: "status", status: round?.status ?? provider.status });
    if (round?.body) {
      send(new TextEncoder().encode(round.body).buffer);
      return send({ type: "end" });
    }
    if (request.path.endsWith("/messages")) {
      for (const chunk of anthropicChunks(round)) send(new TextEncoder().encode(chunk).buffer);
      return send({ type: "end" });
    }
    const chunks = (round?.pieces ?? (round ? [] : provider.pieces)).map((content) =>
      sse({ choices: [{ delta: { content } }] }),
    );
    round?.calls?.forEach(([id, name, args], index) => {
      // The arguments arrive in two pieces, as providers send them.
      const half = Math.ceil(args.length / 2);
      const piece = (call: object) => sse({ choices: [{ delta: { tool_calls: [{ index, ...call }] } }] });
      chunks.push(piece({ id, function: { name, arguments: args.slice(0, half) } }));
      chunks.push(piece({ function: { arguments: args.slice(half) } }));
    });
    const finish = round?.finishReason ?? (round?.calls ? "tool_calls" : provider.finishReason);
    if (provider.isFinished && !provider.isHeld)
      chunks.push(sse({ choices: [{ delta: {}, finish_reason: finish }] }), sse("[DONE]"));
    for (const chunk of chunks) send(new TextEncoder().encode(chunk).buffer);
    if (provider.isHeld) return hold();
    send({ type: "end" });
  }

  const core: TauriCore = {
    listen: async (event, handler) => void (listeners[event] ??= []).push(handler),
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
  return { core, calls, named, brain, provider, connections, conversations, messages, fail, tools, emit };
}
