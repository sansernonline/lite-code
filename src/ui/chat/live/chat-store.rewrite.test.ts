import { describe, expect, it, vi } from "vitest";
import { fakeCore } from "../../../core/chat/fake-core";
import { modelChoices } from "../../../core/chat/models";
import { runsHere } from "../../../core/providers/connections/test-helpers";
import { storedConnection } from "../../../core/providers/connections/stored";
import { statusOfRound } from "../../home/run-view";
import { createChats, type SendInput } from "./chat-store";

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
const ORIGINAL = "ทำต่อ";
const REWRITTEN = "ทำต่อ\nหมายถึงที่บอกไว้ก่อนหน้านี้: “หน้าจองคิว”";

function setup({ isAuto = false, state = "ran", reason = null as string | null } = {}) {
  const fake = fakeCore();
  fake.brain.outcome = { state, isNoticeDue: false, isKeyUnreadable: false, decision: { reason } };
  fake.brain.proposal = { original: ORIGINAL, rewritten: REWRITTEN, isAuto };
  const chats = createChats(fake.core);
  const send = (input: Partial<SendInput> = {}) =>
    chats.send({ chatId: null, text: ORIGINAL, route, ...input }, () => {});
  const chatId = () => fake.conversations[0].id;
  const thread = () => chats.store.get().threads[chatId()];
  const asked = () => vi.waitFor(() => expect(thread().rewrite).toBeTruthy());
  const contents = (at = 0) => {
    const { body } = fake.named("provider_request")[at].request as { body: string };
    return (JSON.parse(body) as { messages: { content: string }[] }).messages.map((m) => m.content);
  };
  return { fake, chats, send, chatId, thread, asked, contents };
}

