/** One question to one model: streamed, traced, recorded, and stored as it arrives. */
import type { createLogger } from "../log";
import type { UsageRecord } from "../obs/record";
import type { TraceInput } from "../obs/store";
import { tracedTurn } from "../obs/turn";
import type { Connection, ProviderClient } from "../providers/connections/types";
import { createAnswer, resumeChat } from "../providers/stream/answer";
import { streamChat, type ChatDeps, type ChatTarget } from "../providers/stream/chat";
import { errorEvent } from "../providers/stream/errors";
import type { CanonicalMessage, CanonicalRequest, ContentBlock } from "../schema/content";
import type { MessageStatus } from "../schema/message";
import type { History } from "./history";

/** A model through one connection, with what is recorded about it. */
export interface ChatRoute {
  connection: Connection;
  model: string;
  modelLabel: string;
  routeId: string;
  quirks: Record<string, unknown>;
  /** Per million tokens; `null` when unknown. */
  priceInMicros: number | null;
  priceOutMicros: number | null;
}

export interface TurnInput {
  conversationId: string;
  turnId: string;
  /** The conversation so far, in order, ending with the question. */
  messages: CanonicalMessage[];
  route: ChatRoute;
  signal: AbortSignal;
  /** The text of a cut answer to continue; `messages` then ends before it. */
  partial?: string;
}

export interface TurnDeps {
  client: ProviderClient;
  obs: {
    addUsage: (record: UsageRecord) => Promise<void>;
    saveTrace: (turnId: string, trace: TraceInput) => Promise<void>;
  };
  saveAnswer: History["saveAnswer"];
  log: Pick<ReturnType<typeof createLogger>, "error">;
}

// A crash or a closed window loses at most this much of an answer (NFR-REL-01).
const SAVE_EVERY_MS = 1000;
// simple: 4 characters per token, as `estimateTokens`; the trace shows it as the context's size.
const CHARS_PER_TOKEN = 4;

function plan({ turnId, messages, route, signal }: TurnInput) {
  const request: CanonicalRequest = { messages, params: {} };
  const tokens = Math.ceil(JSON.stringify(messages.map((m) => m.blocks)).length / CHARS_PER_TOKEN);
  return {
    turnId,
    routingRule: "คุณเลือกโมเดลเอง",
    destination: `${new URL(route.connection.baseUrl).host} · ${route.connection.name}`,
    context: [{ category: "history" as const, tokens, itemCount: messages.length }],
    masking: [],
    compact: async () => request,
    signal,
  };
}

function events(input: TurnInput, deps: TurnDeps) {
  const { conversationId, turnId, route, signal, partial } = input;
  const { connection, model, quirks, modelLabel, routeId, priceInMicros, priceOutMicros } = route;
  const target: ChatTarget = { connection, model, quirks };
  const record = {
    kind: "chat" as const,
    conversationId,
    turnId,
    routeId,
    routeLabel: connection.name,
    modelLabel,
    priceInMicros,
    priceOutMicros,
    save: deps.obs.addUsage,
    log: deps.log,
  };
  return tracedTurn(
    plan(input),
    (request, onSend) => {
      const chat: ChatDeps = { client: deps.client, signal, record, onSend };
      return partial ? resumeChat(target, request, partial, chat) : streamChat(target, request, chat);
    },
    { saveTrace: deps.obs.saveTrace, log: deps.log },
  );
}

/** Never throws: a failure is part of the answer, and `isSaved` says whether it reached the database. */
export async function runTurn(input: TurnInput, deps: TurnDeps, onText: (text: string) => void) {
  const answer = createAnswer();
  let saving = Promise.resolve(true);
  const save = (status: MessageStatus) => {
    const blocks: ContentBlock[] = structuredClone(answer.blocks);
    // One after another, so an earlier write can never land on top of a later one.
    saving = saving.then(() =>
      deps.saveAnswer(input.turnId, blocks, status, input.route.modelLabel).then(
        () => true,
        (error) => {
          deps.log.error("answer not saved", { code: String(error) });
          return false;
        },
      ),
    );
  };

  // The answer's place is stored first: a crash before any text still leaves something to retry, and
  // the core takes no first answer once the turn has ended.
  save("streaming");
  if (!(await saving)) return { blocks: [], status: "error" as const, isSaved: false, isSent: false };

  let savedAt = 0;
  let stopReason: string | null = null;
  try {
    for await (const event of events(input, deps)) {
      answer.apply(event);
      if (event.type === "done") stopReason = event.stopReason;
      if (event.type !== "text") continue;
      onText(answer.text);
      if (Date.now() - savedAt < SAVE_EVERY_MS) continue;
      savedAt = Date.now();
      save("streaming");
    }
  } catch (error) {
    deps.log.error("answer failed", { cause: String(error) });
    answer.apply(errorEvent("bad_response"));
  }
  const status = answer.status === "streaming" ? "partial" : answer.status;
  save(status);
  return { blocks: answer.blocks, status, isSaved: await saving, isSent: true, stopReason };
}
