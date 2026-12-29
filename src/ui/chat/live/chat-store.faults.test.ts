import { describe, expect, it, vi } from "vitest";
import { fakeCore } from "../../../core/chat/fake-core";
import { modelChoices } from "../../../core/chat/models";
import { runsHere } from "../../../core/providers/connections/test-helpers";
import { storedConnection } from "../../../core/providers/connections/stored";
import { createChats, retryOf } from "./chat-store";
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
const route = modelChoices([connection], { "conn-1": runsHere("llama3") })[0].route;

function setup() {
  const fake = fakeCore();
  const chats = createChats(fake.core);
  const thread = (id = "chat-1") => chats.store.get().threads[id];
  const view = () => threadView(thread().rows, thread().live);
  const texts = () => view().map((m) => (m.kind === "switch" ? "" : m.text));
  const send = (chatId: string | null, text: string, isResume?: boolean) =>
    chats.send({ chatId, text, route, isResume }, () => {});
  const arriving = async () => vi.waitFor(() => expect(thread()?.live?.text).toBeTruthy());
  return { fake, chats, thread, view, texts, send, arriving };
}
const failFinal = (args: Record<string, unknown>) => (args.status === "streaming" ? undefined : "db_failed");

describe("NFR-REL-01_13b_an_answer_that_could_not_be_saved_is_not_lost", () => {
  it("is still there after the chat is opened again", async () => {
    const { fake, chats, texts, send } = setup();
    fake.fail.message_save = failFinal;
    await send(null, "q");

    await chats.open("chat-1");

    expect(texts()).toEqual(["q", "สวัสดีครับ"]);
    expect(chats.store.get().unsaved).toHaveLength(1);
  });

  it("can be saved again, and is then stored as finished", async () => {
    const { fake, chats, send } = setup();
    fake.fail.message_save = failFinal;
    await send(null, "q");
    delete fake.fail.message_save;

    await chats.saveAgain("chat-1");

    expect(chats.store.get().unsaved).toEqual([]);
    expect(fake.messages["chat-1"][1]).toMatchObject({ status: "complete" });
  });

  it("is saved once when the button is pressed twice", async () => {
    const { fake, chats, thread, send } = setup();
    fake.fail.message_save = failFinal;
    await send(null, "q");
    delete fake.fail.message_save;
    const before = fake.named("message_save").length;

    await Promise.all([chats.saveAgain("chat-1"), chats.saveAgain("chat-1")]);

    expect(fake.named("message_save")).toHaveLength(before + 1);
    expect(thread().notice).toBe("");
  });

  it("is waited for by an import that starts while it is being saved", async () => {
    const { fake, chats, send } = setup();
    fake.fail.message_save = failFinal;
    await send(null, "q");
    delete fake.fail.message_save;

    void chats.saveAgain("chat-1");
    await chats.pause();

    expect(chats.store.get().unsaved).toEqual([]);
  });

  it("is saved before an import, which ends its turn", async () => {
    const { fake, chats, send } = setup();
    fake.fail.message_save = failFinal;
    await send(null, "q");
    delete fake.fail.message_save;

    await chats.pause();

    expect(chats.store.get().unsaved).toEqual([]);
    expect(fake.messages["chat-1"][1]).toMatchObject({ status: "complete" });
  });

  it("does not claim the save failed when only reading it back failed", async () => {
    const { fake, thread, texts, send } = setup();
    fake.fail.message_list = "db_failed";

    await send(null, "q");

    expect(texts()).toEqual(["q", "สวัสดีครับ"]);
    expect(thread().notice).toContain("อ่าน");
    expect(thread().notice).not.toContain("บันทึกคำตอบลงเครื่องไม่สำเร็จ");
  });

  it("stores the answer's place before the request leaves, so a crash leaves something to retry", async () => {
    const { fake, send } = setup();

    await send(null, "q");

    const order = fake.calls.map(([name]) => name);
    expect(order.indexOf("message_save")).toBeLessThan(order.indexOf("provider_request"));
    expect(fake.named("message_save")[0]).toMatchObject({ status: "streaming", contentJson: "[]" });
  });

  it("sends nothing when that place cannot be stored", async () => {
    const { fake, thread, send } = setup();
    fake.fail.message_save = "db_failed";

    await send(null, "q");

    expect(fake.named("provider_request")).toHaveLength(0);
    expect(thread()).toMatchObject({ live: null });
    expect(thread().notice).toContain("จึงยังไม่ได้ส่ง");
  });
});

