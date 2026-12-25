import { describe, expect, it } from "vitest";
import { modelChoices } from "../../../core/chat/models";
import { storedConnection } from "../../../core/providers/connections/stored";
import { chooseModel, createModelMemory } from "./model-choice";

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
const both = modelChoices([cloud, local], { c: ["big"], l: ["llama3"] });
const cloudOnly = modelChoices([cloud], { c: ["big"] });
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
    const twins = modelChoices([cloud, local], { c: ["llama3"], l: ["llama3"] });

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
    const sameName = modelChoices([cloud], { c: ["llama3"] });

    expect(chooseModel(sameName, { lastLabel: "llama3", isLastLocal: true }).choice).toBeUndefined();
  });

  it("asks when nothing tells where the last answer was written", () => {
    const sameName = modelChoices([cloud], { c: ["llama3"] });

    expect(chooseModel(sameName, { lastLabel: "llama3" })).toEqual({ choice: undefined, missing: "llama3" });
    expect(chooseModel(sameName, { lastLabel: "llama3", isLastLocal: false }).choice).toBeDefined();
  });
});
