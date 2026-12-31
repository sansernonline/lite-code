/** The model's answer to one question: rounds of request and tool calls until it asks for no tool. */
import {
  BAD_ARGUMENTS,
  CUT_BEFORE_RUN,
  LIMIT_REACHED,
  NOT_OFFERED,
  NOT_RECORDED,
  NOT_THIS_ROUND,
  MAX_ROUNDS,
} from "./not-run";
import { createAnswer, resumeChat } from "../providers/stream/answer";
import { streamChat, type ChatDeps, type ChatTarget } from "../providers/stream/chat";
import { errorEvent } from "../providers/stream/errors";
import type { StreamEvent } from "../providers/stream/events";
import type { CanonicalMessage, CanonicalRequest, ContentBlock, ToolDefinition } from "../schema/content";
import type { MessageStatus } from "../schema/message";
import { STOPPED_BY_USER, type Approvals } from "../tools/approvals";
import type { ToolOrigin, Tools } from "../tools/commands";
import { CUT_SHORT } from "../obs/turn";
import { refusedCall, runCall, type CallResult } from "../tools/run-call";
import type { Step, TurnLog } from "./turn-log";

export const ASKED_WITHOUT_TOOLS = "โมเดลขอใช้เครื่องมือซึ่งยังไม่เปิดให้ใช้ จึงหยุดคำตอบไว้ตรงนี้";
export const NO_TOOL_SUPPORT = "โมเดลนี้เรียกเครื่องมือไม่ได้ จึงคุยต่อโดยไม่มีเครื่องมือ";
// A crash or a closed window loses at most this much of an answer (NFR-REL-01).
const SAVE_EVERY_MS = 1000;

export interface ToolAccess {
  tools: Tools;
  approvals: Approvals;
}

export interface LoopInput {
  conversationId: string;
  /** Also the run id of the calls. */
  turnId: string;
  target: ChatTarget;
  chat: ChatDeps;
  signal: AbortSignal;
  partial?: string;
  definitions: ToolDefinition[];
  access?: ToolAccess;
  log: TurnLog;
  /** A message of this turn as it now is; `index` counts from 0. */
  onStep: (index: number, step: Step) => void;
  onText: (text: string) => void;
  onWait?: () => void;
  /** Each request, just before it is made. */
  onRequest?: (request: CanonicalRequest) => void;
}

type ToolUse = Extract<ContentBlock, { type: "tool_use" }>;

