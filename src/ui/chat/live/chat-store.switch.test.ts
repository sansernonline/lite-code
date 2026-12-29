import { describe, expect, it } from "vitest";
import { fakeCore } from "../../../core/chat/fake-core";
import { modelChoices } from "../../../core/chat/models";
import { runsHere } from "../../../core/providers/connections/test-helpers";
import { storedConnection } from "../../../core/providers/connections/stored";
import { prepare } from "../../../core/providers/adapters/turns";
import { createChats } from "./chat-store";
import { threadView } from "./thread-view";

const connect = (id: string, dialect: "openai_compat" | "anthropic") =>
  storedConnection(
    {
      id,
      name: id,
      dialect,
      baseUrl: "http://localhost:11434/v1",
      presetId: null,
      dataRoute: "on_device",
      status: "ready",
      hasSecret: false,
      secretHint: null,
    },
    [],
  );
const openai = connect("conn-1", "openai_compat");
const anthropic = connect("conn-2", "anthropic");
const routeOf = (connection: typeof openai, model: string) =>
  modelChoices([connection], { [connection.id]: runsHere(model) })[0].route;
const A = routeOf(openai, "model-a");
const B = routeOf(anthropic, "model-b");

function setup() {
  const fake = fakeCore();
  const chats = createChats(fake.core);
  const send = (text: string, route = A) =>
    chats.send({ chatId: chats.store.get().threads["chat-1"] ? "chat-1" : null, text, route }, () => {});
  const sent = () => fake.named("provider_request").map((call) => JSON.parse(call.request.body));
  const view = (from = chats) => threadView(from.store.get().threads["chat-1"].rows, null);
  return { fake, chats, send, sent, view };
}
const wordsIn = (body: unknown) => JSON.stringify(body);
const labels = (view: ReturnType<typeof threadView>) =>
  view.flatMap((m) => (m.kind === "ai" ? [m.modelLabel] : m.kind === "switch" ? [m.text] : []));

describe("FR-CTX-01_17a_a_model_of_another_provider_gets_the_whole_chat", () => {
  it("TC-CTX-001_TC-MDL-006_sends_all_20_turns_and_marks_the_switch", async () => {
    const { send, sent, view } = setup();
    for (let i = 1; i <= 20; i++) await send(`คำถามที่ ${i}.`);

    await send("ถามถึงข้อแรก", B);

    const body = sent().at(-1);
    expect(body.model).toBe("model-b");
    expect(body.messages.filter((m: { role: string }) => m.role === "user")).toHaveLength(21);
    for (let i = 1; i <= 20; i++) expect(wordsIn(body)).toContain(`คำถามที่ ${i}.`);
    expect(labels(view()).slice(-2)).toEqual(["สลับจาก model-a เป็น model-b · ส่งบทสนทนาเดิมต่อครบ", "model-b"]);
  });

  it("TC-CTX-016_TC-CTX-042_every_author_is_still_named_after_a_restart_without_its_connection", async () => {
    const { fake, send, view } = setup();
    fake.connections.push({ id: "conn-1" });
    await send("1");
    await send("2", B);
    const before = view();

    await fake.core.invoke("connection_remove", { connectionId: "conn-1" });
    const reopened = createChats(fake.core);
    await reopened.open("chat-1");

    expect(view(reopened)).toEqual(before);
    expect(labels(before).filter((label) => !label.startsWith("สลับ"))).toEqual(["model-a", "model-b"]);
    await reopened.send({ chatId: "chat-1", text: "3", route: B }, () => {});
    expect(view(reopened).at(-1)).toMatchObject({ modelLabel: "model-b", status: "complete" });
  });
});

const THOUGHT = "เพราะกลางคืนคนใช้น้อย";
const thinking = {
  body:
    [
      { choices: [{ delta: { reasoning_content: THOUGHT } }] },
      { choices: [{ delta: { content: "ย้ายตอนกลางคืน" } }] },
      { choices: [{ delta: {}, finish_reason: "stop" }] },
    ]
      .map((data) => `data: ${JSON.stringify(data)}\n\n`)
      .join("") + "data: [DONE]\n\n",
};

describe("FR-CTX-05_17a_reasoning_goes_along_to_a_model_that_does_not_take_its_form", () => {
  it("TC-CTX-005_sends_it_as_plain_text", async () => {
    const { fake, send, sent } = setup();
    fake.provider.script = [thinking];
    await send("ย้ายเมื่อไรดี");

    await send("ทำไม", B);

    const { messages } = sent().at(-1);
    const parts = messages[1].content as { type: string; text: string }[];
    expect(parts.map((p) => p.type)).toEqual(["text", "text"]);
    expect(parts[0].text).toContain(THOUGHT);
  });

  it("TC-CTX-005_sends_plain_text_to_a_model_of_the_same_provider_that_does_not_reason", () => {
    const signed = { type: "reasoning" as const, text: THOUGHT, providerFormat: "anthropic", opaque: "sig" };
    const messages = [{ id: "1", role: "assistant" as const, origin: "model" as const, blocks: [signed] }];

    const partsFor = (reasoning: "supported" | "unsupported") =>
      prepare({ messages, params: {} }, "anthropic", { reasoning }).turns[0].parts;

    expect(partsFor("supported")).toEqual([{ type: "thinking", text: THOUGHT, signature: "sig" }]);
    expect(partsFor("unsupported")).toEqual([{ type: "text", text: `[เหตุผลก่อนหน้า]\n${THOUGHT}` }]);
  });

  it("TC-CTX-033_keeps_the_block_when_the_target_drops_the_connection", async () => {
    const { fake, send, view } = setup();
    fake.provider.script = [thinking];
    await send("ย้ายเมื่อไรดี");
    fake.provider.script = [{ pieces: ["เพราะ"], stopReason: "" }];

    await send("ทำไม", B);

    expect(view().at(-1)).toMatchObject({ retryLabel: "ลองต่อ" });
    expect((view().at(-1) as { notice: string }).notice).toBe(
      "การเชื่อมต่อหลุดระหว่างรับคำตอบ — เก็บส่วนที่ได้แล้วไว้ให้",
    );
    const stored = JSON.parse(fake.messages["chat-1"][1].contentJson) as { type: string }[];
    expect(stored.filter((block) => block.type === "reasoning")).toHaveLength(1);
  });
});

describe("FR-MDL-06_17a_what_a_call_met_is_known_at_the_next_switch", () => {
  it.each([
    [401, "bad_credentials"],
    [200, "ready"],
  ])("HTTP %i leaves the connection %s", async (status, expected) => {
    const { fake, send } = setup();
    B.connection.status = status === 200 ? "quota_low" : "ready";
    fake.provider.status = status;

    await send("1", B);

    expect(B.connection.status).toBe(expected);
  });
});
