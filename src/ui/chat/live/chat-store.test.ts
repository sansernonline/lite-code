import { describe, expect, it, vi } from "vitest";
import { fakeCore } from "../../../core/chat/fake-core";
import { modelChoices } from "../../../core/chat/models";
import { runsHere } from "../../../core/providers/connections/test-helpers";
import { storedConnection } from "../../../core/providers/connections/stored";
import { createChats } from "./chat-store";
import { threadView } from "./thread-view";

const summary = {
  id: "conn-1",
  name: "Ollama",
  dialect: "openai_compat" as const,
  baseUrl: "http://localhost:11434/v1",
  presetId: "ollama",
  dataRoute: "on_device" as const,
  status: "ready" as const,
  hasSecret: false,
  secretHint: null,
};
const connection = storedConnection(summary, []);
const route = (model = "llama3") => modelChoices([connection], { "conn-1": runsHere(model) })[0].route;

async function setup() {
  const fake = fakeCore();
  const chats = createChats(fake.core);
  const thread = (id: string) => chats.store.get().threads[id];
  const view = (id: string) => threadView(thread(id).rows, thread(id).live);
  const send = (chatId: string | null, text: string, model?: string) =>
    chats.send({ chatId, text, route: route(model) }, () => {});
  return { fake, chats, thread, view, send };
}
const textOf = (json: unknown) => JSON.parse(json as string)[0]?.text;

describe("FR-CTX-15_13b_the_chat_is_stored_as_it_happens", () => {
  it("stores the user's message before the request leaves", async () => {
    const { fake, send } = await setup();

    await send(null, "สวัสดี");

    const order = fake.calls.map(([name]) => name);
    expect(order.indexOf("turn_begin")).toBeGreaterThan(-1);
    expect(order.indexOf("turn_begin")).toBeLessThan(order.indexOf("provider_request"));
  });

  it("stores the finished answer as complete and it is there for a new start of the app", async () => {
    const { fake, send } = await setup();
    await send(null, "สวัสดี");

    const reopened = createChats(fake.core);
    await reopened.loadList();
    await reopened.open("chat-1");

    expect(reopened.store.get().list.items[0].title).toBe("สวัสดี");
    const view = threadView(reopened.store.get().threads["chat-1"].rows, null);
    expect(view.map((m) => (m.kind === "switch" ? "" : m.text))).toEqual(["สวัสดี", "สวัสดีครับ"]);
    expect(view[1]).toMatchObject({ modelLabel: "llama3", status: "complete" });
  });

  it("sends nothing and keeps the typed text when the message cannot be stored", async () => {
    const { fake, chats, send } = await setup();
    fake.fail.turn_begin = "db_failed";
    chats.setDraft("new", "สำคัญ");

    await send(null, "สำคัญ");

    expect(fake.named("provider_request")).toHaveLength(0);
    expect(chats.store.get().drafts.new).toBe("สำคัญ");
    expect(chats.store.get().notices.new).toContain("ยังไม่ได้ส่ง");
  });

  it("keeps the part that arrived when the stream breaks, and offers to continue it", async () => {
    const { fake, view, send } = await setup();
    Object.assign(fake.provider, { pieces: ["ครึ่งทาง"], isFinished: false });

    await send(null, "q");

    expect(fake.named("message_save").at(-1)).toMatchObject({ status: "partial" });
    expect(textOf(fake.named("message_save").at(-1)!.contentJson)).toBe("ครึ่งทาง");
    expect(view("chat-1")[1]).toMatchObject({ text: "ครึ่งทาง" });
  });

  it("stores a refused request as an error answer", async () => {
    const { fake, send } = await setup();
    fake.provider.status = 401;

    await send(null, "q");

    expect(fake.named("message_save").at(-1)).toMatchObject({ status: "error", contentJson: "[]" });
  });

  it("stops on the stop button and stores what had arrived", async () => {
    const { fake, chats, thread, send } = await setup();
    Object.assign(fake.provider, { pieces: ["ได้แค่นี้"], isHeld: true });

    const sending = send(null, "q");
    await vi.waitFor(() => expect(thread("chat-1")?.live?.text).toBe("ได้แค่นี้"));
    chats.stop("chat-1", Date.now() + 1000);
    await sending;

    expect(fake.named("provider_cancel")).toHaveLength(1);
    expect(fake.named("message_save").at(-1)).toMatchObject({ status: "partial" });
    expect(thread("chat-1").live).toBeNull();
  });

  it("saves the answer while it is still arriving", async () => {
    const { fake, chats, send } = await setup();
    Object.assign(fake.provider, { pieces: ["กำลังมา"], isHeld: true });

    const sending = send(null, "q");

    await vi.waitFor(() => expect(textOf(fake.named("message_save")[1]?.contentJson ?? "[]")).toBe("กำลังมา"));
    chats.stop("chat-1", Date.now() + 1000);
    await sending;
  });

  it("sends once when pressed twice", async () => {
    const { fake, send } = await setup();

    await Promise.all([send(null, "q"), send(null, "q")]);

    expect(fake.named("turn_begin")).toHaveLength(1);
  });
});

