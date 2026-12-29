import { describe, expect, it } from "vitest";
import { modelChoices } from "../../../core/chat/models";
import { storedConnection } from "../../../core/providers/connections/stored";
import { runsElsewhere, runsHere } from "../../../core/providers/connections/test-helpers";
import { chooseModel, chooserOf, createModelMemory, isWrittenHere, missingNote } from "./model-choice";

const connection = (id: string, name: string, dataRoute: "on_device" | "third_party") =>
  storedConnection(
    {
      id,
      name,
      dialect: "openai_compat",
      baseUrl: dataRoute === "on_device" ? "http://localhost:11434/v1" : "https://api.example.com/v1",
      presetId: null,
      dataRoute,
      status: "ready",
      hasSecret: false,
      secretHint: null,
    },
    [],
  );
const cloud = connection("c", "Cloud", "third_party");
const local = connection("l", "Local", "on_device");
const both = modelChoices([cloud, local], { c: runsElsewhere("big"), l: runsHere("llama3") });
const cloudOnly = modelChoices([cloud], { c: runsElsewhere("big") });
const llama = { id: "l\nllama3", label: "llama3" };

describe("FR-MDL-06_NFR-SEC_13b_the_chosen_model_never_changes_by_itself", () => {
  it("takes the first model only when nothing was ever picked", () => {
    expect(chooseModel(both, {}).choice?.route.model).toBe("big");
  });

  it("keeps the remembered model", () => {
    expect(chooseModel(both, { picked: llama }).choice?.route.model).toBe("llama3");
  });

  it("chooses nothing and names the model when the remembered one is not available", () => {
    expect(chooseModel(cloudOnly, { picked: llama })).toEqual({ choice: undefined, missing: "llama3" });
  });

  it("goes by the model that last answered the chat when the chat has no choice of its own", () => {
    const state = { picked: { id: "c\nbig", label: "big" }, lastLabel: "llama3" };

    expect(chooseModel(both, state).choice?.route.connection.id).toBe("l");
    expect(chooseModel(cloudOnly, state)).toEqual({ choice: undefined, missing: "llama3" });
  });

  it("prefers this machine when two connections have the model that answered", () => {
    const twins = modelChoices([cloud, local], { c: runsElsewhere("llama3"), l: runsHere("llama3") });

    expect(chooseModel(twins, { lastLabel: "llama3" }).choice?.route.connection.id).toBe("l");
  });
});

describe("FR-CTX-15_13b_the_choice_is_remembered_per_chat_across_starts", () => {
  const storage = () => {
    const items = new Map<string, string>();
    return { getItem: (k: string) => items.get(k) ?? null, setItem: (k: string, v: string) => void items.set(k, v) };
  };

  it("gives each chat its own and new chats the last one picked", () => {
    const disk = storage();
    createModelMemory(disk).remember("chat-1", llama);
    createModelMemory(disk).remember("chat-2", { id: "c\nbig", label: "big" });

    const reopened = createModelMemory(disk);

    expect(reopened.of("chat-1")).toEqual(llama);
    expect(reopened.last()?.label).toBe("big");
    expect(reopened.of("chat-3")).toBeUndefined();
  });

  it("keeps a bounded number of chats and survives a damaged entry", () => {
    const disk = storage();
    disk.setItem("ui.chatModels", "not json");
    const memory = createModelMemory(disk);

    for (let i = 0; i < 250; i++) memory.remember(`chat-${i}`, llama);

    expect(memory.of("chat-0")).toBeUndefined();
    expect(memory.of("chat-249")).toEqual(llama);
  });
});

describe("NFR-SEC_13b_a_chat_answered_on_this_machine_stays_here", () => {
  it("does not take a cloud model of the same name for it", () => {
    const sameName = modelChoices([cloud], { c: runsElsewhere("llama3") });

    expect(chooseModel(sameName, { lastLabel: "llama3", isLastLocal: true }).choice).toBeUndefined();
  });

  it("asks when nothing tells where the last answer was written", () => {
    const sameName = modelChoices([cloud], { c: runsElsewhere("llama3") });

    expect(chooseModel(sameName, { lastLabel: "llama3" })).toEqual({ choice: undefined, missing: "llama3" });
    expect(chooseModel(sameName, { lastLabel: "llama3", isLastLocal: false }).choice).toBeDefined();
  });
});

describe("FR-CONN-06_15d_a_model_that_ollama_runs_on_its_servers_in_a_chat", () => {
  const cloudInOllama = modelChoices([local], { l: [...runsHere("llama3"), ...runsElsewhere("gpt-oss:120b-cloud")] });

  it("stays the model of a chat that remembered it, and is not said to be on this machine", () => {
    const own = { id: "l\ngpt-oss:120b-cloud", label: "gpt-oss:120b-cloud" };

    const { choice, missing } = chooseModel(cloudInOllama, { own, lastLabel: "llama3" });

    expect(choice).toMatchObject({ id: own.id, route: { dataRoute: "third_party", priceInMicros: null } });
    expect(missing).toBeUndefined();
  });

  it("is not taken for a chat whose last model of that name ran here", () => {
    const moved = modelChoices([local], { l: runsElsewhere("llama3") });

    expect(chooseModel(moved, { lastLabel: "llama3" })).toEqual({ choice: undefined, missing: "llama3" });
  });

  it.each([
    [0, undefined],
    [null, undefined],
    [12, false],
  ])("reads a cost of %s as written here: %s", (cost, isHere) => {
    expect(isWrittenHere(cost)).toBe(isHere);
  });
});

