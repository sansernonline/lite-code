import { describe, expect, it } from "vitest";
import { fakeCore } from "../../../core/chat/fake-core";
import { modelChoices } from "../../../core/chat/models";
import { storedConnection } from "../../../core/providers/connections/stored";
import { runsHere } from "../../../core/providers/connections/test-helpers";
import { createChats, MAX_ROUNDS } from "./chat-store";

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

function setup() {
  const fake = fakeCore();
  /** Commands that wait to be let go. */
  const held: Record<string, Promise<void>> = {};
  const hold = (command: string) => {
    let release = () => {};
    held[command] = new Promise((done) => (release = done));
    return () => {
      delete held[command];
      release();
    };
  };
  const invoke = fake.core.invoke;
  fake.core.invoke = async (command, args) => {
    await held[command];
    return invoke(command, args);
  };
  const chats = createChats(fake.core);
  const round = (id = "chat-1") => chats.store.get().rounds[id];
  const send = (chatId: string | null = null, text = "q") => chats.send({ chatId, text, route }, () => {});
  return { fake, hold, chats, round, send };
}

describe("FR-EASE-05_TC-EASE-006_the_last_round_of_each_chat_since_the_app_opened", () => {
  it("is running while the answer arrives, with the model, the account and when it started", async () => {
    const { fake, chats, round, send } = setup();
    fake.provider.isHeld = true;

    void send();

    await expect.poll(() => round()?.state).toBe("running");
    expect(round()).toMatchObject({ modelLabel: "llama3", account: "Ollama", endedAt: null });
    expect(round().startedAt).toBeGreaterThan(0);
    chats.stopEverything();
  });

  it("is done and not yet seen until its chat is opened", async () => {
    const { chats, round, send } = setup();
    await send();

    expect(round()).toMatchObject({ state: "done", isSeen: false, notice: "", retryLabel: null });
    chats.view("chat-1");

    expect(round().isSeen).toBe(true);
  });

  it("is seen at once when its chat is on screen as it ends", async () => {
    const { chats, round, send } = setup();
    chats.view("chat-1");

    await send();

    expect(round().isSeen).toBe(true);
  });

  it("keeps the chat's own words and code for a failure", async () => {
    const { fake, round, send } = setup();
    fake.provider.status = 401;

    await send();

    expect(round()).toMatchObject({ state: "failed", errorCode: "auth", retryLabel: "ลองใหม่" });
    expect(round().notice).toContain("ตรวจกุญแจ");
  });

  it("stops one chat without touching another", async () => {
    const { fake, chats, round, send } = setup();
    fake.provider.isHeld = true;
    void send(null, "a");
    await expect.poll(() => round("chat-1")?.state).toBe("running");
    void send(null, "b");
    await expect.poll(() => round("chat-2")?.state).toBe("running");

    chats.stop("chat-1", Date.now() + 1000);

    await expect.poll(() => round("chat-1").state).toBe("stopped");
    expect(round("chat-2").state).toBe("running");
    chats.stopEverything();
  });

  it("keeps no round after an import", async () => {
    const { chats, send } = setup();
    await send();

    await chats.reload();

    expect(chats.store.get().rounds).toEqual({});
  });

  it("is preparing until Mini Brain has answered", async () => {
    const { hold, chats, round, send } = setup();
    const release = hold("brain_run");

    const sending = send();
    await expect.poll(() => round()?.isPreparing).toBe(true);
    release();
    await sending;

    expect(round()).toMatchObject({ state: "done", isPreparing: false });
  });

  it("is done, not stopped, when the answer was whole before the stop", async () => {
    const { fake, hold, chats, round, send } = setup();
    const release = hold("turn_trace_save");
    const sending = send();
    await expect.poll(() => fake.named("message_save").at(-1)?.status).toBe("complete");

    chats.stop("chat-1", Date.now() + 1000);
    release();
    await sending;

    expect(round()).toMatchObject({ state: "done", notice: "" });
  });

  it("says why it failed and that it could not be saved, then only why once saved", async () => {
    const { fake, chats, round, send } = setup();
    fake.provider.status = 401;
    fake.fail.message_save = (args) => (args.status === "streaming" ? undefined : "db_failed");

    await send();

    expect(round()).toMatchObject({ state: "failed", errorCode: expect.any(String) });
    expect(round().storeNotice).toContain("บันทึกคำตอบลงเครื่องไม่สำเร็จ");
    expect(round().notice).not.toContain("บันทึกคำตอบลงเครื่อง");

    delete fake.fail.message_save;
    await chats.saveAgain("chat-1");

    expect(round()).toMatchObject({ state: "failed", storeNotice: "" });
    expect(round().notice).not.toBe("");
  });

  it("keeps the words of a stop through a save that failed and then worked", async () => {
    const { fake, chats, round, send } = setup();
    fake.provider.isHeld = true;
    fake.fail.message_save = (args) => (args.status === "streaming" ? undefined : "db_failed");
    const sending = send();
    await expect.poll(() => round()?.state).toBe("running");
    await expect.poll(() => fake.named("provider_request").length).toBe(1);

    chats.stop("chat-1", Date.now() + 1000);
    await sending;
    delete fake.fail.message_save;
    await chats.saveAgain("chat-1");

    expect(round()).toMatchObject({ state: "stopped", storeNotice: "" });
    expect(round().notice).toContain("หยุดตามที่คุณสั่ง");
  });

  it(`keeps at most ${MAX_ROUNDS} rounds, the oldest going first`, async () => {
    const { chats, send } = setup();
    for (let i = 0; i <= MAX_ROUNDS; i++) await send(null, `q${i}`);

    const kept = Object.keys(chats.store.get().rounds);

    expect(kept).toHaveLength(MAX_ROUNDS);
    expect(kept).not.toContain("chat-1");
  });
});
