/** Test stand-in for the Rust core: a tiny in-memory database and a provider that streams what it is told. */
import { fakeQueue } from "./fake-queue";
import type { EvalRun } from "../eval/evals";
import type { LocalAnswer } from "../brain/brain";
import { tokensIn } from "../context/compaction/plan";
import type { TauriCore } from "../providers/connections/tauri-client";
import type { GrantView, PendingRequest, Rule, ToolCall, ToolList, ToolOutcome } from "../tools/commands";
import type { Compaction } from "../context/compaction/plan";
import type { MemoryItem, TurnMemory } from "../memory/memory";
import type { ContextItem } from "../schema/context-item";
import { CLOSEST_NO_ROOM } from "../context/select/select";
import { textOf, type PlanDoc, type StoredMessage } from "./history";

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
  /** Tokens each takes; one left out does not say. */
  windows: Record<string, number>;
  /** The `pricing` each has in the list; one left out has none. */
  prices: Record<string, unknown>;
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
  /** Tokens the provider says the request had; left out, it does not count them. */
  tokensIn?: number;
  /** Anthropic only. */
  stopReason?: string;
  /** A whole response body, such as an error's. */
  body?: string;
}

/** What the file box hands to core next. */
export interface FakeFile {
  name: string;
  /** Of a text file. */
  text?: string;
  /** Of an image: its bytes as base64. */
  data?: string;
  /** Core refuses it with this code. */
  refused?: string;
  /** Its folder is local-only: core gives it to no model elsewhere. */
  isLocalOnly?: boolean;
  /** Reading it does not end. */
  isHeld?: boolean;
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
  attachment_add: ["conversationId", "takesImages"],
  attachment_remove: ["attachmentId"],
  attachment_content: ["wanted"],
  attachment_held_back: ["conversationId", "attachmentIds", "models"],
  connection_list: [],
  connection_add: ["name", "dialect", "baseUrl", "presetId"],
  connection_set_secret: ["connectionId", "secret"],
  connection_confirm: ["connectionId", "status"],
  connection_remove: ["connectionId"],
  provider_request: ["request", "turnId", "conversationId", "place", "onEvent"],
  model_places: ["connectionId", "models"],
  model_price_set: ["connectionId", "model", "price"],
  chat_is_local_only: ["conversationId"],
  provider_cancel: ["requestId"],
  provider_ack: ["requestId", "bytes"],
  conversation_list: [],
  conversation_create: ["title"],
  message_list: ["conversationId"],
  turn_begin: ["conversationId", "contentJson"],
  message_regenerate: ["conversationId", "messageId"],
  message_branch_switch: ["conversationId", "messageId"],
  context_items_save: ["turnId", "items"],
  context_items_get: ["turnId"],
  context_item_restore: ["conversationId", "itemRef"],
  compaction_list: ["conversationId"],
  compaction_save: ["turnId", "compaction"],
  compaction_use: ["turnId", "compactionId"],
  compaction_save_by_user: ["conversationId", "compaction"],
  compaction_revert: ["compactionId"],
  message_save: ["turnId", "contentJson", "status", "modelLabel"],
  brain_config_get: ["conversationId"],
  brain_config_set: ["change"],
  brain_thread_set: ["conversationId", "enabled"],
  eval_run_begin: ["run"],
  eval_question_begin: ["question"],
  eval_case_save: ["runId", "case"],
  eval_run_end: ["runId"],
  eval_run_latest: ["suite"],
  brain_run: ["turnId", "directSend"],
  brain_rewrite: ["turnId"],
  brain_answer_here: ["turnId", "large"],
  brain_context: ["turnId", "offer"],
  brain_rewrite_decide: ["turnId", "editedText", "decision"],
  brain_rewrite_auto_set: ["conversationId", "isAuto"],
  brain_decision_get: ["turnId"],
  brain_cancel: ["turnId"],
  brain_status: [],
  brain_stats_get: [],
  brain_models: ["models"],
  tool_message_save: ["turnId", "contentJson", "origin"],
  plan_get: ["conversationId"],
  plan_begin: ["conversationId", "contentJson"],
  plan_revise: ["conversationId", "planDocId", "commentIds", "contentJson"],
  plan_save: ["planDocId"],
  plan_approve: ["conversationId", "planDocId", "contentJson"],
  plan_comment_add: ["planDocId", "quote", "text"],
  plan_comment_delete: ["commentId"],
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
  memory_list: ["conversationId"],
  memory_create: ["conversationId", "item"],
  memory_update: ["id", "revision", "category", "text"],
  memory_delete: ["id"],
  memory_clear_project: ["conversationId"],
  memory_import: ["conversationId"],
  memory_text_open: ["conversationId"],
  memory_text_read: [],
  memory_text_close: [],
  memory_for_turn: ["turnId", "isTyped"],
  memory_write: ["turnId"],
  emergency_stop: [],
  queue_list: ["conversationId"],
  queue_counts: [],
  queue_add: ["item"],
  queue_update: ["itemId", "text", "expectedRevision"],
  queue_reorder: ["conversationId", "itemIds"],
  queue_remove: ["itemId"],
  queue_pause: ["conversationId", "reason"],
  queue_resume: ["conversationId"],
  queue_send: ["itemId"],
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
    windows: {},
    prices: {},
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
  const brain: {
    outcome: unknown;
    config: unknown;
    proposal: unknown;
    answer: LocalAnswer | null;
    context: string[] | null;
  } = {
    answer: null,
    context: null,
    outcome: null,
    config: null,
    proposal: null,
  };
  /** One chat's own items are `session`; every chat sees the others. `edited`: what an outside edit brought. */
  const memory: {
    items: (MemoryItem & { conversationId?: string })[];
    imported: { added: number; skipped: number } | null;
    edited: { changed: number; refused: number } | null;
    refusal: TurnMemory["refusal"];
    isMarkLost: boolean;
  } = { items: [], imported: null, edited: null, refusal: null, isMarkLost: false };
  const connections: Record<string, unknown>[] = [];
  const conversations: { id: string; title: string; updatedAt: number }[] = [];
  const messages: Record<string, StoredMessage[]> = {};
  const turns: Record<string, { conversationId: string; status: string; errorCode: string | null }> = {};
  const plans: (PlanDoc & { conversationId: string })[] = [];
  type Args = Record<string, any>;
  /** A code to fail with, or a function deciding from the arguments. */
  const fail: Record<string, string | ((args: Args) => string | undefined)> = {};
  const evals: EvalRun[] = [];
  const picks: FakeFile[] = [];
  const attachments: Record<string, FakeFile> = {};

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

