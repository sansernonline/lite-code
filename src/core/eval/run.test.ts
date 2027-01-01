import { expect, test, vi } from "vitest";
import type { Brain, BrainOutcome, ContextOffer } from "../brain/brain";
import type { ChatRoute } from "../chat/turn";
import type { UsageRecord } from "../obs/record";
import type { ProviderRequest } from "../providers/connections/types";
import { loadDataset, type Dataset, type Suite } from "./datasets";
import type { EvalCase, EvalRun, Evals } from "./evals";
import { reportOf, tooFewText, unfinishedText } from "./report";
import { estimateOf, runEval, STOPPED, UNREACHABLE, type EvalDeps } from "./run";

const route: ChatRoute = {
  connection: {
    id: "conn-1",
    name: "Cloud",
    dialect: "openai_compat",
    baseUrl: "https://example.test/v1",
    dataRoute: "direct",
  } as ChatRoute["connection"],
  model: "big",
  modelLabel: "big",
  routeId: "conn-1",
  dataRoute: "direct",
  place: "server" as ChatRoute["place"],
  quirks: {},
  priceInMicros: 1_000_000,
  priceOutMicros: 2_000_000,
  contextWindow: 200_000,
};
// Thirty long chats are weighed; a busy machine is slow at it.
const LONG_MS = 20_000;
const setOf = (count: number): Dataset => ({
  version: "D-T v1",
  cases: Array.from({ length: count }, (_, i) => ({
    id: `t-${i + 1}`,
    question: `question ${i + 1}`,
    facts: [["alpha"], ["beta"]],
    before: [],
    memory: [],
  })),
});
/** Of the request `at`: every other case is asked with what is tested first. */
const isTestedAt = (at: number) => (at % 2 === 1) !== (Math.floor(at / 2) % 2 === 1);
const ran = (intent: string) => ({ state: "ran", isNoticeDue: false, isKeyUnreadable: false, decision: { intent } });

const sse = (text: string) =>
  new Response(
    `data: ${JSON.stringify({ choices: [{ delta: { content: text }, finish_reason: "stop" }] })}\n\n` +
      `data: ${JSON.stringify({ choices: [], usage: { prompt_tokens: 100, completion_tokens: 10 } })}\n\ndata: [DONE]\n\n`,
  ).body;

/** `answer` gets the number of the request, from 0; a number is an HTTP status. */
function rig(answer: (at: number, body: string) => string | number = () => "alpha and beta") {
  const requests: ProviderRequest[] = [];
  const usage: UsageRecord[] = [];
  let stored: EvalRun | null = null;
  const evals: Evals = {
    begin: async (run) => {
      stored = { ...run, id: "run-1", startedAt: 0, finishedAt: null, cases: [] };
      return "run-1";
    },
    question: vi.fn(async () => "eval-turn"),
    save: async (_, evalCase: EvalCase) => void stored!.cases.push(evalCase),
    end: async () => void (stored!.cases.length === stored!.caseCount && (stored!.finishedAt = 1)),
    latest: async () => stored,
  };
  const brain = {
    run: vi.fn(async () => ran("code_edit") as unknown as BrainOutcome),
    rewrite: vi.fn(async () => null as unknown),
    answerHere: vi.fn(async () => null as unknown),
    decideRewrite: vi.fn(async () => {}),
    cancel: vi.fn(async () => {}),
  };
  const deps: EvalDeps = {
    evals,
    brain: brain as unknown as Brain,
    client: async (request) => {
      const reply = answer(requests.push(request) - 1, request.body!);
      return typeof reply === "number" ? { status: reply, body: null } : { status: 200, body: sse(reply) };
    },
    addUsage: async (record) => void usage.push(record),
    refusalOf: async () => null,
    pause: vi.fn(async () => {}),
    log: { error: () => {} },
  };
  const controller = new AbortController();
  const run = (suite: Suite, dataset: Dataset, onCase = () => {}) =>
    runEval({ suite, dataset, route, signal: controller.signal }, deps, onCase);
  return { requests, usage, brain, deps, controller, run, stored: () => stored! };
}

