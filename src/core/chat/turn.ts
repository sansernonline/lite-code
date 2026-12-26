/** One question to one model: streamed, traced, recorded, and stored as it happens. */
import type { createLogger } from "../log";
import type { UsageRecord } from "../obs/record";
import type { TraceInput } from "../obs/store";
import { tracedTurn } from "../obs/turn";
import type { Connection, ProviderClient } from "../providers/connections/types";
import type { ChatDeps, ChatTarget } from "../providers/stream/chat";
import { errorEvent } from "../providers/stream/errors";
import type { CanonicalMessage, CanonicalRequest, ContentBlock, ToolDefinition } from "../schema/content";
import type { MessageStatus } from "../schema/message";
import { definitionsOf } from "../tools/commands";
import { ARE_TOOLS_OFFERED } from "../tools/offered";
import type { History } from "./history";
import { toolLoop, type LoopInput, type ToolAccess } from "./tool-loop";
import { createTurnLog, type Step } from "./turn-log";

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
  saveResult: History["saveResult"];
  /** Left out where there are no tools. */
  access?: ToolAccess;
  log: Pick<ReturnType<typeof createLogger>, "error">;
}

const TOOLS_NOT_READ = "อ่านรายการเครื่องมือไม่ได้ จึงส่งโดยไม่มีเครื่องมือ";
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

function events(input: TurnInput, deps: TurnDeps, loop: Omit<LoopInput, "target" | "chat">) {
  const { conversationId, turnId, route, signal } = input;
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
      return toolLoop({ ...loop, target, chat }, request);
    },
    { saveTrace: deps.obs.saveTrace, log: deps.log },
  );
}

export interface TurnProgress {
  onText: (text: string) => void;
  /** The turn's messages, each time one of them changes. */
  onSteps?: (steps: readonly Step[]) => void;
  /** A tool call is waiting for the user. */
  onWait?: () => void;
}

/** Never throws: a failure is part of the answer, and `isSaved` says whether it reached the database. */
export async function runTurn(input: TurnInput, deps: TurnDeps, { onText, onSteps, onWait }: TurnProgress) {
  const { conversationId, turnId, signal, partial } = input;
  const { modelLabel } = input.route;
  const log = createTurnLog(
    (step) =>
      step.kind === "answer"
        ? deps.saveAnswer(turnId, step.blocks, step.status, modelLabel)
        : deps.saveResult(turnId, step.blocks, step.origin),
    (error) => deps.log.error("answer not saved", { code: String(error) }),
  );
  const steps: Step[] = [{ kind: "answer", round: 1, blocks: [], status: "streaming" }];
  const warnings = new Set<string>();
  const outcome = (isSaved: boolean, isSent: boolean, stopReason: string | null) => ({
    steps,
    isSaved,
    isSent,
    stopReason,
    warnings: [...warnings],
    saveAgain: log.flush,
  });

  // The answer's place is stored first: a crash before any text still leaves something to retry, and
  // the core takes no first answer once the turn has ended.
  if (!(await log.push(steps[0]))) return outcome(false, false, null);

  const access = ARE_TOOLS_OFFERED ? deps.access : undefined;
  let definitions: ToolDefinition[] = [];
  try {
    definitions = definitionsOf((await access?.tools.list(conversationId)) ?? null);
  } catch (error) {
    deps.log.error("tools not read", { code: String(error) });
    warnings.add(TOOLS_NOT_READ);
  }

  const loop = {
    conversationId,
    turnId,
    signal,
    partial,
    definitions,
    access,
    log,
    onStep: (index: number, step: Step) => {
      steps[index] = step;
      onSteps?.(steps);
    },
    onText,
    onWait,
  };
  let stopReason: string | null = null;
  try {
    for await (const event of events(input, deps, loop)) {
      if (event.type === "done") stopReason = event.stopReason;
      if (event.type === "warning") warnings.add(event.message);
    }
  } catch (error) {
    deps.log.error("answer failed", { cause: String(error) });
    const last = steps.at(-1)!;
    const blocks = last.kind === "answer" ? last.blocks : [];
    const hasText = blocks.some((b: ContentBlock) => b.type === "text");
    const round = last.kind === "answer" ? last.round : 1;
    const failed: Step = { kind: "answer", round, blocks, status: hasText ? "partial" : "error" };
    steps[last.kind === "answer" ? steps.length - 1 : steps.length] = failed;
    void log.push(failed);
  }
  return outcome(await log.flush(), true, stopReason);
}