  /** By question: the one its turn follows, the first of its group, and how late it was chosen. */
  const places: Record<string, { after: string | null; first: string; chosen: number }> = {};
  let choices = 0;
  const compactions: (Compaction & { conversationId: string; isReverted?: boolean })[] = [];
  /** By turn. */
  const contextItems: Record<string, (ContextItem & { isRestored?: boolean })[]> = {};
  const itemsOfChat = (chat: string) =>
    Object.keys(contextItems).flatMap((id) => (turns[id].conversationId === chat ? contextItems[id] : []));
  const nameOf = (id: string | null, rows: StoredMessage[]) => {
    const question = rows.find((m) => m.id === id);
    return question ? textOf(question).slice(0, 80) : "";
  };
  function closestCutOf(items: ContextItem[] = [], rows: StoredMessage[]) {
    const refId = items.find((i) => i.exclusionReason === CLOSEST_NO_ROOM)?.refId;
    return refId ? { closestCut: { itemRef: refId, name: nameOf(refId, rows) } } : {};
  }
  /** As the core: the questions the chat goes through, and the branches of each. */
  function pathOf(chat: string) {
    const all = messages[chat] ?? [];
    const questions = all.filter((m) => m.role === "user").map((m) => m.id);
    const hasAnswer = (id: string) => {
      const answer = all[all.findIndex((m) => m.id === id) + 1];
      const isRunning = turns[id.slice(2)]?.status === "running";
      return isRunning || (answer?.role === "assistant" && /"type":"(text|tool_use)"/.test(answer.contentJson));
    };
    const membersOf = (id: string) => {
      const { first } = places[id] ?? { first: id };
      return questions.filter((q) => (places[q]?.first ?? q) === first && (q === first || hasAnswer(q)));
    };
    const shown = new Set<string>();
    for (const id of questions) {
      const { after } = places[id] ?? { after: null };
      const chosen = [...membersOf(id)].sort((a, b) => (places[a]?.chosen ?? 0) - (places[b]?.chosen ?? 0)).at(-1);
      if (chosen === id && (after === null || shown.has(after))) shown.add(id);
    }
    return { shown, membersOf };
  }
  const isBusy = (chat: string) =>
    Object.values(turns).some((turn) => turn.conversationId === chat && turn.status === "running");
  function visible(chat: string) {
    const { shown, membersOf } = pathOf(chat);
    let isShown = true;
    return (messages[chat] ?? []).filter((m) => {
      if (m.role === "user") isShown = shown.has(m.id);
      const members = m.role === "user" ? membersOf(m.id) : [];
      const at = members.indexOf(m.id);
      m.branch =
        members.length > 1
          ? {
              index: at + 1,
              count: members.length,
              previousId: members[at - 1] ?? null,
              nextId: members[at + 1] ?? null,
            }
          : null;
      return isShown;
    });
  }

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