test("TC-BRAIN-018_fifty_cases_are_split_into_better_same_and_worse", async () => {
  // 20 better, 25 the same, 5 worse.
  const r = rig((at) => {
    const [index, isTested] = [Math.floor(at / 2), isTestedAt(at)];
    if (index < 20) return isTested ? "alpha and beta" : "alpha";
    if (index < 45) return "alpha";
    return isTested ? "neither" : "beta";
  });

  expect(await r.run("brain", setOf(50))).toBeNull();

  const report = reportOf(r.stored());
  expect(r.stored().finishedAt).not.toBeNull();
  expect(report).toMatchObject({ better: 20, same: 25, worse: 5, scoredCount: 50, brainCount: 50, isEnough: true });
  expect(report.base).toMatchObject({ score: 0.5, tokens: 50 * 110, costUsdMicros: 50 * 120 });
  expect(report.tested.score).toBeCloseTo(0.65);
  expect(r.brain.run).toHaveBeenCalledTimes(50);
});

test("TC-BRAIN-036_a_run_cut_after_20_of_50_says_so_and_keeps_them", async () => {
  const r = rig();
  let count = 0;

  const end = await r.run("brain", setOf(50), () => ++count === 20 && r.controller.abort());

  expect(end).toBe(STOPPED);
  expect(r.stored().finishedAt).toBeNull();
  expect(unfinishedText(r.stored())).toBe(
    "รันชุดประเมินไม่จบ (ทำได้ 20 จาก 50 ข้อ) — ลองรันใหม่ ผลบางส่วนถูกเก็บไว้แล้ว",
  );
  expect(reportOf(r.stored())).toMatchObject({ scoredCount: 20, isEnough: false });
});

test(
  "TC-CTX-021_thirty_cases_give_both_scores_and_their_difference",
  async () => {
    const { version, cases } = await loadDataset("context");
    const dataset = { version, cases: cases.slice(0, 30) };
    const r = rig((at) => (isTestedAt(at) ? "LD-7291" : "LD-7291 and 350"));

    expect(await r.run("context", dataset)).toBeNull();

    const sizeOf = (isTested: boolean) =>
      r.requests.filter((_, at) => isTestedAt(at) === isTested).map((request) => request.body!.length);
    const whole = sizeOf(false);
    const report = reportOf(r.stored());
    expect(report).toMatchObject({ scoredCount: 30, isEnough: true });
    expect(report.base.score).toBeCloseTo(2 / 30);
    expect(report.tested.score).toBeCloseTo(1 / 30);
    expect(report.difference).toBeCloseTo(-100 / 30);
    // Everything, or only what was selected; nothing else differs, so Mini Brain has no part in it.
    expect(sizeOf(true).filter((size, i) => size >= whole[i])).toEqual([]);
    expect(r.brain.run).not.toHaveBeenCalled();
  },
  LONG_MS,
);

test("TC-CTX-050_29_cases_give_no_pass_and_say_that_30_are_needed", async () => {
  const r = rig();

  await r.run("context", setOf(29));

  const report = reportOf(r.stored());
  const text = tooFewText(r.stored(), report.scoredCount);
  expect(report.isEnough).toBe(false);
  expect(text).toContain("อย่างน้อย 30 ข้อ");
  expect(text).not.toContain("ผ่าน");
});

test("TC-BRAIN-018_49_cases_are_too_few_and_50_are_needed", async () => {
  const r = rig();

  await r.run("brain", setOf(49));

  const report = reportOf(r.stored());
  const text = tooFewText(r.stored(), report.scoredCount);
  expect(report.isEnough).toBe(false);
  expect(text).toContain("อย่างน้อย 50 ข้อ");
  expect(text).not.toContain("ผ่าน");
});

test("FR-BRAIN-14_a_failed_question_neither_ends_the_run_nor_counts_as_wrong", async () => {
  const r = rig((at) => (at === 2 ? 400 : "alpha and beta"));

  expect(await r.run("brain", setOf(3))).toBeNull();

  const { cases } = r.stored();
  expect(cases).toHaveLength(3);
  expect(cases[1].tested).toMatchObject({ score: null, errorCode: expect.any(String) });
  const report = reportOf(r.stored());
  expect(report).toMatchObject({ scoredCount: 2, failedCount: 1, same: 2, base: { score: 1 } });
  // Compared over the same two cases; the third one's answer was paid for all the same.
  expect([report.base.tokens, report.tested.tokens]).toEqual([220, 220]);
  expect(report.spent).toMatchObject({ tokens: 550, costUsdMicros: 5 * 120 });
});

