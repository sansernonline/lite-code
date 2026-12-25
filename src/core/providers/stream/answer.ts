/** Keeps what has arrived, and continues a cut answer without repeating it (NFR-REL-02). */
import type { CanonicalRequest, ContentBlock } from "../../schema/content";
import type { MessageStatus } from "../../schema/message";
import { streamChat } from "./chat";
import type { ChatDeps, ChatTarget } from "./chat";
import type { StreamEvent } from "./events";

type Usage = Omit<Extract<StreamEvent, { type: "usage" }>, "type">;
type Delta = Extract<StreamEvent, { type: "text" | "reasoning" }>;

/** Adds to the last block of the same kind, unless a signature has closed it. */
function append(blocks: ContentBlock[], delta: Delta) {
  const last = blocks.at(-1);
  const isRedacted = delta.type === "reasoning" && delta.isRedacted;
  if (!isRedacted && (last?.type === "text" || last?.type === "reasoning") && last.type === delta.type) {
    const isClosed = last.opaque !== undefined || (last.type === "reasoning" && last.isRedacted);
    if (!isClosed) return void Object.assign(last, delta, { text: last.text + delta.text });
  }
  blocks.push({ ...delta });
}

function addUsage(total: Usage | null, { inputTokens, outputTokens, isEstimated }: Usage): Usage {
  return {
    inputTokens: inputTokens + (total?.inputTokens ?? 0),
    outputTokens: outputTokens + (total?.outputTokens ?? 0),
    isEstimated: isEstimated || (total?.isEstimated ?? false),
  };
}

export function createAnswer() {
  const blocks: ContentBlock[] = [];
  const joined = (type: "text" | "reasoning") => blocks.map((b) => (b.type === type ? b.text : "")).join("");
  const answer = {
    /** What is stored as the assistant message. */
    blocks,
    usage: null as Usage | null,
    status: "streaming" as MessageStatus,
    error: null as Extract<StreamEvent, { type: "error" }> | null,
    isCancelled: false,
    get text() {
      return joined("text");
    },
    get reasoning() {
      return joined("reasoning");
    },
    /** Whether the screen offers “ลองต่อ”. */
    get canResume() {
      return answer.status === "partial" && !answer.isCancelled;
    },
    apply(event: StreamEvent) {
      if (event.type === "text" || event.type === "reasoning") append(blocks, event);
      if (event.type === "tool_use") {
        const { isInvalid: _, ...block } = event;
        blocks.push(block);
      }
      if (event.type === "usage") answer.usage = addUsage(answer.usage, event);
      if (event.type === "done") [answer.status, answer.error, answer.isCancelled] = ["complete", null, false];
      if (event.type === "cancelled") [answer.status, answer.isCancelled] = ["partial", true];
      if (event.type !== "error") return;
      answer.error = event;
      answer.status = answer.text ? "partial" : "error";
    },
  };
  return answer;
}

const CONTINUE_PROMPT = "คำตอบก่อนหน้าถูกตัดกลางคัน เขียนต่อจากตัวอักษรสุดท้ายทันที ห้ามเขียนส่วนที่เขียนแล้วซ้ำ";

export function resumeRequest(request: CanonicalRequest, partial: string): CanonicalRequest {
  if (!partial) return request;
  return {
    ...request,
    messages: [
      ...request.messages,
      { id: "resume-partial", role: "assistant", origin: "model", blocks: [{ type: "text", text: partial }] },
      { id: "resume-ask", role: "user", origin: "user", blocks: [{ type: "text", text: CONTINUE_PROMPT }] },
    ],
  };
}

// simple: a shorter repeat than this is taken as new text, so a real "the the" survives.
const MIN_REPEAT_CHARS = 8;

/** `head` without the part that repeats the end of `partial` (or all of it). */
export function trimRepeat(partial: string, head: string): string {
  for (let size = Math.min(partial.length, head.length); size > 0; size--) {
    if (size < MIN_REPEAT_CHARS && size < partial.length) break;
    if (partial.endsWith(head.slice(0, size))) return head.slice(size);
  }
  return head;
}

/** Streams only what is new: the start is held back while it could still be a repeat of `partial`. */
export async function* resumeChat(
  target: ChatTarget,
  request: CanonicalRequest,
  partial: string,
  deps: ChatDeps,
): AsyncGenerator<StreamEvent> {
  let head: string | null = "";
  function* release(): Generator<StreamEvent> {
    const text = trimRepeat(partial, head ?? "");
    head = null;
    if (text) yield { type: "text", text };
  }
  for await (const event of streamChat(target, resumeRequest(request, partial), deps)) {
    if (head === null) yield event;
    else if (event.type === "text") {
      head += event.text;
      if (!partial.includes(head)) yield* release();
    } else {
      if (["done", "error", "cancelled"].includes(event.type)) yield* release();
      yield event;
    }
  }
}
