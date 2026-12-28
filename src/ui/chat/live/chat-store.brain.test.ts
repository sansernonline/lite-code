import { describe, expect, it, vi } from "vitest";
import { fakeCore } from "../../../core/chat/fake-core";
import { modelChoices } from "../../../core/chat/models";
import { storedConnection } from "../../../core/providers/connections/stored";
import { appLog } from "../../app-log";
import { createChats } from "./chat-store";
import { threadView } from "./thread-view";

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
const route = modelChoices([connection], { "conn-1": ["llama3"] })[0].route;

function setup() {
  const fake = fakeCore();
  const chats = createChats(fake.core);
  const send = (text: string, isDirect?: boolean) => chats.send({ chatId: null, text, route, isDirect }, () => {});
  const order = () => fake.calls.map(([name]) => name).filter((n) => ["brain_run", "provider_request"].includes(n));
  const sent = () => (fake.named("provider_request")[0].request as { body: string }).body;
  const chatId = () => fake.conversations[0].id;
  const view = () => threadView(chats.store.get().threads[chatId()].rows, chats.store.get().threads[chatId()].live);
  return { fake, chats, send, order, sent, chatId, view };
}
const skipped = { state: "skipped", isNoticeDue: true, decision: { fallback: "schema_invalid" } };

describe("FR-BRAIN-02_the_step_before_each_turn", () => {
  it("asks Mini Brain about the stored turn before anything is sent", async () => {
    const { fake, send, order } = setup();

    await send("q");

    expect(order()).toEqual(["brain_run", "provider_request"]);
    expect(fake.named("brain_run")).toEqual([{ turnId: "turn-1", directSend: false }]);
  });

  it("FR-BRAIN-04_TC-BRAIN-005_sends_the_text_as_typed_when_the_step_is_skipped", async () => {
    const { fake, send, sent } = setup();
    fake.brain.outcome = skipped;

    await send("แก้บั๊กหน้าล็อกอิน");

    expect(JSON.parse(sent()).messages.at(-1).content).toBe("แก้บั๊กหน้าล็อกอิน");
  });

  it("FR-BRAIN-09_sends_when_the_step_itself_fails", async () => {
    const { fake, send } = setup();
    fake.fail.brain_run = "db_failed";

    await send("q");

    expect(fake.named("provider_request")).toHaveLength(1);
  });

  it("FR-BRAIN-07_TC-BRAIN-029_sends_a_raw_message_pressed_twice_once", async () => {
    const { fake, send } = setup();

    await Promise.all([send("ทดสอบ", true), send("ทดสอบ", true)]);

    expect(fake.named("turn_begin")).toHaveLength(1);
    expect(fake.named("provider_request")).toHaveLength(1);
    expect(fake.named("brain_run")).toEqual([{ turnId: "turn-1", directSend: true }]);
  });
});

describe("FR-BRAIN-09_the_step_never_holds_the_user", () => {
  it("TC-NFR-029_sends_each_of_10_turns_while_the_step_is_skipped", async () => {
    const { fake, send } = setup();
    fake.brain.outcome = skipped;

    for (let i = 0; i < 10; i++) await send(`q${i}`);

    expect(fake.named("provider_request")).toHaveLength(10);
  });

  it("stops at once while the step is still waiting, and closes the turn as stopped", async () => {
    const { fake, chats, send, chatId, view } = setup();
    fake.brain.outcome = new Promise(() => {});
    const sending = send("q");
    await vi.waitFor(() => expect(fake.named("brain_run")).toHaveLength(1));

    chats.stop(chatId(), Date.now() + 1000);
    await sending;

    expect(fake.named("brain_cancel")).toEqual([{ turnId: "turn-1" }]);
    expect(fake.named("provider_request")).toEqual([]);
    expect(fake.messages[chatId()].at(-1)).toMatchObject({ role: "assistant", status: "partial" });
    expect(view().at(-1)).toMatchObject({ status: "stopped" });
  });

  it("does not ask about a turn that goes on from a cut answer", async () => {
    const { fake, chats, send, chatId } = setup();
    fake.provider.isFinished = false;
    await send("q");
    fake.provider.isFinished = true;

    await chats.send({ chatId: chatId(), text: "", route, isResume: true }, () => {});

    expect(fake.named("provider_request")).toHaveLength(2);
    expect(fake.named("brain_run")).toHaveLength(1);
  });

  it("NFR-REL-05_the_reason_code_of_a_skipped_step_reaches_the_log", async () => {
    const { fake, send } = setup();
    const error = vi.spyOn(appLog, "error");
    fake.brain.outcome = { ...skipped, decision: { fallback: "timeout", reason: "timeout" } };

    await send("q");

    expect(error.mock.calls).toEqual([["mini brain skipped", { cause: "timeout" }]]);
    error.mockRestore();
  });

  it("FR-EXEC-16_a_stop_by_the_user_is_not_an_error_and_is_not_logged", async () => {
    const { fake, send } = setup();
    const error = vi.spyOn(appLog, "error");
    fake.brain.outcome = { ...skipped, decision: { fallback: "error", reason: "cancelled" } };

    await send("q");

    expect(error.mock.calls).toEqual([]);
    error.mockRestore();
  });
});