describe("FR-BRAIN-05_the_user_chooses_the_words", () => {
  it("TC-BRAIN-006_nothing_is_sent_while_the_choice_waits", async () => {
    const { fake, chats, send, chatId, thread, asked } = setup();
    const sending = send();
    await asked();

    expect(thread().rewrite).toEqual({ original: ORIGINAL, rewritten: REWRITTEN, isEditing: false });
    expect(fake.named("provider_request")).toHaveLength(0);
    expect(statusOfRound(false, chats.store.get().rounds[chatId()])).toBe("awaiting_decision");

    await chats.chooseWords(chatId(), "accept");
    await sending;
    expect(thread().rewrite).toBeNull();
  });

  it("TC-BRAIN-007_sends_the_original_alone_when_that_is_chosen", async () => {
    const { chats, send, chatId, asked, contents } = setup();
    const sending = send();
    await asked();

    await chats.chooseWords(chatId(), "reject");
    await sending;

    expect(contents().at(-1)).toBe(ORIGINAL);
    expect(contents().join()).not.toContain("หน้าจองคิว");
  });

  it("sends the adjusted words, and the same ones again as history", async () => {
    const { fake, chats, send, chatId, asked, contents } = setup();
    const sending = send();
    await asked();
    await chats.chooseWords(chatId(), "accept");
    await sending;
    expect(contents().at(-1)).toBe(REWRITTEN);
    fake.brain.proposal = null;

    await send({ chatId: chatId(), text: "ขอบคุณ" });

    expect(contents(1)).toContain(REWRITTEN);
    expect(contents(1)).not.toContain(ORIGINAL);
  });

  it("sends what the user made of it, and gives the message box its earlier words back", async () => {
    const { fake, chats, send, chatId, thread, asked, contents } = setup();
    const sending = send();
    await asked();
    chats.setDraft(chatId(), "ร่างอื่น");
    expect(chats.sendWords(chatId(), "x")).toBe(false);

    chats.editWords(chatId());
    expect(chats.store.get().drafts[chatId()]).toBe(REWRITTEN);
    expect(thread().rewrite?.isEditing).toBe(true);
    expect(chats.sendWords(chatId(), "  ")).toBe(false);
    expect(chats.sendWords(chatId(), " ทำหน้าจองคิวต่อ ")).toBe(true);
    await sending;

    expect(contents().at(-1)).toBe("ทำหน้าจองคิวต่อ");
    expect(fake.named("brain_rewrite_decide")).toEqual([
      { turnId: "turn-1", decision: "edit", editedText: "ทำหน้าจองคิวต่อ" },
    ]);
    expect(chats.store.get().drafts[chatId()]).toBe("ร่างอื่น");
  });

  it("sends the chosen words again when the answer is made again", async () => {
    const { fake, chats, send, chatId, thread, asked, contents } = setup();
    const sending = send();
    await asked();
    await chats.chooseWords(chatId(), "accept");
    await sending;
    const question = thread().rows.find((m) => m.role === "user")!;

    await send({ chatId: chatId(), job: { kind: "regenerate", questionId: question.id } });

    expect(fake.named("brain_rewrite")).toHaveLength(1);
    expect(contents(1)).toEqual(contents(0));
    expect(contents(1).at(-1)).toBe(REWRITTEN);
  });

  it("goes on with the first choice when another button is pressed while the standing yes is kept", async () => {
    const { chats, send, chatId, thread, asked, contents } = setup();
    const sending = send();
    await asked();

    const chosen = chats.chooseWords(chatId(), "accept", true);
    chats.editWords(chatId());
    await chosen;
    await sending;

    expect(thread().rewrite).toBeNull();
    expect(chats.store.get().drafts[chatId()] ?? "").toBe("");
    expect(contents().at(-1)).toBe(REWRITTEN);
  });

  it("says in the answer's place that it is the user's turn", async () => {
    const { chats, send, chatId, thread, asked } = setup();
    const sending = send();
    await asked();
    expect(thread().live?.isAwaited).toBe(true);

    await chats.chooseWords(chatId(), "reject");
    await vi.waitFor(() => expect(thread().live?.isAwaited).toBeFalsy());
    await sending;
  });

  it("keeps the choice waiting while another chat is open", async () => {
    const { fake, chats, send, chatId, thread, asked, contents } = setup();
    const sending = send();
    await asked();
    const waiting = chatId();
    fake.brain.proposal = null;

    await send({ text: "เรื่องอื่น" });

    expect(chats.store.get().threads[waiting].rewrite).toBeTruthy();
    expect(contents().at(-1)).toBe("เรื่องอื่น");
    fake.brain.proposal = { original: ORIGINAL, rewritten: REWRITTEN, isAuto: false };
    await chats.chooseWords(waiting, "accept");
    await sending;
    expect(contents(1).at(-1)).toBe(REWRITTEN);
    expect(thread()).toBeTruthy();
  });

  it.each(["stop", "import"])("sends nothing after a %s while the message is still being looked at", async (by) => {
    const { fake, chats, send, chatId, thread } = setup();
    let answer = (_: unknown) => {};
    const call = fake.core.invoke.bind(fake.core);
    fake.core.invoke = ((name: string, args: never) =>
      name === "brain_rewrite" ? new Promise((done) => (answer = done)) : call(name, args)) as typeof fake.core.invoke;
    const sending = send();
    await vi.waitFor(() => expect(thread()?.live).toBeTruthy());
    await new Promise((done) => setTimeout(done, 20));

    if (by === "stop") chats.stop(chatId(), Date.now() + 1000);
    else await chats.pause();
    answer({ original: ORIGINAL, rewritten: REWRITTEN, isAuto: true });
    await sending;

    expect(fake.named("provider_request")).toHaveLength(0);
    expect(thread()?.rewrite ?? null).toBeNull();
  });

  it("does not ask in a chat that takes every adjusted message", async () => {
    const { send, contents } = setup({ isAuto: true });

    await send();

    expect(contents().at(-1)).toBe(REWRITTEN);
  });

  it("keeps the standing yes when it is ticked", async () => {
    const { fake, chats, send, chatId, asked } = setup();
    const sending = send();
    await asked();

    await chats.chooseWords(chatId(), "accept", true);
    await sending;

    expect(fake.named("brain_rewrite_auto_set")).toEqual([{ conversationId: chatId(), isAuto: true }]);
  });

  it("sends nothing after a stop, and keeps the words being edited", async () => {
    const { fake, chats, send, chatId, thread, asked } = setup();
    const sending = send();
    await asked();
    chats.editWords(chatId());

    chats.stop(chatId(), Date.now() + 1000);
    await sending;

    expect(fake.named("provider_request")).toHaveLength(0);
    expect(thread().rewrite).toBeNull();
    expect(chats.store.get().drafts[chatId()]).toBe(REWRITTEN);
    expect(chats.store.get().rounds[chatId()].isDeciding).toBe(false);
  });
});

describe("FR-BRAIN-04_when_nothing_is_offered", () => {
  it("TC-BRAIN-027_sends_the_message_as_typed_when_the_step_fails", async () => {
    const { fake, send, contents } = setup();
    fake.fail.brain_rewrite = "db_failed";

    await send();

    expect(contents().at(-1)).toBe(ORIGINAL);
  });

  it("sends the chosen words even when the choice could not be kept", async () => {
    const { fake, chats, send, chatId, asked, contents } = setup();
    fake.fail.brain_rewrite_decide = "db_failed";
    const sending = send();
    await asked();

    await chats.chooseWords(chatId(), "accept");
    await sending;

    expect(contents().at(-1)).toBe(REWRITTEN);
  });

  it("looks at a message whose intent the model could not tell", async () => {
    const { chats, send, chatId, asked } = setup({ state: "skipped", reason: "abstain" });
    const sending = send();
    await asked();
    await chats.chooseWords(chatId(), "reject");
    await sending;
  });

  it.each([
    ["a raw message", { isDirect: true }, {}],
    ["a message of another screen", { noticeKey: "plan" }, {}],
    ["a plan", { job: { kind: "plan" } as const }, {}],
    ["a skipped step", {}, { state: "skipped", reason: "timeout" }],
  ])("does not look at %s", async (_, input, options) => {
    const { fake, send } = setup(options);

    await send(input);

    expect(fake.named("brain_rewrite")).toHaveLength(0);
    expect(fake.named("provider_request")).toHaveLength(1);
  });
});