describe("FR-UI-06_13b_retry_and_stop", () => {
  it("blames the typed text only when there is some in the box", async () => {
    const { fake, chats, send } = setup();
    fake.fail.turn_begin = "db_failed";
    await send(null, "q");
    expect(chats.store.get().notices.new).not.toContain("ช่องพิมพ์");

    chats.setDraft("new", "q");
    await send(null, "q");

    expect(chats.store.get().notices.new).toContain("ช่องพิมพ์");
  });

  it("asks to continue again after a continuation failed, never with the literal sentence", async () => {
    const { fake, thread, send } = setup();
    Object.assign(fake.provider, { pieces: ["ครึ่งแรกของคำตอบ"], isFinished: false });
    await send(null, "q");
    fake.provider.status = 500;
    await send("chat-1", "", true);
    Object.assign(fake.provider, { status: 200, isFinished: true, pieces: ["ครึ่งหลัง"] });

    const retry = retryOf(thread().rows, thread().rows.at(-1)!.id);
    await send("chat-1", retry!.text, retry!.isResume);

    const body = JSON.parse(fake.named("provider_request").at(-1)!.request.body);
    expect(body.messages).toHaveLength(3);
    expect(JSON.stringify(body.messages)).toContain("ครึ่งแรกของคำตอบ");
    expect(JSON.stringify(body.messages)).not.toContain("ลองต่อจากคำตอบที่ค้างไว้");
  });

  it("ignores a stop that comes right after the send", async () => {
    const { fake, chats, send, arriving } = setup();
    Object.assign(fake.provider, { isHeld: true });
    const sending = send(null, "q");
    await arriving();

    chats.stop("chat-1");
    expect(fake.named("provider_cancel")).toHaveLength(0);
    chats.stop("chat-1", Date.now() + 1000);
    await sending;

    expect(fake.named("provider_cancel")).toHaveLength(1);
  });

  it("FR-EXEC-08_stop_everything_is_also_told_to_the_core", async () => {
    const { fake, chats } = setup();

    chats.stopEverything();

    expect(fake.named("emergency_stop")).toHaveLength(1);
  });

  it("FR-OBS-06_records_why_the_model_stopped", async () => {
    const { fake, send } = setup();
    fake.provider.finishReason = "length";

    await send(null, "q");

    expect(fake.named("turn_trace_save")[0].trace).toMatchObject({ status: "done", errorCode: "max_tokens" });
  });
});

describe("FR-DATA-02_13b_an_import_while_answering", () => {
  it("stops the answer and waits for it to be stored, and takes no new send meanwhile", async () => {
    const { fake, chats, thread, send, arriving } = setup();
    Object.assign(fake.provider, { isHeld: true });
    void send(null, "q");
    await arriving();

    await chats.pause();

    expect(thread().live).toBeNull();
    expect(fake.messages["chat-1"][1]).toMatchObject({ status: "partial" });
    await send("chat-1", "อีกข้อ");
    expect(fake.named("turn_begin")).toHaveLength(1);
    expect(chats.store.get().notices["chat-1"]).toContain("นำเข้า");
    chats.resume();
  });

  it("15f_keeps_why_a_message_was_not_sent_and_takes_away_only_that_an_import_is_running", async () => {
    const { fake, chats, send } = setup();
    fake.fail.turn_begin = "db_failed";
    await send(null, "q");
    const why = chats.store.get().notices.new;

    await chats.pause();
    await send("chat-1", "อีกข้อ");
    chats.resume();

    expect(why).toContain("ยังไม่ได้ส่ง");
    expect(chats.store.get().notices).toEqual({ new: why });
  });

  it("forgets what belonged to the data it replaced", async () => {
    const { fake, chats, send } = setup();
    fake.fail.turn_begin = "db_failed";
    await send(null, "q");
    delete fake.fail.turn_begin;
    fake.conversations.length = 0;

    const ids = await chats.reload();
    await send(null, "q");

    expect(ids.size).toBe(0);
    expect(fake.named("conversation_create")).toHaveLength(2);
  });
});