test("FR-BRAIN-14_an_error_that_may_pass_is_tried_once_more_after_a_wait", async () => {
  const r = rig((at) => (at === 0 ? 429 : "alpha and beta"));

  await r.run("brain", setOf(1));

  expect(r.requests).toHaveLength(3);
  expect(r.deps.pause).toHaveBeenCalledTimes(1);
  expect(r.stored().cases[0].base).toMatchObject({ score: 1, errorCode: null, tokensIn: 100 });
});

test("FR-BRAIN-14_both_sides_are_tried_twice_and_no_more", async () => {
  const r = rig(() => 429);

  await r.run("brain", setOf(1));

  expect(r.requests).toHaveLength(4);
  const [{ base, tested }] = r.stored().cases;
  expect([base.errorCode, tested.errorCode]).toEqual(["rate_limited", "rate_limited"]);
});

test("FR-BRAIN-14_stop_ends_the_wait_too", async () => {
  const r = rig(() => 429);
  r.deps.pause = undefined;
  setTimeout(() => r.controller.abort(), 100);

  expect(await r.run("brain", setOf(1))).toBe(STOPPED);

  expect(r.requests).toHaveLength(1);
});

/** A client that fails with `isDead`, or with what it returns, for the cases it names. */
function deadRig(isDead: (caseAt: number) => boolean | "timeout") {
  const r = rig();
  const { client } = r.deps;
  r.deps.client = async (request) => {
    const end = isDead(r.stored().cases.length);
    if (end === "timeout") return { status: 408, body: null };
    if (end) throw new Error("no route");
    return client(request);
  };
  return r;
}

test("FR-BRAIN-14_a_dead_endpoint_ends_the_run_after_three_cases_and_keeps_them", async () => {
  const r = deadRig((at) => at > 0);

  expect(await r.run("brain", setOf(55))).toBe(UNREACHABLE);

  expect(r.stored().cases).toHaveLength(4);
  expect(r.stored().cases[3].base.errorCode).toBe("unreachable");
  expect(r.stored().finishedAt).toBeNull();
});

test("FR-BRAIN-14_an_endpoint_that_hangs_ends_the_run_after_three_cases_too", async () => {
  const r = deadRig((at) => (at === 2 ? true : at > 0 && "timeout"));

  expect(await r.run("brain", setOf(55))).toBe(UNREACHABLE);

  const ends = r.stored().cases.map(({ base, tested }) => [base.errorCode, tested.errorCode]);
  expect(ends).toEqual([null, "timeout", "unreachable", "timeout"].map((end) => [end, end]));
  expect(UNREACHABLE).toContain("ไม่ตอบ");
});

test("FR-BRAIN-14_an_endpoint_that_comes_back_does_not_end_the_run", async () => {
  const r = deadRig((at) => at % 3 !== 2);

  expect(await r.run("brain", setOf(9))).toBeNull();
});

test("FR-BRAIN-14_every_other_case_is_asked_with_mini_brain_first", async () => {
  const r = rig();
  const askedBefore: number[] = [];
  r.brain.run.mockImplementation(async () => {
    askedBefore.push(r.requests.length);
    return ran("code_edit") as unknown as BrainOutcome;
  });

  await r.run("brain", setOf(4));

  expect(askedBefore).toEqual([1, 2, 5, 6]);
});

test("FR-BRAIN-14_a_question_that_mini_brain_was_unsure_of_was_looked_at", async () => {
  const r = rig();
  const outcome = (reason: string) => ({ state: "skipped", decision: { reason } }) as unknown as BrainOutcome;
  r.brain.run.mockResolvedValueOnce(outcome("abstain")).mockResolvedValueOnce(outcome("timeout"));

  await r.run("brain", setOf(2));

  expect(r.stored().cases.map((c) => c.tested.isBrainUsed)).toEqual([true, false]);
});

test("FR-BRAIN-14_a_run_is_in_no_chat_and_its_money_is_counted", async () => {
  const r = rig();

  await r.run("brain", setOf(2));

  expect(r.requests).toHaveLength(4);
  expect(r.requests.filter((q) => q.turnId !== undefined || q.conversationId !== undefined)).toEqual([]);
  expect(r.usage.map((u) => [u.kind, u.turnId, u.conversationId, u.tokensIn])).toEqual(
    Array(4).fill(["compare", undefined, undefined, 100]),
  );
});