  /** As the core: an approval whose turn ended with nothing started nothing. */
  function planState(plan: (typeof plans)[number]): PlanDoc {
    const { conversationId, ...doc } = plan;
    const { shown } = pathOf(conversationId);
    const withBody = plans.filter((p) => shown.has(p.questionId) && p.bodyMd);
    const run = turns[plan.runQuestionId?.slice(2) ?? ""];
    const thread = messages[conversationId];
    const first = thread[thread.findIndex((m) => m.id === plan.runQuestionId) + 1];
    const hasBegun = /"type":"(text|tool_use)"/.test(first?.role === "assistant" ? first.contentJson : "");
    const status = run && run.status !== "running" && !hasBegun ? "draft" : plan.status;
    return { ...doc, status, isLatest: withBody.at(-1) === plan };
  }
  const plansOf = (chat: string) => plans.filter((p) => p.conversationId === chat);
  function openPlan(id: string, chat?: string) {
    const plan = plans.find((p) => p.id === id && (!chat || p.conversationId === chat));
    const state = plan && planState(plan);
    if (!plan || !state?.isLatest || state.status !== "draft") throw "invalid_record";
    return plan;
  }
  function beginPlan(a: Args) {
    const latest = plansOf(a.conversationId)
      .map(planState)
      .find((p) => p.isLatest);
    const started = handlers.turn_begin(a) as { turnId: string; messageId: string };
    plans.push({
      id: `plan-${plans.length + 1}`,
      conversationId: a.conversationId,
      questionId: started.messageId,
      runQuestionId: null,
      rev: latest?.status === "draft" ? latest.rev + 1 : 1,
      status: "draft",
      isLatest: false,
      bodyMd: "",
      createdAt: 0,
      comments: [],
    });
    return started;
  }

