import { readFileSync, writeFileSync } from "node:fs";
import { expect, it } from "vitest";
import { loadDataset, messagesOf, type EvalQuestion } from "../eval/datasets";
import { textOf } from "../context/select/select";
import type { CanonicalMessage } from "../schema/content";
import { offerOf } from "./add-back";
import { assemble } from "./assemble";

const FILE = "tests/eval/brain/context/cases.json";
const WORKED_IN = "D-CTX, the turns the code leaves behind and which of them hold a fact of the answer.";

/** `lost`: the turns left behind that hold a fact which nothing that is sent holds. */
function caseOf(question: EvalQuestion) {
  const messages = messagesOf(question);
  const asking = { contextWindow: 200_000, question: question.question, compactions: [], keep: [] };
  const made = assemble(messages, asking);
  const { turns, budget } = offerOf(messages, asking, made)!;
  // The words alone: the ids of the set have numbers too.
  const holds = (of: readonly CanonicalMessage[], fact: string[]) =>
    fact.some((words) => of.some((m) => textOf(m).toLowerCase().includes(words.toLowerCase())));
  const missing = question.facts.filter((fact) => !holds(made.messages.slice(0, -1), fact as string[]));
  const turnOf = (id: string) => messages.slice(messages.findIndex((m) => m.id === id)).slice(0, 2);
  const lost = turns.filter(({ id }) => missing.some((fact) => holds(turnOf(id), fact as string[])));
  return { id: question.id, question: question.question, lost: lost.map((t) => t.id), offer: { turns, budget } };
}

/** What the measurement with a real model (`brain/context/tests.rs`) asks about. `UPDATE_CASES=1` writes it anew. */
it("FR-CTX-17_the_measured_cases_are_what_the_app_would_ask", async () => {
  const { version, cases } = await loadDataset("context");
  const made = { version, about: WORKED_IN, cases: cases.map(caseOf) };
  if (process.env.UPDATE_CASES) writeFileSync(FILE, `${JSON.stringify(made, null, 2)}\n`);

  expect(JSON.parse(readFileSync(FILE, "utf8"))).toEqual(made);
  expect(made.cases.filter((c) => c.lost.length).map((c) => c.id)).toEqual(["ctx-07", "ctx-12", "ctx-23", "ctx-28"]);
}, 60_000);
