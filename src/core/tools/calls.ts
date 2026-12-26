/** The calls of one answer, each with what became of it. */
import { BAD_ARGUMENTS, CUT_BEFORE_RUN, LIMIT_REACHED, NOT_OFFERED, NOT_RECORDED } from "../chat/not-run";
import type { ContentBlock, ResultState } from "../schema/content";
import { STOPPED_BY_USER } from "./approvals";
import { STOPPED_MIDWAY } from "./run-call";

export type CallState = "open" | "queued" | "lost" | "waiting" | "done" | "refused" | "failed" | "unknown";

// Core's own words for a call that did not run, or may have: rows stored before they carried a state.
export const NOT_RUN_TEXTS = [
  "แอปปิดก่อนคำสั่งเครื่องมือนี้ได้ทำงาน จึงไม่ได้ทำ",
  STOPPED_BY_USER,
  LIMIT_REACHED,
  CUT_BEFORE_RUN,
  NOT_RECORDED,
  NOT_OFFERED,
  BAD_ARGUMENTS,
];
export const MAY_HAVE_RUN_TEXTS = [
  "แอปปิดระหว่างที่เครื่องมือกำลังทำงาน — อาจทำไปแล้ว ให้ตรวจก่อนสั่งซ้ำ",
  STOPPED_MIDWAY,
];

function stateOf(state: ResultState | undefined, text: string): CallState {
  // Stored as `failed` by the version before there was `unknown`.
  const mayHaveRun = (state ?? "failed") === "failed" && MAY_HAVE_RUN_TEXTS.includes(text);
  if (mayHaveRun) return "unknown";
  if (state) return state;
  return NOT_RUN_TEXTS.includes(text) ? "refused" : "done";
}

export interface CallView {
  callId: string;
  name: string;
  args: unknown;
  /** `open`: no result yet. `lost`: none will come, the turn is over. */
  state: CallState;
  result?: string;
  page?: string;
}

export function callsOf(blocks: readonly ContentBlock[]): CallView[] {
  const results = new Map(blocks.flatMap((b) => (b.type === "tool_result" ? [[b.callId, b] as const] : [])));
  // The loop takes the calls one at a time: only the first without a result has been started.
  let isStarted = false;
  return blocks.flatMap((block) => {
    if (block.type !== "tool_use") return [];
    const { callId, name, args } = block;
    const answered = results.get(callId);
    const result = answered?.content.map((part) => part.text).join("");
    const state = answered ? stateOf(answered.state, result!) : isStarted ? "queued" : "open";
    isStarted ||= !answered;
    return [{ callId, name, args, state, result, page: answered?.page }];
  });
}