  const memoriesOf = (chat: string | null) =>
    memory.items.filter((m) => m.tier !== "session" || m.conversationId === chat);
  const queued = fakeQueue({
    titleOf: (chat) => conversations.find((c) => c.id === chat)?.title,
    turnsOf: (chat) => Object.values(turns).filter((t) => t.conversationId === chat),
    statusOf: (turnId) => turns[turnId]?.status,
    begin: ({ conversationId, contentJson, mode }) => {
      const begin = handlers[mode === "agent" ? "plan_begin" : "turn_begin"];
      return begin({ conversationId, contentJson }) as { turnId: string; messageId: string };
    },
  });
  const handlers: Record<string, (args: Args) => unknown> = {
    memory_list: (a) => structuredClone(memoriesOf(a.conversationId)),
    memory_create: (a) => {
      const id = `m${memory.items.length + 1}`;
      const item = { ...a.item, id, author: "user", lastUsedAt: null, revision: 1, conversationId: a.conversationId };
      memory.items.push(item);
      return structuredClone(item);
    },
    memory_update: ({ id, revision, category, text }) => {
      const item = memory.items.find((m) => m.id === id);
      if (item?.revision !== revision) throw "memory_conflict";
      return structuredClone(Object.assign(item!, { category, text, author: "user", revision: revision + 1 }));
    },
    memory_delete: (a) => void (memory.items = memory.items.filter((m) => m.id !== a.id)),
    memory_clear_project: () => void (memory.items = memory.items.filter((m) => m.tier !== "project")),
    memory_import: () => memory.imported,
    memory_text_read: () => memory.edited,
    memory_for_turn: (a) => ({
      items: structuredClone(memoriesOf(turns[a.turnId].conversationId)),
      refusal: memory.refusal,
      isMarkLost: memory.isMarkLost,
    }),
    plan_get: (a) => {
      const { shown } = pathOf(a.conversationId);
      return structuredClone(
        plansOf(a.conversationId)
          .filter((p) => shown.has(p.questionId))
          .map(planState),
      );
    },
    plan_begin: beginPlan,
    plan_revise: (a) => {
      const { comments } = openPlan(a.planDocId, a.conversationId);
      const sent = comments.filter((c) => a.commentIds.includes(c.id));
      if (!sent.length || sent.length !== a.commentIds.length) throw "invalid_record";
      const started = beginPlan(a);
      for (const comment of sent) comment.sentAt = 1;
      return started;
    },
    plan_save: (a) => {
      const plan = plans.find((p) => p.id === a.planDocId)!;
      const { turn, last } = endOf(plan.questionId.slice(2));
      const isWhole = turn.status === "done" && !turn.errorCode && last.status === "complete";
      if (!isWhole || plan.bodyMd || plansOf(plan.conversationId).at(-1) !== plan) throw "invalid_record";
      const earlier = plansOf(plan.conversationId).filter((p) => planState(p).status === "draft" && p !== plan);
      plan.bodyMd = JSON.parse(last.contentJson)
        .map((b: { text?: string }) => b.text ?? "")
        .join("");
      for (const old of earlier) {
        plan.comments.push(...old.comments.filter((c) => c.sentAt === null));
        old.comments = old.comments.filter((c) => c.sentAt !== null);
      }
    },
    plan_approve: (a) => {
      const plan = openPlan(a.planDocId, a.conversationId);
      if (plan.comments.length) throw "invalid_record";
      const started = handlers.turn_begin(a) as { turnId: string; messageId: string };
      Object.assign(plan, { status: "approved", runQuestionId: started.messageId });
      return started;
    },
    plan_comment_add: (a) => {
      const comment = { id: crypto.randomUUID(), quote: a.quote, text: a.text, sentAt: null };
      openPlan(a.planDocId).comments.push(comment);
      return comment;
    },
    plan_comment_delete: (a) => {
      const plan = plans.find((p) => p.comments.some((c) => c.id === a.commentId));
      if (!plan) return;
      const { comments } = openPlan(plan.id);
      plan.comments = comments.filter((c) => c.id !== a.commentId);
    },
    usage_record_list: () => [],
    connection_list: () => connections,
    connection_add: (a) => {
      const id = `conn-${connections.length + 1}`;
      connections.push({ id, ...a, dataRoute: "on_device", status: "ready", hasSecret: false, secretHint: null });
      return { connection: { id } };
    },
    connection_set_secret: (a) => ({ hasSecret: true, secretHint: `…${String(a.secret).slice(-4)}` }),
    connection_confirm: () => null,
    model_price_set: ({ connectionId, model, price }) => {
      const connection = connections.find((c) => c.id === connectionId)!;
      const others = ((connection.modelPrices ?? []) as { model: string }[]).filter((p) => p.model !== model);
      connection.modelPrices = price ? [...others, { model, ...price }] : others;
    },
    model_places: (a) =>
      a.models.map((id: string) =>
        provider.remote.includes(id) ? "elsewhere" : provider.unplaced.includes(id) ? "unknown" : "here",
      ),
    attachment_add: (a) => {
      const file = picks.shift();
      if (!file) return null;
      const { name, text, data } = file;
      const isUnseen = data !== undefined && !a.takesImages;
      const code = file.refused ?? (isUnseen ? "attachment_no_vision" : undefined);
      if (code) return { status: "refused", name, code };
      const attachmentId = `att-${Object.keys(attachments).length + 1}`;
      attachments[attachmentId] = file;
      const tokens = data === undefined ? tokensIn(text!) : 1600;
      return { status: "added", attachmentId, name, mime: data === undefined ? "text/plain" : "image/png", tokens };
    },
    attachment_remove: (a) => void delete attachments[a.attachmentId],
    attachment_held_back: ({ conversationId, attachmentIds, models }) => {
      const asked = (messages[conversationId] ?? []).map((m) => m.contentJson).join();
      const isGoing = (id: string) => attachmentIds.includes(id) || asked.includes(`"${id}"`);
      const held = Object.keys(attachments).find((id) => attachments[id].isLocalOnly && isGoing(id));
      const isAway = (m: { model: string }) => provider.remote.includes(m.model) || provider.unplaced.includes(m.model);
      return held && models.some(isAway) ? attachments[held].name : null;
    },
    attachment_content: ({ wanted }) => {
      const { text, data, isHeld } = attachments[wanted.attachmentId];
      if (isHeld) return new Promise(() => {});
      if (data !== undefined) return { text: null, data, isPartial: false, tokens: 1600 };
      const isPartial = wanted.maxTokens !== null && tokensIn(text!) > wanted.maxTokens;
      // Far simpler than core's retrieval, which its own tests cover.
      const words: string[] = wanted.question.split(" ");
      const found = text!.split("\n").filter((line) => words.some((word) => line.includes(word)));
      const sent = isPartial ? found.join("\n") : text!;
      return { text: sent, data: null, isPartial, tokens: tokensIn(sent) };
    },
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
    message_list: ({ conversationId }) => {
      const restored = itemsOfChat(conversationId).flatMap((i) => (i.isRestored ? [i.refId] : []));
      const rows = structuredClone(visible(conversationId).map(withOutcome));
      return rows.map((m) => ({
        ...m,
        ...(restored.includes(m.id) && { isRestored: true }),
        ...(contextItems[m.id.slice(2)]?.some((i) => !i.included) && { hasCut: true }),
        ...closestCutOf(contextItems[m.id.slice(2)], rows),
      }));
    },
    context_items_save: ({ turnId, items }) => {
      if (turns[turnId]?.status !== "running") throw "invalid_record";
      contextItems[turnId] = structuredClone(items);
    },
    context_items_get: ({ turnId }) => {
      const all = messages[turns[turnId].conversationId];
      const shown = (contextItems[turnId] ?? []).map((i) => {
        const name = nameOf(i.refId, all);
        const { refId: itemRef, itemType, tokens, exclusionReason: reason, isRestored = false } = i;
        return { included: i.included, item: { itemRef, itemType, name, tokens, reason, isRestored } };
      });
      const pick = (isSent: boolean) => shown.filter((i) => i.included === isSent).map((i) => i.item);
      return { sent: pick(true), dropped: pick(false) };
    },
    context_item_restore: ({ conversationId, itemRef }) => {
      const found = itemsOfChat(conversationId).filter((i) => i.refId === itemRef && !i.included);
      if (!found.length) throw "invalid_record";
      for (const item of found) item.isRestored = true;
      return { ledger: [] };
    },
    compaction_list: (a) =>
      compactions
        .filter((c) => c.conversationId === a.conversationId && !c.isReverted)
        .map(({ id, throughMessageId, messageCount, summary, isByUser = false, without = [] }) => ({
          id,
          throughMessageId,
          messageCount,
          summary,
          isByUser,
          without,
        })),
    compaction_save_by_user: ({ conversationId, compaction }) => {
      const shown = visible(conversationId);
      const at = shown.findIndex((m) => m.id === compaction.throughMessageId);
      if (at < 0 || !compaction.summary.trim()) throw "invalid_record";
      const messageCount = shown.slice(0, at + 1).filter((m) => m.role !== "tool").length;
      const id = `compaction-${compactions.length + 1}`;
      compactions.push({ id, conversationId, messageCount, ...compaction, isByUser: true });
      return id;
    },
    compaction_revert: ({ compactionId }) => {
      const kept = compactions.find((c) => c.id === compactionId && !c.isReverted);
      if (!kept) throw "invalid_record";
      kept.isReverted = true;
    },
    compaction_save: ({ turnId, compaction }) => {
      const { conversationId, status } = turns[turnId];
      const shown = visible(conversationId);
      const at = shown.findIndex((m) => m.id === compaction.throughMessageId);
      const own = shown.findIndex((m) => m.id === `q-${turnId}`);
      if (status !== "running" || at < 0 || at >= own || !compaction.summary.trim()) throw "invalid_record";
      const messageCount = shown.slice(0, at + 1).filter((m) => m.role !== "tool").length;
      const id = `compaction-${compactions.length + 1}`;
      compactions.push({ id, conversationId, messageCount, ...compaction });
      shown[own].compaction = { id, messageCount };
      return id;
    },
    compaction_use: ({ turnId, compactionId }) => {
      const { conversationId } = turns[turnId];
      const kept = compactions.find(
        (c) => c.id === compactionId && c.conversationId === conversationId && !c.isReverted,
      );
      if (!kept) throw "invalid_record";
      const question = messages[conversationId].find((m) => m.id === `q-${turnId}`)!;
      question.compaction = { id: kept.id, messageCount: kept.messageCount };
    },
    message_regenerate: (a) => {
      const question = visible(a.conversationId).find((m) => m.id === a.messageId && m.role === "user");
      const isPlans = plans.some((p) => p.questionId === a.messageId || p.runQuestionId === a.messageId);
      if (!question || isPlans || isBusy(a.conversationId)) throw "invalid_record";
      const { after, first } = places[a.messageId];
      const started = handlers.turn_begin({ ...a, contentJson: question.contentJson }) as { messageId: string };
      places[started.messageId] = { after, first, chosen: ++choices };
      return started;
    },
    message_branch_switch: (a) => {
      if (isBusy(a.conversationId) || !pathOf(a.conversationId).membersOf(a.messageId).includes(a.messageId))
        throw "invalid_record";
      places[a.messageId].chosen = ++choices;
    },
    turn_begin: (a) => {
      const turnId = `turn-${Object.keys(turns).length + 1}`;
      const after =
        visible(a.conversationId)
          .filter((m) => m.role === "user")
          .at(-1)?.id ?? null;
      places[`q-${turnId}`] = { after, first: `q-${turnId}`, chosen: 0 };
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
    brain_rewrite: () => brain.proposal,
    brain_context: () => brain.context,
    brain_decision_get: () => (brain.outcome as { decision?: unknown } | null)?.decision,
    brain_answer_here: ({ turnId }) => {
      if (!brain.answer) return null;
      const { turn, thread, at, last } = endOf(turnId);
      const contentJson = JSON.stringify([{ type: "text", text: brain.answer.text }]);
      const { confidence } = brain.answer;
      thread[at] = {
        ...row(last.id, "assistant", contentJson, "complete", "Mini Brain"),
        brainAnswer: { confidence, tokens: 64, totalMs: 180 },
      };
      turnOf.set(thread[at], turnId);
      turn.status = "done";
      return brain.answer;
    },
    brain_rewrite_decide: (a) => {
      const { rewritten } = brain.proposal as { rewritten: string };
      const sentText = a.decision === "edit" ? a.editedText : a.decision === "accept" ? rewritten : null;
      const { conversationId } = turns[a.turnId];
      messages[conversationId].find((m) => m.id === `q-${a.turnId}`)!.sentText = sentText;
    },
    brain_config_get: () => brain.config,
    tool_list: () => tools.list,
    tool_call: (a) => tools.call(a.call),
    thread_tool_set: (a) => {
      const group = tools.list?.tools.find((g) => g.toolKey === a.toolKey);
      if (group) group.enabled = a.enabled;
      return { toolSchemaTokens: 0 };
    },
    eval_run_begin: ({ run }) => {
      evals.push({ ...run, id: `run-${evals.length + 1}`, startedAt: 0, finishedAt: null, cases: [] });
      return evals.at(-1)!.id;
    },
    eval_question_begin: () => "eval-turn",
    eval_case_save: (a) => void evals.find((r) => r.id === a.runId)!.cases.push(a.case),
    eval_run_end: ({ runId }) => {
      const run = evals.find((r) => r.id === runId)!;
      if (run.cases.length === run.caseCount) run.finishedAt = 1;
    },
    eval_run_latest: ({ suite }) =>
      structuredClone(evals.filter((r) => r.suite === suite && r.cases.length).at(-1) ?? null),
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
      queued.holdAll();
      for (const { pendingId } of tools.pending.splice(0))
        emit("pending:resolved", { pendingId, resolution: "cancelled" });
    },
  };

