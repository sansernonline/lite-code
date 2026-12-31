/** The evaluation sets: made-up cases with the facts a right answer holds (docs/EVALUATION-POLICY.md). */
import type { CanonicalMessage } from "../schema/content";
import type { Fact } from "./score";

export type Suite = "brain" | "context";
/** Fewer cases with a score than this say nothing about the whole. Each set has some to spare. */
export const LEAST_CASES: Record<Suite, number> = { brain: 50, context: 30 };

export interface EvalQuestion {
  id: string;
  question: string;
  facts: Fact[];
  /** Questions and answers of the chat before it, oldest first. */
  before: [string, string][];
  /** What is remembered when it is asked. */
  memory: string[];
}
export interface Dataset {
  version: string;
  cases: EvalQuestion[];
}

interface ContextFile {
  version: string;
  cases: { id: string; question: string; facts: string[][]; told: string[][] }[];
  /** Talk about other things, that fills every chat. */
  filler: string[][];
}

const pair = ([question, answer]: string[]): [string, string] => [question, answer];

/** What the question needs is said early, in one turn or more; the talk around it is not the same each time. */
function longChat(told: string[][], filler: string[][], at: number): [string, string][] {
  const talk = [...filler.slice(at), ...filler.slice(0, at)];
  const place = 1 + (at % 8);
  told.forEach((turn, i) => talk.splice(place + i * 4, 0, turn));
  return talk.map(pair);
}

// Read only when a run is prepared.
const LOAD: Record<Suite, () => Promise<Dataset>> = {
  brain: async () => {
    const { version, cases } = (await import("../../../tests/eval/datasets/mini-brain.json")).default;
    return { version, cases: cases.map((c) => ({ ...c, before: c.before.map(pair) })) };
  },
  context: async () => {
    const { version, cases, filler }: ContextFile = (await import("../../../tests/eval/datasets/context.json")).default;
    const whole = ({ told, ...c }: ContextFile["cases"][number], at: number) => ({
      ...c,
      memory: [],
      before: longChat(told, filler, at),
    });
    return { version, cases: cases.map(whole) };
  },
};
export const loadDataset = (suite: Suite) => LOAD[suite]();

export function messagesOf({ id, question, before }: EvalQuestion): CanonicalMessage[] {
  const said = (key: string, role: "user" | "assistant", text: string): CanonicalMessage => ({
    id: `${id}-${key}`,
    role,
    origin: role === "user" ? "user" : "model",
    blocks: [{ type: "text", text }],
  });
  const earlier = before.flatMap(([q, a], i) => [said(`q${i}`, "user", q), said(`a${i}`, "assistant", a)]);
  return [...earlier, said("q", "user", question)];
}
