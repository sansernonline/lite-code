import { describe, expect, it } from "vitest";
import { fakeCore } from "../../../core/chat/fake-core";
import { modelChoices } from "../../../core/chat/models";
import { runsHere } from "../../../core/providers/connections/test-helpers";
import { storedConnection } from "../../../core/providers/connections/stored";
import { createChats, type SendInput } from "./chat-store";
import { lastOfModel, summarizerOf } from "./model-choice";
import { threadView, withSwitchTo } from "./thread-view";

const connection = storedConnection(
  {
    id: "conn-1",
    name: "Ollama",
    dialect: "openai_compat",
    baseUrl: "http://localhost:11434/v1",
    presetId: "ollama",
    dataRoute: "on_device",
    status: "ready",
    hasSecret: false,
    secretHint: null,
  },
  [],
);
const route = modelChoices([connection], { "conn-1": runsHere("llama3") })[0].route;
const TEXT = "ตอบเองโดยไม่เรียกโมเดลใหญ่: “PostgreSQL 16”";

function setup({ intent = "question", state = "ran" } = {}) {
  const fake = fakeCore();
  fake.brain.outcome = { state, isNoticeDue: false, isKeyUnreadable: false, decision: { reason: null, intent } };
  fake.brain.answer = { text: TEXT, confidence: 0.94, min: 0.8 };
  const chats = createChats(fake.core);
  const send = (input: Partial<SendInput> = {}) =>
    chats.send({ chatId: null, text: "ใช้ฐานข้อมูลอะไร", route, ...input }, () => {});
  const chatId = () => fake.conversations[0].id;
  const thread = () => chats.store.get().threads[chatId()];
  return { fake, chats, send, chatId, thread };
}

describe("FR-BRAIN-13_mini_brain_answers_from_memory", () => {
  it("TC-BRAIN-016_sends_nothing_and_says_who_answered", async () => {
    const { fake, chats, send, chatId, thread } = setup();

    await send();

    expect(fake.named("provider_request")).toHaveLength(0);
    const shown = threadView(thread().rows, null).at(-1);
    expect(shown).toMatchObject({ kind: "ai", text: TEXT, modelLabel: "Mini Brain", status: "complete" });
    expect(shown).toHaveProperty("brainAnswer.confidence", 0.94);
    expect(chats.store.get().rounds[chatId()]).toMatchObject({ state: "done", modelLabel: "Mini Brain" });
    // Only the empty place of the answer went through the ordinary way.
    expect(fake.named("message_save")).toHaveLength(1);
    expect(fake.named("turn_trace_save")[0].trace).toMatchObject({
      routingRule: "Mini Brain ตอบเอง (ความมั่นใจ 0.94 ≥ เกณฑ์ 0.80)",
      destinations: ["ในเครื่อง · ไม่ใช้บัญชี"],
      status: "done",
    });
  });

  it("FR-BRAIN-15_says_what_the_model_would_have_been_sent_and_its_price", async () => {
    const { fake, send, chatId } = setup();
    const priced = { ...route, priceInMicros: 3_000_000, priceOutMicros: null };

    await send({ route: priced });
    await send({ route: priced, chatId: chatId() });

    const [first, second] = fake.named("brain_answer_here").map((asked) => asked.large);
    // 16 Thai letters at 1.5 a token.
    expect(first).toEqual({ tokensIn: 11, priceInMicros: 3_000_000, priceOutMicros: null });
    expect(second.tokensIn).toBeGreaterThan(22);
  });

  it("asks the model when that is wanted, and not Mini Brain again", async () => {
    const { fake, send, chatId, thread } = setup();
    await send();
    const questionId = thread().rows[0].id;

    await send({ chatId: chatId(), text: "", job: { kind: "regenerate", questionId } });

    expect(fake.named("provider_request")).toHaveLength(1);
    expect(fake.named("brain_answer_here")).toHaveLength(1);
  });

  it("is not a change of the chat's model", async () => {
    const { send, thread } = setup();
    await send();

    const shown = threadView(thread().rows, null);

    expect(withSwitchTo(shown, "llama3")).toEqual(shown);
    expect(shown.filter((m) => m.kind === "switch")).toHaveLength(0);
  });

  it("leaves the chat with the model it had", async () => {
    const { fake, send, chatId, thread } = setup();
    const choices = modelChoices([connection], { "conn-1": runsHere("llama3") });
    fake.brain.answer = null;
    await send();
    fake.brain.answer = { text: TEXT, confidence: 0.94, min: 0.8 };
    await send({ chatId: chatId() });

    expect(thread().rows.at(-1)!.modelLabel).toBe("Mini Brain");
    expect(lastOfModel(thread().rows)?.modelLabel).toBe("llama3");
    expect(summarizerOf(thread().rows, choices)?.route.model).toBe("llama3");
  });

  it("does not answer the typed words when others were chosen", async () => {
    const { fake, send } = setup();
    fake.brain.proposal = { original: "มันใช้อะไร", rewritten: "ระบบร้านใช้อะไร", isAuto: true };

    await send({ text: "มันใช้อะไร" });

    expect(fake.named("brain_answer_here")).toHaveLength(0);
    expect(fake.named("provider_request")).toHaveLength(1);
  });

  it("says who answered, and uses no account, also when the chat cannot be read again", async () => {
    const { fake, chats, send, chatId, thread } = setup();
    fake.fail.message_list = "db_failed";

    await send();

    expect(thread().notice).toContain("อ่านจากเครื่องกลับมาไม่ได้");
    expect(threadView(thread().rows, null).at(-1)).toHaveProperty("brainAnswer.confidence", 0.94);
    expect(lastOfModel(thread().rows)).toBeUndefined();
    expect(chats.store.get().rounds[chatId()].account).toBe("ในเครื่อง");
  });

  it("TC-BRAIN-017_goes_to_the_model_when_there_is_no_answer", async () => {
    const { fake, send, thread } = setup();
    fake.brain.answer = null;

    await send();

    expect(fake.named("provider_request")).toHaveLength(1);
    expect(threadView(thread().rows, null).at(-1)).toMatchObject({ modelLabel: route.modelLabel });
  });

  it("is not asked of other work, a skipped step, or a message sent raw", async () => {
    for (const [options, input] of [
      [{ intent: "code_edit" }, {}],
      [{ state: "skipped" }, {}],
      [{}, { isDirect: true }],
      [{}, { noticeKey: "home" }],
    ] as const) {
      const { fake, send } = setup(options);
      await send(input);
      expect(fake.named("brain_answer_here")).toHaveLength(0);
      expect(fake.named("provider_request")).toHaveLength(1);
    }
  });

  it("keeps an answer that was stored just as the user pressed stop", async () => {
    const { fake, chats, send, chatId, thread } = setup();
    const { invoke } = fake.core;
    fake.core.invoke = (async (command: string, args?: Record<string, unknown>) => {
      const made = await invoke(command, args!);
      if (command === "brain_answer_here") chats.stop(chatId());
      return made;
    }) as typeof invoke;

    await send();

    expect(fake.named("provider_request")).toHaveLength(0);
    expect(thread().notice).toBe("");
    expect(threadView(thread().rows, null).at(-1)).toMatchObject({ text: TEXT, status: "complete" });
  });
});