  Object.assign(handlers, queued.handlers);

  const listeners: Record<string, ((event: { payload: unknown }) => void)[]> = {};
  const emit = (event: string, payload: unknown) => listeners[event]?.forEach((handler) => handler({ payload }));

  const cancels = new Map<string, () => void>();
  /** Ends the answers that are held, as the model would. */
  const releases: (() => void)[] = [];
  const release = () => releases.splice(0).forEach((finish) => finish());
  function stream({ request, onEvent }: Args) {
    const send = (message: unknown) => onEvent.onmessage(message);
    const hold = () => void cancels.set(request.requestId, () => send({ type: "error", kind: "cancelled" }));
    if (request.method === "GET") {
      if (provider.isListHeld) return hold();
      send({ type: "status", status: provider.status });
      send(
        new TextEncoder().encode(
          JSON.stringify({
            data: provider.models.map((id) => ({
              id,
              context_length: provider.windows[id],
              pricing: provider.prices[id],
            })),
          }),
        ).buffer,
      );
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
    if (round?.tokensIn !== undefined)
      chunks.push(sse({ choices: [], usage: { prompt_tokens: round.tokensIn, completion_tokens: 5 } }));
    if (provider.isFinished && !provider.isHeld)
      chunks.push(sse({ choices: [{ delta: {}, finish_reason: finish }] }), sse("[DONE]"));
    for (const chunk of chunks) send(new TextEncoder().encode(chunk).buffer);
    if (provider.isHeld) {
      releases.push(() => {
        const end = [sse({ choices: [{ delta: {}, finish_reason: finish }] }), sse("[DONE]")];
        for (const chunk of end) send(new TextEncoder().encode(chunk).buffer);
        send({ type: "end" });
      });
      return hold();
    }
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
  /** As an import leaves it: no turn is running any more. */
  const endTurns = () => {
    for (const turn of Object.values(turns)) if (turn.status === "running") turn.status = "failed";
  };
  return {
    core,
    evals,
    calls,
    named,
    brain,
    memory,
    provider,
    queues: queued.queues,
    connections,
    conversations,
    messages,
    plans,
    fail,
    picks,
    tools,
    emit,
    release,
    endTurns,
  };
}
