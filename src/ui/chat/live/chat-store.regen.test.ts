import { describe, expect, it } from "vitest";
import { fakeCore } from "../../../core/chat/fake-core";
import { modelChoices } from "../../../core/chat/models";
import { storedConnection } from "../../../core/providers/connections/stored";
import { runsHere } from "../../../core/providers/connections/test-helpers";
import { createChats } from "./chat-store";
import { threadView } from "./thread-view";

const connection = storedConnection(
  {
    id: "conn-1",
    name: "Ollama",
    dialect: "openai_compat",
    baseUrl: "http://localhost:11434/v1",
    presetId: null,
    dataRoute: "on_device",
    status: "ready",
    hasSecret: false,
    secretHint: null,
  },
  [],
);
const routeOf = (model: string) => modelChoices([connection], { [connection.id]: runsHere(model) })[0].route;
const FAILED = "สร้างคำตอบใหม่ไม่สำเร็จ — คำตอบเดิมยังอยู่ ลองอีกครั้ง หรือเลือกโมเดลอื่น";

async function setup() {
  const fake = fakeCore();
  const chats = createChats(fake.core);
  let id: string | null = null;
  const send = async (text: string, model = "A") => {
    await chats.send({ chatId: id, text, route: routeOf(model) }, (made) => (id = made));
  };
  const thread = () => chats.store.get().threads["chat-1"];
  const again = (questionId: string, model: string) =>
    chats.send(
      { chatId: "chat-1", text: "", route: routeOf(model), job: { kind: "regenerate", questionId } },
      () => {},
    );
  const view = () => threadView(thread().rows, null, thread().plans);
  const texts = () => view().map((m) => (m.kind === "ai" ? `${m.modelLabel}: ${m.text}` : m.text));
  fake.provider.script = [{ pieces: ["หนึ่ง A"] }, { pieces: ["สอง A"] }];
  await send("ถามหนึ่ง");
  await send("ถามสอง");
  const [first] = thread().rows;
  return { fake, chats, send, again, thread, view, texts, first };
}

describe("FR-CTX-13_17b_an_answer_made_again_is_a_sibling", () => {
  it("TC-CTX-014_each_branch_names_its_model_and_either_goes_on", async () => {
    const { fake, chats, send, again, thread, view, texts, first } = await setup();
    fake.provider.script = [{ pieces: ["หนึ่ง B"] }, { pieces: ["ต่อจาก B"] }];

    await again(first.id, "B");

    expect(texts()).toEqual(["ถามหนึ่ง", "B: หนึ่ง B"]);
    expect(view()[1]).toMatchObject({ again: { canAsk: true, branch: { index: 2, count: 2, previousId: first.id } } });
    // The model sees the chat up to the question, and not the answer it replaces.
    const sent = () => JSON.stringify(JSON.parse(fake.named("provider_request").at(-1)!.request.body).messages);
    expect(sent()).toContain("ถามหนึ่ง");
    expect(sent()).not.toMatch(/หนึ่ง A|ถามสอง/);

    await send("ไปต่อ", "B");
    expect(sent()).toContain("หนึ่ง B");
    await chats.switchBranch("chat-1", first.id);
    expect(texts()).toEqual(["ถามหนึ่ง", "A: หนึ่ง A", "ถามสอง", "A: สอง A"]);
    await send("ต่อจากเดิม");
    expect(sent()).toContain("สอง A");
    expect(sent()).not.toContain("หนึ่ง B");
    expect(thread().rows[0].branch).toMatchObject({ index: 1, count: 2 });
  });

  it.each([
    ["an error", { status: 500 }],
    ["an empty answer", { pieces: [] }],
  ])("TC-CTX-044_%s_leaves_the_old_answer_and_makes_no_branch", async (_, round) => {
    const { fake, chats, again, thread, texts, view, first } = await setup();
    const before = texts();
    fake.provider.script = [round, round, round, round];

    await again(first.id, "B");

    expect(texts()).toEqual(before);
    expect(thread().notice).toBe(FAILED);
    expect(view().some((m) => m.kind === "ai" && m.again?.branch)).toBe(false);
    expect(chats.store.get().rounds["chat-1"]).toMatchObject({ state: "failed", notice: FAILED, retryLabel: null });
  });

  it("TC-CTX-044_a_turn_that_could_not_begin_gives_the_old_answer_back", async () => {
    const { fake, again, thread, texts, first } = await setup();
    const before = texts();
    let isFirst = true;
    fake.fail.message_save = () => {
      const code = isFirst ? "disk_full" : undefined;
      isFirst = false;
      return code;
    };

    await again(first.id, "B");

    expect(texts()).toEqual(before);
    expect(thread().notice).toBe(FAILED);
  });

  it("TC-CTX-044_a_refused_or_unwritable_one_says_the_old_answer_is_kept", async () => {
    const { fake, chats, again, thread, texts, first } = await setup();
    const before = texts();
    fake.fail.message_regenerate = () => "database_error";
    await again(first.id, "B");
    expect(texts()).toEqual(before);
    expect(chats.store.get().notices["chat-1"]).toBe(FAILED);

    fake.fail.message_regenerate = () => undefined;
    fake.fail.message_save = () => "disk_full";
    await again(first.id, "B");
    expect(thread().notice).toContain("คำตอบเดิมยังเก็บอยู่ ปิดแล้วเปิดแอปใหม่");
  });

  it("says so when another branch was opened while the model was being checked", async () => {
    const { chats, again } = await setup();
    await again("q-not-shown-any-more", "B");
    expect(chats.store.get().notices["chat-1"]).toContain("ยังไม่ได้สร้างคำตอบใหม่");
  });

  it("stopped before any word it is no branch, and says the old answer is there", async () => {
    const { fake, chats, again, thread, texts, first } = await setup();
    const before = texts();
    fake.provider.script = [];
    Object.assign(fake.provider, { isHeld: true, pieces: [] });

    const making = again(first.id, "B");
    await expect.poll(() => fake.named("provider_request").length).toBe(3);
    chats.stop("chat-1", Date.now() + 1000);
    await making;

    expect(texts()).toEqual(before);
    expect(thread().notice).toContain("คำตอบเดิมยังอยู่");
    expect(chats.store.get().rounds["chat-1"].state).toBe("stopped");
  });

  it("keeps what is typed, and offers nothing under a plan", async () => {
    const { fake, chats, again, thread, view, first } = await setup();
    chats.setDraft("chat-1", "ถามหนึ่ง");
    fake.provider.script = [{ pieces: ["หนึ่ง B"] }, { pieces: ["# แผน\n## เป้าหมาย\nทดสอบ\n## ขั้นตอน\n1. ทำ"] }];
    await again(first.id, "B");
    expect(chats.store.get().drafts["chat-1"]).toBe("ถามหนึ่ง");

    await chats.send({ chatId: "chat-1", text: "ขอแผน", route: routeOf("B"), job: { kind: "plan" } }, () => {});
    expect(view().at(-1)).not.toHaveProperty("again");
    expect(thread().plans).toHaveLength(1);

    // The plan belongs to the branch it was made in.
    await chats.switchBranch("chat-1", first.id);
    expect(thread().plans).toHaveLength(0);
  });
});
