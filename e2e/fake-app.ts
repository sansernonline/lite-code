/** A Rust core in the page, shared by the specs of the real path. */
import { expect, type Page } from "@playwright/test";
import type { BrainStats } from "../src/core/brain/brain";
import { COMMAND_ARGS } from "../src/core/chat/fake-core";

type Options = {
  status?: number;
  isHeld?: boolean;
  isListHeld?: boolean;
  fail?: Record<string, string>;
  /** Commands that wait for `__release()`. */
  held?: string[];
  pieces?: string[];
  /** A core with Mini Brain; left out, the core has none. */
  brain?: FakeBrain;
  /** What a model list holds. */
  models?: string[];
  /** What the list says beside a model's id. */
  prices?: Record<string, object>;
  /** Of those, the ones the runtime sends to a server; a name with "cloud" always is one. */
  remote?: string[];
  /** And those it does not say anything about. */
  unplaced?: string[];
  /** And those handed to a confirmed LM Studio. */
  runtime?: string[];
  /** What the model says, by turns, to the questions of an evaluation set. */
  evalReplies?: string[];
  /** The workspace of every chat takes only models of this machine. */
  isLocalOnly?: boolean;
};

export type FakeBrain = {
  /** Why the step is skipped; `null` as a runtime that works. */
  reason?: string | null;
  isKeyUnreadable?: boolean;
  /** The runtime is asked about a chosen model until `__answer()`. */
  isChoiceHeld?: boolean;
  /** Connections from a file that nobody confirmed here. */
  unconfirmed?: string[];
  /** What a short message is offered as; a string that starts with "!" is why it was not looked at. */
  rewrite?: string;
  /** What a question is answered with from memory, and how surely. */
  answer?: { text: string; confidence: number };
  /** What the core counted; left out, nothing yet. */
  stats?: BrainStats;
  /** The threshold cannot be kept. */
  isMinRefused?: boolean;
  /** The switch of a function cannot be kept. */
  isFunctionRefused?: boolean;
  /** The app does not wait for Mini Brain. */
  paused?: { medianMs: number; inTimeCount: number; count: number };
};