describe("NFR-REL-02_13b_a_cut_answer_and_a_full_disk", () => {
  it("continues a cut answer as a new turn, leaving what was typed alone", async () => {
    const { fake, chats, view, send } = await setup();
    Object.assign(fake.provider, { pieces: ["ครึ่งแรกของคำตอบ"], isFinished: false });
    await send(null, "q");
    Object.assign(fake.provider, { pieces: ["ครึ่งหลัง"], isFinished: true });
    chats.setDraft("chat-1", "ร่างที่พิมพ์ค้าง");

    await chats.send({ chatId: "chat-1", text: "", route: route(), isResume: true }, () => {});

    const body = JSON.parse(fake.named("provider_request")[1].request.body);
    expect(JSON.stringify(body.messages)).toContain("ครึ่งแรกของคำตอบ");
    expect(body.messages).toHaveLength(3);
    expect(view("chat-1").map((m) => (m.kind === "switch" ? "" : m.text))).toEqual([
      "q",
      "ครึ่งแรกของคำตอบ",
      "ลองต่อจากคำตอบที่ค้างไว้",
      "ครึ่งหลัง",
    ]);
    expect(chats.store.get().drafts["chat-1"]).toBe("ร่างที่พิมพ์ค้าง");
  });

  it("keeps an answer it could not store on screen and says so", async () => {
    const { fake, thread, view, send } = await setup();
    fake.fail.message_save = (args) => (args.status === "streaming" ? undefined : "db_failed");

    await send(null, "q");

    expect(view("chat-1")[1]).toMatchObject({ text: "สวัสดีครับ" });
    expect(thread("chat-1").notice).toContain("บันทึกคำตอบลงเครื่องไม่สำเร็จ");
  });

  it("does not leave a new empty chat behind for every failed try", async () => {
    const { fake, send } = await setup();
    fake.fail.turn_begin = "db_failed";

    await send(null, "q");
    await send(null, "q");

    expect(fake.named("conversation_create")).toHaveLength(1);
  });
});

describe("FR-MDL-06_13b_earlier_messages_go_with_the_request", () => {
  it("sends them in order, also after the model changed", async () => {
    const { fake, send } = await setup();
    await send(null, "หนึ่ง");

    await send("chat-1", "สอง", "qwen3");

    const body = JSON.parse(fake.named("provider_request")[1].request.body);
    expect(body.model).toBe("qwen3");
    const said = body.messages.map((m: { content: unknown }) => JSON.stringify(m.content));
    expect(said).toHaveLength(3);
    for (const [i, text] of ["หนึ่ง", "สวัสดีครับ", "สอง"].entries()) expect(said[i]).toContain(text);
  });
});

describe("FR-OBS-01_TC-OBS-001_13b_every_request_is_recorded_on_the_real_path", () => {
  it("records model, route, turn, conversation and a price of 0 on this machine", async () => {
    const { fake, send } = await setup();

    await send(null, "q");

    expect(fake.named("usage_record_add")[0].record).toMatchObject({
      kind: "chat",
      conversationId: "chat-1",
      turnId: "turn-1",
      modelLabel: "llama3",
      routeLabel: "Ollama",
      priceInMicros: 0,
      priceOutMicros: 0,
      status: "ok",
    });
    expect(fake.named("usage_record_add")[0].record.routeId).toBeTruthy();
  });

  it("FR-OBS-06_TC-OBS-006_saves_the_trace_with_the_destination_and_the_context", async () => {
    const { fake, send } = await setup();

    await send(null, "q");

    expect(fake.named("turn_trace_save")[0]).toMatchObject({
      turnId: "turn-1",
      trace: { status: "done", destinations: ["localhost:11434 · Ollama"] },
    });
    expect(fake.named("turn_trace_save")[0].trace.context[0]).toMatchObject({ category: "history", itemCount: 1 });
  });
});