describe("FR-CTX-15_15d_77_a_chat_that_came_without_its_model", () => {
  const openai = modelChoices([cloud], { c: runsElsewhere("gpt-5") });

  it("15e_84_asks_when_the_price_is_unknown_the_local_connection_may_have_been_removed", () => {
    const isLastLocal = isWrittenHere(null);

    expect(chooseModel(openai, { lastLabel: "gpt-5", isLastLocal })).toEqual({ choice: undefined, missing: "gpt-5" });
  });

  it("goes on with the only model of that name when the answer had a price", () => {
    const isLastLocal = isWrittenHere(12);

    expect(chooseModel(openai, { lastLabel: "gpt-5", isLastLocal }).choice?.route.model).toBe("gpt-5");
  });

  it("asks when two connections offer that name", () => {
    const other = connection("d", "Other", "third_party");
    const two = modelChoices([cloud, other], { c: runsElsewhere("gpt-5"), d: runsElsewhere("gpt-5") });

    expect(chooseModel(two, { lastLabel: "gpt-5", isLastLocal: false }).choice).toBeUndefined();
  });

  it.each([0, null, undefined])("does not guess from a cost of %s", (cost) => {
    expect(isWrittenHere(cost)).toBeUndefined();
  });

  it("asks to confirm a model that is there and only says unavailable of one that is not", () => {
    expect(missingNote(openai, { lastLabel: "gpt-5" }, "gpt-5")).toContain("แชตนี้เคยใช้ gpt-5");
    expect(missingNote(openai, { lastLabel: "gpt-4" }, "gpt-4")).toContain("ใช้ไม่ได้ตอนนี้");
    expect(missingNote(openai, { own: { id: "x", label: "gpt-5" } }, "gpt-5")).toContain("ใช้ไม่ได้ตอนนี้");
  });
});

describe("FR-EASE-03_who_chose_the_model", () => {
  const byUser = { ...llama, by: "user" as const };

  it("says the user for a pick in the chat, also after a restart", () => {
    const disk = new Map<string, string>();
    const storage = { getItem: (k: string) => disk.get(k) ?? null, setItem: (k: string, v: string) => disk.set(k, v) };
    createModelMemory(storage).remember("chat-1", llama, "user");

    expect(chooserOf({ own: createModelMemory(storage).of("chat-1") }, false)).toBe("user");
  });

  it("says the user for a pick on the new chat screen that was not sent yet", () => {
    const disk = new Map<string, string>();
    const storage = { getItem: (k: string) => disk.get(k) ?? null, setItem: (k: string, v: string) => disk.set(k, v) };
    createModelMemory(storage).remember(null, llama, "user");

    expect(chooserOf({ picked: createModelMemory(storage).last() }, true)).toBe("user");
  });

  it("says carried over when the last pick was of another chat", () => {
    expect(chooserOf({ picked: byUser }, true)).toBe("carried");
  });

  it("says the system when nobody picked", () => {
    expect(chooserOf({}, true)).toBe("system");
    expect(chooserOf({ picked: { ...llama, by: "system" } }, true)).toBe("system");
    expect(chooserOf({ lastLabel: "llama3", picked: byUser }, false)).toBe("system");
  });

  it("says nothing for a choice kept before this was recorded", () => {
    expect(chooserOf({ own: llama }, false)).toBeUndefined();
    expect(chooserOf({ picked: llama }, true)).toBeUndefined();
  });
});

describe("FR-EASE-03_only_a_pick_changes_the_last_pick", () => {
  const big = { id: "c\nbig", label: "big" };
  const memoryOf = () => {
    const disk = new Map<string, string>();
    return createModelMemory({ getItem: (k) => disk.get(k) ?? null, setItem: (k, v) => void disk.set(k, v) });
  };

  it("is not overwritten by a send in an earlier chat", () => {
    const memory = memoryOf();
    memory.remember("chat-1", llama, "user");
    memory.remember("chat-2", big, "user");

    memory.sent("chat-1", llama, "user");

    expect(memory.last()?.id).toBe(big.id);
  });

  it("keeps a pick of the new chat screen that was not sent yet", () => {
    const memory = memoryOf();
    memory.remember(null, big, "user");

    memory.sent("chat-1", llama, "system");

    expect(chooserOf({ picked: memory.last() }, true)).toBe("user");
    expect(memory.last()?.id).toBe(big.id);
  });

  it("is carried over once the new chat was sent", () => {
    const memory = memoryOf();
    memory.remember(null, big, "user");

    memory.used();

    expect(chooserOf({ picked: memory.last() }, true)).toBe("carried");
  });
});
