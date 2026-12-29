/** What the app itself tells the model in the rounds of "วางแผนก่อนทำ". Sent, never stored in the chat. */
import draft from "../../../prompts/plan/draft/PR-PLAN-DRAFT-001/v1.md?raw";
import run from "../../../prompts/plan/run/PR-PLAN-RUN-001/v1.md?raw";

const withoutHeader = (file: string) => file.replace(/^---\r?\n[\s\S]*?\r?\n---\r?\n/, "").trim();

/** `planning`: a plan is asked for. `approved`: the work the user let start. */
export type PlanStage = "planning" | "approved";
export const PLAN_PROMPTS: Record<PlanStage, string> = { planning: withoutHeader(draft), approved: withoutHeader(run) };
