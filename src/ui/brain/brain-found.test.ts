import { describe, expect, it } from "vitest";
import type { BrainConfig } from "../../core/brain/brain";
import type { Connection } from "../../core/providers/connections/types";
import { runsElsewhere, runsHere } from "../../core/providers/connections/test-helpers";
import type { ConnectionsState, Models } from "../connections/connections-store";
import { findModel } from "./brain-found";

const config = (change: Partial<BrainConfig> = {}): BrainConfig => ({
  enabled: true,
  timeoutMs: 800,
  idleUnloadMin: 5,
  answerMin: 0.95,
  connectionId: null,
  model: null,
  chatEnabled: null,
  isRewriteAuto: false,
  unconfirmedConnections: [],
  functions: { intent: true, rewrite: true, route: true, memory: true, risk: true, context: false },
  ...change,
});
const ready = (...ids: string[]): Models => ({ status: "ready", list: runsHere(...ids) });
const state = (models: Record<string, Models>, dataRoute = "on_device") =>
  ({
    load: "ready",
    items: Object.keys(models).map((id) => ({ id, dataRoute }) as Connection),
    models,
  }) as ConnectionsState;

describe("FR-BRAIN-11_the_model_mini_brain_can_use", () => {
  it.each(["ministral-3:3b", "mistralai/Ministral-3-3B"])("finds_the_default_as_the_core_does %s", (id) => {
    expect(findModel(config(), state({ a: ready("llama3", id) }))).toBe("found");
  });

  it("finds_none_when_the_lists_hold_no_default_model", () => {
    expect(findModel(config(), state({ a: ready("llama3"), b: { status: "failed" } }))).toBe("none");
  });

  it("does_not_count_a_model_that_is_not_on_this_machine", () => {
    expect(findModel(config(), state({ a: ready("ministral-3:3b") }, "direct"))).toBe("none");
  });

  it("counts_a_model_handed_to_lm_studio_on_this_machine", () => {
    const list = [{ id: "ministral-3:3b", place: "runtime" as const }];

    expect(findModel(config(), state({ a: { status: "ready", list } }))).toBe("found");
  });

  it("does_not_count_a_default_that_a_local_connection_runs_elsewhere", () => {
    const lists = state({ a: { status: "ready", list: runsElsewhere("ministral-3:3b") } });

    expect(findModel(config(), lists)).toBe("none");
    expect(findModel(config({ connectionId: "a", model: "ministral-3:3b" }), lists)).toBe("none");
  });

  it("does_not_count_a_default_on_an_unconfirmed_connection_unless_it_was_chosen", () => {
    const lists = state({ a: ready("ministral-3:3b") });
    const unconfirmedConnections = ["a"];

    expect(findModel(config({ unconfirmedConnections }), lists)).toBe("none");
    expect(findModel(config({ unconfirmedConnections, connectionId: "a", model: "ministral-3:3b" }), lists)).toBe(
      "found",
    );
  });

  it("finds_the_chosen_model_only_in_its_own_connection", () => {
    const lists = state({ a: ready("llama3"), b: ready("gemma") });

    expect(findModel(config({ connectionId: "a", model: "llama3" }), lists)).toBe("found");
    expect(findModel(config({ connectionId: "b", model: "llama3" }), lists)).toBe("none");
  });

  it("is_still_looking_while_a_list_is_read", () => {
    expect(findModel(config(), state({ a: { status: "loading" } }))).toBe("looking");
    expect(findModel(config(), { ...state({}), load: "loading" })).toBe("looking");
  });
});