/** A Rust core in the page. Its data is in localStorage, so a reload is a reopened app. */
export async function fakeCore(page: Page, options: Options = {}) {
  await page.addInitScript(
    ({ commandArgs, ...initial }) => {
      const load = () =>
        JSON.parse(localStorage.getItem("fake.db") ?? "null") ?? {
          connections: [],
          conversations: [],
          messages: {},
          turns: {},
          usage: [],
          traces: [],
        };
      const loadBrain = () =>
        JSON.parse(localStorage.getItem("fake.brain") ?? "null") ?? {
          config: {
            enabled: true,
            timeoutMs: 800,
            idleUnloadMin: 5,
            answerMin: 0.95,
            connectionId: null,
            model: null,
            functions: { intent: true, rewrite: true, route: true, memory: true, risk: true, context: false },
          },
          chats: {},
          decisions: {},
          isDown: false,
        };
      const calls: string[] = [];
      const config = {
        status: 200,
        isHeld: false,
        isListHeld: false,
        /** Connections whose model list cannot be read. */
        down: JSON.parse(localStorage.getItem("fake.down") ?? "[]") as string[],
        fail: {} as Record<string, string>,
        /** Commands that never answer. */
        silent: [] as string[],
        /** Commands that wait for `__release()`. */
        held: [] as string[],
        pieces: ["สวัสดีจากโมเดลจริง"],
        models: ["llama3"],
        prices: {} as Record<string, object>,
        remote: [] as string[],
        unplaced: [] as string[],
        runtime: [] as string[],
        evalReplies: ["-"],
        isLocalOnly: false,
        ...initial,
      };
      let evalCount = 0;
      const cancels: Record<string, () => void> = {};
      const bytes = (text: string) => new TextEncoder().encode(text).buffer;
      const isCloud = (model: string) => model.includes("cloud") || config.remote.includes(model);
      const placeOf = (model: string) => {
        if (isCloud(model)) return "elsewhere";
        if (config.unplaced.includes(model)) return "unknown";
        return config.runtime.includes(model) ? "runtime" : "here";
      };
      const invoke = async (command: string, a: any = {}) => {
        calls.push(command);
        const unknown = Object.keys(a).filter((name) => !commandArgs[command]?.includes(name));
        if (!commandArgs[command] || unknown.length) throw new Error(`${command}: unknown ${unknown.join(", ")}`);
        if (config.fail[command]) throw config.fail[command];
        if (config.silent.includes(command)) return new Promise(() => {});
        if (config.held.includes(command)) await new Promise((done) => Object.assign(window, { __release: done }));
        const db = load();
        const save = () => localStorage.setItem("fake.db", JSON.stringify(db));
        const row = (id: string, role: string, extra: object) => ({
          id,
          role,
          origin: role === "user" ? "user" : "model",
          createdAt: 0,
          status: "complete",
          modelLabel: null,
          turnStatus: null,
          errorCode: null,
          usage: null,
          ...extra,
        });
        if (command === "provider_request") {
          const send = (m: unknown) => a.onEvent.onmessage(m);
          const { method, requestId, connectionId } = a.request;
          if (method === "POST" && a.turnId)
            Object.assign(window, { __sent: JSON.parse(a.request.body).messages.at(-1).content });
          const hold = () => void (cancels[requestId] = () => send({ type: "error", kind: "cancelled" }));
          if (method === "GET" && config.isListHeld) return hold();
          // As the core: a request of a turn says where the user was told that the model runs.
          if (method === "POST" && a.turnId && a.place !== placeOf(JSON.parse(a.request.body).model))
            return send({ type: "error", kind: "place_changed" });
          send({
            type: "status",
            status: method === "GET" && config.down.includes(connectionId) ? 500 : config.status,
          });
          if (method === "GET")
            send(bytes(JSON.stringify({ data: config.models.map((id) => ({ id, pricing: config.prices[id] })) })));
          else {
            const isEval = !a.turnId && !a.conversationId;
            if (isEval) evalCount++;
            // Not at once, so that a run can be seen going on and be stopped.
            if (isEval) await new Promise((done) => setTimeout(done, 5));
            const reply = config.evalReplies[(evalCount - 1) % config.evalReplies.length];
            for (const content of isEval ? [reply] : config.pieces)
              send(bytes(`data: ${JSON.stringify({ choices: [{ delta: { content } }] })}\n\n`));
            if (config.isHeld) return hold();
            send(bytes(`data: ${JSON.stringify({ choices: [{ delta: {}, finish_reason: "stop" }] })}\n\n`));
          }
          return send({ type: "end" });
        }
        const brain = config.brain;
        // The core asks about these in a place of its own.
        if (a.turnId === "eval-turn")
          return command === "brain_run"
            ? { state: "ran", isNoticeDue: false, isKeyUnreadable: false, decision: { intent: "code_edit" } }
            : null;
        if (brain && command.startsWith("brain_")) {
          const state = loadBrain();
          const keep = () => localStorage.setItem("fake.brain", JSON.stringify(state));
          const asked = () => ({
            ...state.config,
            chatEnabled: state.chats[a.conversationId] ?? null,
            isRewriteAuto: !!state.autos?.[a.conversationId],
            unconfirmedConnections: brain.unconfirmed ?? [],
          });
          switch (command) {
            case "brain_config_get":
              return asked();
            case "brain_config_set": {
              const { functions, ...change } = a.change;
              const { timeoutMs, idleUnloadMin, answerMin, connectionId, model } = change;
              if (functions && brain.isFunctionRefused) throw "db_failed";
              if (answerMin !== undefined && (brain.isMinRefused || !(answerMin >= 0.5 && answerMin <= 0.99)))
                throw "brain_answer_range";
              if (model && brain.isChoiceHeld) await new Promise((done) => Object.assign(window, { __answer: done }));
              if (model && isCloud(model)) throw "brain_model_not_local";
              if (timeoutMs !== undefined && !(timeoutMs >= 100 && timeoutMs <= 5000)) throw "brain_timeout_range";
              if (idleUnloadMin !== undefined && !(idleUnloadMin >= 1 && idleUnloadMin <= 240))
                throw "brain_idle_range";
              Object.assign(state.config, change);
              Object.assign(state.config.functions, functions);
              if (!state.config.enabled || !state.config.functions.intent) state.isDown = false;
              if (connectionId === "") Object.assign(state.config, { connectionId: null, model: null });
              keep();
              return asked();
            }
            case "brain_thread_set":
              state.chats[a.conversationId] = a.enabled;
              return keep();
            case "brain_models":
              return a.models
                .filter((m: any) => db.connections.some((c: any) => c.id === m.connectionId))
                .map((m: any) => ({ ...m, place: placeOf(m.model) }));
            case "brain_run": {
              const { conversationId } = db.turns[a.turnId];
              const { enabled, functions } = state.config;
              if (a.directSend || !enabled || !functions.intent || state.chats[conversationId] === false)
                return { state: "off", isNoticeDue: false, isKeyUnreadable: false, decision: null };
              const reason = brain.reason ?? null;
              const isFound = !["no_connection", "no_model"].includes(reason ?? "");
              const isSent = isFound && reason !== "too_slow";
              const decision = {
                turnId: a.turnId,
                model: isFound ? (state.config.model ?? "ministral-3:3b") : null,
                isOnDevice: isSent,
                intent: reason ? null : brain.answer ? "question" : "code_edit",
                intentConfidence: null,
                fallback: reason ? "error" : "none",
                reason,
                isSchemaValid: reason !== "off_schema",
                durationMs: 41,
                // One that is off is left out.
                promptVersions: {
                  intent: isSent ? "PR-BRAIN-INTENT-001 v2" : null,
                  ...(functions.rewrite && { rewrite: null }),
                  ...(functions.route && { route: null }),
                  ...(functions.risk && { risk: null }),
                  ...(functions.context && { context: null }),
                },
                notRun: ["skill"],
                rewriteReason: null,
                rewrittenText: null,
                editedText: null,
                rewriteResult: "none",
                rewriteMs: null,
                isAnsweredHere: false,
                routeReason: null,
                routeMs: null,
                routeConfidence: null,
                routeMin: null,
                contextReason: null,
                contextMs: null,
                contextCount: null,
              };
              const isTrouble =
                ["no_model", "unreachable", "http_status"].includes(reason ?? "") || !!brain.isKeyUnreadable;
              const isNoticeDue = isTrouble && !state.isDown;
              state.isDown = isTrouble;
              state.decisions[a.turnId] = decision;
              keep();
              const isKeyUnreadable = !!brain.isKeyUnreadable;
              return { state: reason ? "skipped" : "ran", isNoticeDue, isKeyUnreadable, decision };
            }
            case "brain_rewrite": {
              const { conversationId } = db.turns[a.turnId];
              if (!brain.rewrite || !state.config.functions.rewrite) return null;
              const reason = brain.rewrite.startsWith("!") ? brain.rewrite.slice(1) : null;
              const rewrittenText = reason ? null : brain.rewrite;
              Object.assign(state.decisions[a.turnId], { rewriteReason: reason, rewrittenText, rewriteMs: 32 });
              state.decisions[a.turnId].promptVersions.rewrite = "PR-BRAIN-REWRITE-001 v1";
              keep();
              if (reason) return null;
              const question = db.messages[conversationId].find((m: any) => m.id === `q-${a.turnId}`);
              const original = JSON.parse(question.contentJson)[0].text;
              return { original, rewritten: rewrittenText, isAuto: !!state.autos?.[conversationId] };
            }
            case "brain_answer_here": {
              if (!brain.answer || !state.config.functions.route) return null;
              const { text, confidence } = brain.answer;
              const min = state.config.answerMin;
              const isAnsweredHere = confidence >= min;
              const made = state.decisions[a.turnId];
              Object.assign(made, { isAnsweredHere, routeMs: 139, routeConfidence: confidence, routeMin: min });
              made.promptVersions.route = "PR-BRAIN-ROUTE-001 v1";
              keep();
              if (!isAnsweredHere) return null;
              const { conversationId } = db.turns[a.turnId];
              const reply = db.messages[conversationId].at(-1);
              Object.assign(reply, {
                contentJson: JSON.stringify([{ type: "text", text }]),
                status: "complete",
                modelLabel: "Mini Brain",
                brainAnswer: { confidence, tokens: 64, totalMs: 180 },
              });
              db.turns[a.turnId].status = "done";
              save();
              return { text, confidence, min };
            }
            case "brain_rewrite_decide": {
              const results: Record<string, string> = { accept: "accepted", edit: "edited", reject: "rejected" };
              const made = state.decisions[a.turnId];
              Object.assign(made, { rewriteResult: results[a.decision], editedText: a.editedText });
              const { conversationId } = db.turns[a.turnId];
              const question = db.messages[conversationId].find((m: any) => m.id === `q-${a.turnId}`);
              if (a.decision !== "reject") question.sentText = a.editedText ?? made.rewrittenText;
              save();
              return keep();
            }
            case "brain_rewrite_auto_set":
              state.autos = { ...state.autos, [a.conversationId]: a.isAuto };
              return keep();
            case "brain_decision_get":
              return state.decisions[a.turnId] ?? null;
            case "brain_stats_get":
              return (
                brain.stats ?? { answeredCount: 0, selfAnsweredCount: 0, savedUsdMicros: 0, unknownSavingCount: 0 }
              );
            case "brain_status": {
              const made = Object.values(state.decisions);
              const times = made.map((d: any) => d.durationMs);
              return {
                last: made.at(-1) ?? null,
                p95Ms: times.length ? Math.max(...(times as number[])) : null,
                sampleCount: times.length,
                isKeyUnreadable: !!brain.isKeyUnreadable,
                paused: brain.paused ?? null,
              };
            }
            default:
              return null;
          }
        }
        if (command.startsWith("eval_")) {
          const evals = JSON.parse(localStorage.getItem("fake.evals") ?? "[]");
          const run = evals.find((r: any) => r.id === a.runId);
          const keepEvals = () => localStorage.setItem("fake.evals", JSON.stringify(evals));
          switch (command) {
            case "eval_run_begin": {
              const id = `run-${evals.length + 1}`;
              evals.push({ ...a.run, id, startedAt: 0, finishedAt: null, cases: [] });
              keepEvals();
              return id;
            }
            case "eval_question_begin":
              return "eval-turn";
            case "eval_case_save":
              run.cases.push(a.case);
              return keepEvals();
            case "eval_run_end":
              if (run.cases.length === run.caseCount) run.finishedAt = 1;
              return keepEvals();
            default:
              return evals.filter((r: any) => r.suite === a.suite && r.cases.length).at(-1) ?? null;
          }
        }
        switch (command) {
          case "provider_cancel":
            return cancels[a.requestId]?.();
          case "model_places":
            return a.models.map(placeOf);
          case "chat_is_local_only":
            return config.isLocalOnly;
          case "connection_list":
            return db.connections;
          case "connection_add": {
            const id = `conn-${db.connections.length + 1}`;
            const dataRoute = a.presetId === "openrouter" ? "third_party" : "on_device";
            db.connections.push({ id, ...a, dataRoute, status: "ready", secretHint: null });
            save();
            return { connection: { id } };
          }
          case "connection_set_secret":
            return { hasSecret: true, secretHint: "…9876" };
          case "model_price_set": {
            const connection = db.connections.find((c: any) => c.id === a.connectionId);
            const others = (connection.modelPrices ?? []).filter((p: any) => p.model !== a.model);
            connection.modelPrices = a.price ? [...others, { model: a.model, ...a.price }] : others;
            return save();
          }
          case "connection_remove":
            db.connections = db.connections.filter((c: any) => c.id !== a.connectionId);
            return save();
          case "conversation_list":
            return db.conversations;
          case "conversation_create": {
            const id = `chat-${db.conversations.length + 1}`;
            db.conversations.unshift({ id, title: a.title, updatedAt: 0 });
            db.messages[id] = [];
            save();
            return id;
          }
          case "message_list":
            return (db.messages[a.conversationId] ?? []).map((m: any) => {
              const turn = m.role === "assistant" && db.turns[m.id.slice(2)];
              return turn ? { ...m, turnStatus: turn.status, errorCode: turn.errorCode } : m;
            });
          case "turn_begin": {
            const turnId = `turn-${Object.keys(db.turns).length + 1}`;
            db.turns[turnId] = { conversationId: a.conversationId, status: "running", errorCode: null };
            db.messages[a.conversationId].push(row(`q-${turnId}`, "user", { contentJson: a.contentJson }));
            save();
            return { turnId, messageId: `q-${turnId}` };
          }
          case "message_regenerate": {
            const thread = db.messages[a.conversationId];
            const at = thread.findIndex((m: any) => m.id === a.messageId);
            const [{ contentJson }] = thread.splice(at);
            const turnId = `turn-${Object.keys(db.turns).length + 1}`;
            db.turns[turnId] = { conversationId: a.conversationId, status: "running", errorCode: null };
            thread.push(row(`q-${turnId}`, "user", { contentJson }));
            save();
            return { turnId, messageId: `q-${turnId}` };
          }
          case "message_save": {
            const turn = db.turns[a.turnId];
            const thread = db.messages[turn.conversationId];
            const id = `a-${a.turnId}`;
            const u = db.usage.find((x: any) => x.turnId === a.turnId);
            const answer = row(id, "assistant", {
              contentJson: a.contentJson,
              status: a.status,
              modelLabel: a.modelLabel,
              usage: u && {
                ...u,
                costUsdMicros:
                  u.priceInMicros === null
                    ? null
                    : Math.round((u.tokensIn * u.priceInMicros + u.tokensOut * u.priceOutMicros) / 1_000_000),
              },
            });
            const at = thread.findIndex((m: any) => m.id === id);
            if (at < 0 && turn.status !== "running") throw "invalid_record";
            if (at >= 0 && thread[at].status !== "streaming") throw "append_only";
            if (a.status !== "streaming" && turn.status === "running")
              turn.status = a.status === "complete" ? "done" : "error";
            if (at < 0) thread.push(answer);
            else thread[at] = answer;
            return save();
          }
          case "usage_record_add":
            db.usage.push(a.record);
            return save();
          case "turn_trace_save":
            Object.assign(db.turns[a.turnId], { status: a.trace.status, errorCode: a.trace.errorCode });
            db.traces.unshift({ turnId: a.turnId, ...a.trace, requests: [] });
            return save();
          case "turn_trace_list":
            return db.traces;
          // No tool is offered here; the tool screens have their own core (tool-core.ts).
          case "tool_list":
            return null;
          // No queue is kept here either: its tests use the tool screens' core.
          case "queue_list":
            return null;
          // No plan is made here; the plan screens use the tool screens' core.
          case "plan_get":
            return [];
          case "usage_record_list":
            return db.usage.map((u: any, i: number) => ({ ...u, id: `u${i}`, costUsdMicros: 0, createdAt: 0 }));
          default:
            return command.endsWith("_list") || command === "usage_cost_by_model" ? [] : null;
        }
      };
      Object.assign(window, { __calls: calls, __config: config, __TAURI__: { core: { invoke, Channel: class {} } } });
    },
    { ...options, commandArgs: COMMAND_ARGS },
  );
  await page.goto("/");
  await expect(page.getByRole("heading", { name: /วันนี้อยากให้ช่วยอะไร/ })).toBeVisible({ timeout: 20_000 }); // a busy machine is slow to start
}

export const rail = (page: Page) => page.getByRole("navigation", { name: "เมนูหลัก" });
export const input = (page: Page) => page.getByRole("textbox", { name: "ข้อความ" });
export const send = (page: Page) => page.getByRole("button", { name: "ส่ง", exact: true });
export const thread = (page: Page) => page.getByLabel("ข้อความในแชต");
export const calls = (page: Page) => page.evaluate(() => (window as unknown as { __calls: string[] }).__calls);

export async function addOllama(page: Page) {
  await rail(page)
    .getByRole("button", { name: /^การเชื่อมต่อ:/ })
    .click();
  await page.getByRole("button", { name: "เริ่มตั้งค่า" }).click();
  const dialog = page.getByRole("dialog", { name: "ตั้งค่าการเชื่อมต่อเอง" });
  await dialog.getByLabel("ค่าสำเร็จรูป").selectOption("ollama");
  await dialog.getByRole("button", { name: "ทดสอบและบันทึก" }).dblclick();
  await expect(dialog).toBeHidden();
  const count = await page.evaluate(() => (window as any).__config.models.length);
  await expect(page.getByRole("row", { name: /Ollama/ })).toContainText(new RegExp(`(?<!\\d)${count} ตัว`));
}
