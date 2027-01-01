import { describe, expect, it, vi } from "vitest";
import { fakeCore } from "../../../core/chat/fake-core";
import { modelChoices } from "../../../core/chat/models";
import type { MemoryItem } from "../../../core/memory/memory";
import { storedConnection } from "../../../core/providers/connections/stored";
import { runsHere } from "../../../core/providers/connections/test-helpers";
import { appLog } from "../../app-log";
import { createChats } from "./chat-store";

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
const routeOf = (model: string) => modelChoices([connection], { "conn-1": runsHere(model) })[0].route;

const LIMIT: MemoryItem = {
  id: "m1",
  tier: "user",
  category: "constraint",
  text: "ห้ามแก้ไฟล์ใน /prod",
  author: "user",
  lastUsedAt: null,
  revision: 1,
  isFromFile: false,
};

function setup(items: MemoryItem[] = [LIMIT]) {
  const fake = fakeCore();
  fake.memory.items = items;
  const chats = createChats(fake.core);
  const send = (text: string, model = "llama3") =>
    chats.send({ chatId: fake.conversations[0]?.id ?? null, text, route: routeOf(model) }, () => {});
  const messages = () =>
    fake.named("provider_request").map((r) => JSON.parse((r.request as { body: string }).body).messages);
  const thread = () => chats.store.get().threads[fake.conversations[0].id];
  return { fake, chats, send, messages, thread };
}

describe("FR-MEM-07_memory_goes_with_every_question", () => {
  it("TC-MEM-009_the_same_memory_goes_to_the_model_switched_to", async () => {
    const { fake, send, messages } = setup();

    await send("หนึ่ง");
    await send("สอง", "qwen3");

    const [first, second] = messages();
    expect(first[0]).toMatchObject({ role: "system" });
    expect(first[0].content).toContain("ห้ามแก้ไฟล์ใน /prod");
    expect(second[0]).toEqual(first[0]);
    expect(fake.named("memory_for_turn")).toHaveLength(2);
  });

  it("TC-MEM-005_a_deleted_item_is_not_sent", async () => {
    const { chats, send, messages } = setup();
    await send("หนึ่ง");

    await chats.memory.remove("m1");
    await send("สอง");

    expect(JSON.stringify(messages()[1])).not.toContain("/prod");
  });

  it("sends the question without memory, and says so, when it cannot be read", async () => {
    const { fake, send, messages, thread } = setup();
    fake.fail.memory_for_turn = "db_failed";

    await send("ถาม");

    expect(messages()[0]).toHaveLength(1);
    expect(thread().notice).toContain("อ่านความจำไม่ได้");
  });

  it("FR-MEM-06_only_a_new_question_of_the_user_may_become_memory", async () => {
    const { fake, chats, send } = setup([]);
    await send("จำไว้ว่าฉันใช้ tab");
    const { id } = fake.conversations[0];
    const question = chats.store.get().threads[id].rows[0];

    const job = { kind: "regenerate" as const, questionId: question.id };
    await chats.send({ chatId: id, text: "", route: routeOf("llama3"), job }, () => {});
    await chats.send({ chatId: id, text: "", route: routeOf("llama3"), isResume: true }, () => {});

    expect(fake.named("memory_for_turn").map((a) => a.isTyped)).toEqual([true, false, false]);
  });

  it("FR-MEM-06_a_turn_stopped_at_the_step_before_is_read_while_it_still_runs", async () => {
    const { fake, chats, send } = setup([]);
    fake.brain.outcome = new Promise(() => {});
    const sending = send("จำไว้ว่าฉันใช้ tab");
    await vi.waitFor(() => expect(fake.named("brain_run")).toHaveLength(1));
    chats.stop(fake.conversations[0].id, Date.now() + 1000);
    await sending;

    const order = fake.calls.map(([name, args]) => (args as { status?: string })?.status ?? name);
    expect(order.indexOf("memory_for_turn")).toBeGreaterThan(-1);
    expect(order.indexOf("memory_for_turn")).toBeLessThan(order.indexOf("partial"));
  });

  it("says so when what the user asked to remember was not kept", async () => {
    const { fake, send, thread } = setup([]);
    fake.memory.refusal = "memory_full";

    await send("จำไว้ว่าฉันใช้ tab");

    expect(thread().notice).toContain("ความจำเต็มแล้ว");
  });

  it("FR-BRAIN-03_FR-MEM-02_a_mark_that_was_not_kept_is_a_line_in_the_log_without_the_message", async () => {
    const error = vi.spyOn(appLog, "error").mockImplementation(() => {});
    const { fake, send, thread } = setup([]);
    fake.memory.isMarkLost = true;

    await send("ฉันชื่อสมชาย");

    expect(fake.named("provider_request")).toHaveLength(1);
    expect(thread().notice).toBe("");
    const lines = error.mock.calls.filter(([message]) => message.includes("no notes"));
    expect(lines).toHaveLength(1);
    expect(JSON.stringify(lines)).not.toContain("สมชาย");
    error.mockRestore();
  });

  it("FR-MEM-02_asks_for_notes_after_the_turn_and_does_not_wait_for_them", async () => {
    const { fake, send } = setup([]);
    fake.fail.memory_write = "db_failed";

    await send("ถาม");

    const order = fake.calls.map(([name]) => name);
    expect(fake.named("memory_write")).toEqual([{ turnId: "turn-1" }]);
    expect(order.indexOf("memory_write")).toBeGreaterThan(order.indexOf("message_save"));
  });
});
