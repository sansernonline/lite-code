import { afterEach, expect, test, vi } from "vitest";
import type { Dataset } from "../../core/eval/datasets";
import type { Connection } from "../../core/providers/connections/types";
import { setup } from "../chat/live/tool-rig";

const dataset = (count: number): Dataset => ({
  version: "D-T v1",
  cases: Array.from({ length: count }, (_, i) => ({
    id: `t-${i + 1}`,
    question: "q",
    facts: [["alpha"]],
    before: [],
    memory: [],
  })),
});
afterEach(() => vi.restoreAllMocks());

function rig(count = 3) {
  const s = setup();
  s.fake.provider.pieces = ["alpha"];
  const { evals } = s.chats;
  const start = (route = s.route) => evals.start({ suite: "brain", dataset: dataset(count), route });
  const ended = () => vi.waitFor(() => expect(evals.store.get().running).toBeNull());
  return { ...s, evals, start, ended };
}

test("FR-BRAIN-14_a_run_leaves_no_chat_memory_or_step_behind_and_its_money_is_counted", async () => {
  const { fake, start, ended } = rig();

  start();
  await ended();

  const names = ["conversation_create", "turn_begin", "message_save", "turn_trace_save", "memory_write", "tool_list"];
  expect(names.flatMap((name) => fake.named(name))).toEqual([]);
  expect(fake.named("usage_record_add").map((a) => a.record.kind)).toEqual(Array(6).fill("compare"));
  expect(fake.evals[0].cases).toHaveLength(3);
  expect(fake.evals[0].finishedAt).not.toBeNull();
});

test("FR-BRAIN-14_stop_ends_the_question_that_is_being_asked", async () => {
  const { fake, evals, start } = rig();
  fake.provider.isHeld = true;
  start();
  await vi.waitFor(() => expect(fake.named("provider_request")).toHaveLength(1));

  await evals.stop();

  expect(evals.store.get().running).toBeNull();
  expect(evals.store.get().notices.brain).toContain("หยุดก่อนจบข้อแรก");
  expect(fake.named("provider_cancel")).toHaveLength(1);
  expect(fake.named("provider_request")).toHaveLength(1);
  // What was asked is paid for, also when it was stopped.
  expect(fake.named("usage_record_add")).toHaveLength(1);
  expect(fake.named("eval_run_end")).toHaveLength(1);
});

test.each(["stopEverything", "pause"] as const)("FR-BRAIN-14_%s_stops_a_run_too", async (way) => {
  const { fake, chats, start, ended } = rig();
  fake.provider.isHeld = true;
  start();
  await vi.waitFor(() => expect(fake.named("provider_request")).toHaveLength(1));

  await chats[way]();
  await ended();

  expect(fake.named("provider_request")).toHaveLength(1);
});

test("FR-BRAIN-14_CON-02_nothing_leaves_a_workspace_of_local_models_only", async () => {
  const { fake, evals, route, start, ended } = rig();
  fake.provider.isLocalOnly = true;
  const connection: Connection = { ...route.connection, dataRoute: "direct" };

  start({ ...route, connection, dataRoute: "direct" });
  await ended();

  expect(fake.named("provider_request")).toEqual([]);
  expect(evals.store.get().notices.brain).not.toBe("");
});

test("FR-BRAIN-14_a_result_that_cannot_be_stored_ends_the_run_and_is_told", async () => {
  const { fake, evals, start, ended } = rig();
  fake.fail.eval_case_save = "db_failed";

  start();
  await ended();

  expect(evals.store.get().notices.brain).toContain("บันทึกผลลงเครื่องไม่สำเร็จ");
  expect(fake.named("provider_request")).toHaveLength(2);
});

test("FR-BRAIN-14_a_run_stopped_after_a_case_leaves_the_words_to_its_result", async () => {
  const { fake, evals, start, ended } = rig(50);
  evals.store.subscribe(() => {
    const { running } = evals.store.get();
    if (running?.count === 1 && !running.isStopping) void evals.stop();
  });

  start();
  await ended();

  expect(fake.evals[0].cases).toHaveLength(1);
  expect(evals.store.get().notices.brain).toBe("");
});

test("FR-BRAIN-14_one_run_at_a_time", async () => {
  const { fake, start, ended } = rig();

  start();
  start();
  await ended();

  expect(fake.named("eval_run_begin")).toHaveLength(1);
});
