/** The calls of one answer, each with what became of it. */
import type { ContentBlock } from "../schema/content";

export type CallState = "open" | "lost" | "waiting" | "done" | "refused" | "failed";

export interface CallView {
  callId: string;
  name: string;
  args: unknown;
  /** `open`: no result yet. `lost`: none will come, the turn is over. */
  state: CallState;
  result?: string;
}

export function callsOf(blocks: readonly ContentBlock[]): CallView[] {
  const results = new Map(blocks.flatMap((b) => (b.type === "tool_result" ? [[b.callId, b] as const] : [])));
  return blocks.flatMap((block) => {
    if (block.type !== "tool_use") return [];
    const { callId, name, args } = block;
    const answered = results.get(callId);
    const result = answered?.content.map((part) => part.text).join("");
    return [{ callId, name, args, state: answered ? (answered.state ?? "done") : "open", result }];
  });
}
