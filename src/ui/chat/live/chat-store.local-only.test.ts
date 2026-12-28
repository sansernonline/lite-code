import { describe, expect, it } from "vitest";
import { fakeCore } from "../../../core/chat/fake-core";
import { modelChoices } from "../../../core/chat/models";
import type { ModelPlace } from "../../../core/providers/connections/place";
import { storedConnection } from "../../../core/providers/connections/stored";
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

function setup(place: ModelPlace, isLocalOnly = true) {
  const fake = fakeCore();
  fake.provider.isLocalOnly = isLocalOnly;
  if (place === "elsewhere") fake.provider.remote = ["m"];
  if (place === "unknown") fake.provider.unplaced = ["m"];
  const reread: string[] = [];
  const chats = createChats(fake.core, (id) => void reread.push(id));
  const { route } = modelChoices([connection], { "conn-1": [{ id: "m", place }] })[0];
  chats.setDraft("new", "ความลับ");
  return { fake, chats, reread, route, send: () => chats.send({ chatId: null, text: "ความลับ", route }, () => {}) };
}

describe("FR-CONN-07_15d_local_only_goes_by_where_the_model_runs", () => {
  it.each(["elsewhere", "unknown"] as const)("sends and stores nothing when the model runs %s", async (place) => {
    const { fake, chats, send } = setup(place);

    await send();

    expect(["turn_begin", "brain_run", "provider_request"].flatMap((name) => fake.named(name))).toEqual([]);
    expect(chats.store.get().notice).toContain("ใช้เฉพาะโมเดลในเครื่อง");
    expect(chats.store.get().drafts.new).toBe("ความลับ");
  });

  it("sends to a model of this machine and names the turn and the place to the core", async () => {
    const { fake, send } = setup("here");

    await send();

    expect(fake.named("provider_request")).toMatchObject([{ turnId: "turn-1", place: "here" }]);
  });

  it("sends to a cloud model when the workspace allows it", async () => {
    const { fake, send } = setup("elsewhere", false);

    await send();

    expect(fake.named("provider_request")).toHaveLength(1);
    expect(fake.named("usage_record_add")[0].record).toMatchObject({ priceInMicros: null, priceOutMicros: null });
  });

  it("asks before every send of a chat", async () => {
    const { fake, chats, route, send } = setup("elsewhere", false);
    await send();
    fake.provider.isLocalOnly = true;

    await chats.send({ chatId: "chat-1", text: "อีกข้อ", route }, () => {});

    expect(fake.named("chat_is_local_only")).toEqual([{ conversationId: null }, { conversationId: "chat-1" }]);
    expect(fake.named("provider_request")).toHaveLength(1);
  });

  it("sends nothing when it cannot be read whether the chat is local-only", async () => {
    const { fake, chats, send } = setup("elsewhere", false);
    fake.fail.chat_is_local_only = "db_failed";

    await send();

    expect(fake.named("turn_begin")).toEqual([]);
    expect(chats.store.get().notice).toContain("ยังไม่ได้ส่ง");
  });
});

describe("FR-CONN-06_15d_75_the_place_is_asked_again_before_each_send", () => {
  it("sends nothing when the model moved to a server after the list was read", async () => {
    const { fake, chats, reread, send } = setup("here", false);
    fake.provider.remote = ["m"];

    await send();

    expect(["turn_begin", "provider_request", "usage_record_add"].flatMap((name) => fake.named(name))).toEqual([]);
    expect(fake.named("model_places")).toEqual([{ connectionId: "conn-1", models: ["m"] }]);
    expect(chats.store.get().notice).toContain("คลาวด์");
    expect(chats.store.get().drafts.new).toBe("ความลับ");
    expect(reread).toEqual(["conn-1"]);
  });

  it("says that the runtime must be running when it no longer answers", async () => {
    const { fake, chats, send } = setup("here", false);
    fake.fail.model_places = "db_failed";

    await send();

    expect(fake.named("turn_begin")).toEqual([]);
    expect(chats.store.get().notice).toContain("ตัวรันโมเดลเปิดอยู่");
  });

  it("stores no figures and reads the list again when the core finds the change", async () => {
    const { fake, chats, reread, send } = setup("here", false);
    fake.provider.refusals = ["place_changed"];

    await send();

    const answer = chats.store.get().threads["chat-1"].rows.at(-1);
    expect(answer).toMatchObject({ errorCode: "place_changed", usage: null });
    expect(fake.named("usage_record_add")).toEqual([]);
    expect(fake.named("turn_trace_save")[0].trace.destinations).toEqual([]);
    expect(reread).toEqual(["conn-1"]);
  });
});

describe("FR-CONN-07_15d_81_82_what_the_user_is_told", () => {
  it("says that the app did not send it when the core refuses for local-only", async () => {
    const { fake, chats, send } = setup("here");
    fake.provider.refusals = ["local_only"];

    await send();

    const [, shown] = threadView(chats.store.get().threads["chat-1"].rows, null);
    expect(shown).toMatchObject({ notice: expect.stringContaining("แอปไม่ได้ส่งคำขอนี้") });
    expect(fake.named("usage_record_add")).toEqual([]);
  });

  it("drops the refusal once a message may go, also without a change in the input", async () => {
    const { fake, chats, route, send } = setup("here");
    await send();
    fake.provider.isLocalOnly = true;
    const cloud = { ...route, dataRoute: "third_party" as const, place: "elsewhere" as const };
    await chats.send({ chatId: "chat-1", text: "", isResume: true, route: cloud }, () => {});
    expect(chats.store.get().notice).toContain("ใช้เฉพาะโมเดลในเครื่อง");

    await chats.send({ chatId: "chat-1", text: "", isResume: true, route }, () => {});

    expect(chats.store.get().notice).toBe("");
  });
});