test("FR-BRAIN-14_what_mini_brain_puts_more_clearly_or_answers_itself_is_what_counts", async () => {
  const r = rig((_, body) => (body.includes("clearer") ? "alpha and beta" : "alpha"));
  r.brain.rewrite.mockResolvedValueOnce({ original: "", rewritten: "clearer", isAuto: false });
  r.brain.run.mockResolvedValue(ran("question") as unknown as BrainOutcome);
  r.brain.answerHere.mockResolvedValueOnce({ text: "alpha, beta", confidence: 1, min: 0.9 });

  await r.run("brain", setOf(2));

  const [rewritten, answered] = r.stored().cases;
  expect([rewritten.base.score, rewritten.tested.score]).toEqual([0.5, 1]);
  expect(answered.tested).toMatchObject({ score: 1, tokensIn: 0, tokensOut: 0, costUsdMicros: 0 });
  // The model was not asked for the last one.
  expect(r.requests).toHaveLength(3);
});

test("FR-BRAIN-14_both_ways_get_what_is_remembered", async () => {
  const r = rig();
  const dataset = setOf(1);
  dataset.cases[0].memory = ["The port is 8443."];

  await r.run("brain", dataset);

  expect(r.requests.map((q) => q.body!.includes("8443"))).toEqual([true, true]);
});

test("FR-BRAIN-14_a_model_that_may_no_longer_be_asked_ends_the_run_before_the_next_question", async () => {
  const r = rig();
  let asked = 0;
  r.deps.refusalOf = async () => (++asked > 3 ? "local only" : null);

  expect(await r.run("brain", setOf(50))).toBe("local only");

  expect(r.requests).toHaveLength(3);
  expect(r.stored().cases).toHaveLength(1);
});

test("FR-BRAIN-14_the_cost_is_estimated_or_said_to_be_unknown", () => {
  const input = { suite: "brain" as const, dataset: setOf(50), route };

  const known = estimateOf(input);
  const unknown = estimateOf({ ...input, route: { ...route, priceInMicros: null, priceOutMicros: null } });

  expect(known).toMatchObject({ requestCount: 100, isTooLong: false });
  expect(known.costUsdMicros).toBeGreaterThan(100 * 300 * 2);
  expect(unknown.costUsdMicros).toBeNull();
});

test(
  "FR-CTX-19_a_model_that_takes_too_little_is_known_before_the_run",
  async () => {
    const input = { suite: "context" as const, dataset: await loadDataset("context") };

    expect(estimateOf({ ...input, route }).isTooLong).toBe(false);
    expect(estimateOf({ ...input, route: { ...route, contextWindow: 8_000 } }).isTooLong).toBe(true);
  },
  LONG_MS,
);

test(
  "FR-BRAIN-03_FR-CTX-19_what_was_selected_holds_what_mini_brain_adds_back_when_that_is_on",
  async () => {
    const { version, cases } = await loadDataset("context");
    const dataset = { version, cases: cases.slice(0, 4) };
    const r = rig();
    const context = vi.fn(async (_: string, offer: ContextOffer) => [offer.turns[0].id]);
    r.deps.brain.context = context;
    const input = { suite: "context" as const, dataset, route };

    await r.run("context", dataset);
    const sizes = r.requests.map((request) => request.body!.length);
    expect(context).not.toHaveBeenCalled();
    await runEval({ ...input, signal: r.controller.signal, isBrainPicking: true }, r.deps, () => {});

    const more = r.requests.slice(8).map((request, at) => request.body!.length - sizes[at]);
    expect(more.map((n) => n > 0)).toEqual([0, 1, 2, 3, 4, 5, 6, 7].map(isTestedAt));
    expect(context).toHaveBeenCalledTimes(4);
    expect(r.brain.rewrite).not.toHaveBeenCalled();
    expect(reportOf(r.stored()).brainCount).toBe(4);
    // What it may add is paid for, so it is in the sum the user agrees to.
    expect(estimateOf({ ...input, isBrainPicking: true }).tokens).toBeGreaterThan(estimateOf(input).tokens);
  },
  LONG_MS,
);