export async function* toolLoop(input: LoopInput, request: CanonicalRequest): AsyncGenerator<StreamEvent> {
  const { conversationId, turnId, target, chat, signal, access, log, onStep, onText, onWait } = input;
  const messages = [...request.messages];
  const seen = new Set(messages.flatMap((m) => m.blocks.flatMap((b) => (b.type === "tool_use" ? [b.callId] : []))));
  let definitions = access ? input.definitions : [];
  let index = 0;
  let text = "";
  let isSaved = true;

  const save = async (step: Step, at: number) => {
    onStep(at, step);
    isSaved = await log.push(step);
  };
  const answerStep = (round: number, blocks: ContentBlock[], status: MessageStatus): Step => ({
    kind: "answer",
    round,
    blocks: structuredClone(blocks),
    status,
  });
  const nextRequest = (): CanonicalRequest => ({
    ...request,
    messages,
    ...(definitions.length ? { tools: definitions } : {}),
    // Some providers refuse tool history in a request that offers no tool.
    ...(!definitions.length && messages.some((m) => m.role === "tool") ? { flattenTools: true } : {}),
  });

  for (let round = 1; ; round++) {
    const answer = createAnswer();
    const unreadable = new Set<string>();
    const at = index++;
    // The first place is stored by the caller, before anything is sent.
    if (round > 1) await save(answerStep(round, [], "streaming"), at);

    const sent = nextRequest();
    input.onRequest?.(sent);
    const events =
      round === 1 && input.partial ? resumeChat(target, sent, input.partial, chat) : streamChat(target, sent, chat);
    const before = text && `${text}\n\n`;
    let done: StreamEvent | undefined;
    let isRefused = false;
    let savedAt = 0;
    for await (let event of events) {
      // Later rounds have had a call already, so there the model does take tools.
      if (round === 1 && sent.tools && event.type === "error" && event.refusedFeatures?.includes("toolCalling")) {
        isRefused = !answer.blocks.length;
        if (isRefused) continue;
      }
      if (event.type === "tool_use") {
        // Ids must be the only ones of their kind in the history; some servers repeat theirs.
        const callId = !event.callId || seen.has(event.callId) ? crypto.randomUUID() : event.callId;
        event = { ...event, callId };
        seen.add(callId);
        if (event.isInvalid) unreadable.add(callId);
      }
      answer.apply(event);
      if (event.type === "done") {
        done = event;
        continue;
      }
      yield event;
      if (event.type !== "text") continue;
      text = before + answer.text;
      onText(text);
      if (Date.now() - savedAt < SAVE_EVERY_MS) continue;
      savedAt = Date.now();
      void save(answerStep(round, answer.blocks, "streaming"), at);
    }
    if (isRefused) {
      definitions = [];
      yield { type: "warning", message: NO_TOOL_SUPPORT };
      // The same round again: its place is already stored.
      index--;
      round--;
      continue;
    }

    const status = answer.status === "streaming" ? "partial" : answer.status;
    await save(answerStep(round, answer.blocks, status), at);
    const calls = answer.blocks.filter((b): b is ToolUse => b.type === "tool_use");
    if (!calls.length) {
      if (done) yield done;
      return;
    }

    // A cut answer may hold half a plan, or calls the model or its provider went back on.
    const isCut = done?.type === "done" && CUT_SHORT.includes(done.stopReason);

    messages.push({ id: `${turnId}-${at}`, role: "assistant", origin: "model", blocks: answer.blocks });
    for (const { callId, name, args } of calls) {
      const call = { conversationId, runId: turnId, callId, name, args };
      const refusal = () => {
        if (status !== "complete" || isCut) return CUT_BEFORE_RUN;
        if (signal.aborted) return STOPPED_BY_USER;
        if (!isSaved) return NOT_RECORDED;
        if (round >= MAX_ROUNDS) return LIMIT_REACHED;
        if (unreadable.has(callId)) return BAD_ARGUMENTS;
        if (!definitions.length) return NOT_OFFERED;
        // The model can name any tool; only what this request offered may reach the core.
        return definitions.some((tool) => tool.name === name) ? null : NOT_THIS_ROUND;
      };
      const why = refusal();
      const result: CallResult = why === null ? await runCall(call, { ...access!, onWait }, signal) : refusedCall(why);
      const message = resultMessage(`${turnId}-${index}`, callId, result);
      messages.push(message);
      await save({ kind: "result", blocks: message.blocks, origin: result.origin }, index++);
    }

    // Every turn that stops here ends with an answer, which is what closes it in the store.
    if (status !== "complete") return void (await save(answerStep(round + 1, [], status), index++));
    if (isCut) {
      await save(answerStep(round + 1, [], "complete"), index++);
      return void (yield done!);
    }
    if (signal.aborted) {
      await save(answerStep(round + 1, [], "partial"), index++);
      return void (yield { type: "cancelled" });
    }
    if (!isSaved) {
      await save(answerStep(round + 1, [], "error"), index++);
      return void (yield errorEvent("save_failed"));
    }
    if (!definitions.length) {
      // Asking again would only cost another request for the same call.
      await save(answerStep(round + 1, [], "complete"), index++);
      yield { type: "warning", message: ASKED_WITHOUT_TOOLS };
      return void (yield done!);
    }
    if (round >= MAX_ROUNDS) {
      await save(answerStep(round + 1, [], "complete"), index++);
      return void (yield { type: "done", stopReason: "tool_limit" });
    }
  }
}

const resultMessage = (
  id: string,
  callId: string,
  { text, origin, state, page }: CallResult,
): CanonicalMessage & { origin: ToolOrigin } => ({
  id,
  role: "tool",
  origin,
  blocks: [{ type: "tool_result", callId, content: [{ type: "text", text }], state, ...(page && { page }) }],
});
