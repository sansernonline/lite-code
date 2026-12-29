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
    expect(chats.store.get().notices.new).toContain("ใช้เฉพาะโมเดลในเครื่อง");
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
    expect(chats.store.get().notices.new).toContain("ยังไม่ได้ส่ง");
  });
});

describe("FR-CONN-06_15d_75_the_place_is_asked_again_before_each_send", () => {
  it("sends nothing when the model moved to a server after the list was read", async () => {
    const { fake, chats, reread, send } = setup("here", false);
    fake.provider.remote = ["m"];

    await send();

    expect(["turn_begin", "provider_request", "usage_record_add"].flatMap((name) => fake.named(name))).toEqual([]);
    expect(fake.named("model_places")).toEqual([{ connectionId: "conn-1", models: ["m"] }]);
    expect(chats.store.get().notices.new).toContain("คลาวด์");
    expect(chats.store.get().drafts.new).toBe("ความลับ");
    expect(reread).toEqual(["conn-1"]);
  });

  it("says that the runtime must be running when it no longer answers", async () => {
    const { fake, chats, send } = setup("here", false);
    fake.fail.model_places = "db_failed";

    await send();

    expect(fake.named("turn_begin")).toEqual([]);
    expect(chats.store.get().notices.new).toContain("ตัวรันโมเดลเปิดอยู่");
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

describe("FR-EXEC-08_15e_83_while_the_place_is_asked", () => {
  /** `release` lets the runtime answer. */
  function held() {
    const made = setup("here", false);
    const { invoke } = made.fake.core;
    let release = () => {};
    const released = new Promise<void>((done) => (release = done));
    made.fake.core.invoke = async (command, args) => {
      if (command === "model_places") await released;
      return invoke(command, args);
    };
    return { ...made, release };
  }

  it.each(["stopEverything", "pause"] as const)("%s leaves the message unsent and in the box", async (how) => {
    const { fake, chats, send, release } = held();
    const sending = send();

    const stopped = chats[how]();
    release();
    await Promise.all([sending, stopped]);

    expect(["turn_begin", "provider_request"].flatMap((name) => fake.named(name))).toEqual([]);
    expect(chats.store.get().notices.new).toContain("ยังไม่ได้ส่ง");
    expect(chats.store.get().drafts.new).toBe("ความลับ");
  });

  it("sends nothing when the stop comes while the question is being stored", async () => {
    const { fake, chats, send } = setup("here", false);
    fake.fail.turn_begin = () => void chats.stopEverything();

    await send();

    expect(fake.named("turn_begin")).toHaveLength(1);
    expect(["brain_run", "provider_request"].flatMap((name) => fake.named(name))).toEqual([]);
  });

  it("stores no question when the stop comes while the chat is being created", async () => {
    const { fake, chats, send } = setup("here", false);
    fake.fail.conversation_create = () => void chats.stopEverything();

    await send();

    expect(fake.named("turn_begin")).toEqual([]);
    expect(chats.store.get().notices.new).toContain("หยุดแล้ว");
    expect(chats.store.get().drafts.new).toBe("ความลับ");
  });

  it("takes a new send at once after a stop, while the runtime still says nothing", async () => {
    const { fake, chats, send, release } = held();
    void send();
    chats.stopEverything();
    await new Promise((done) => setTimeout(done));

    const again = send();
    release();
    await again;

    expect(fake.named("provider_request")).toHaveLength(1);
  });

  it("shows why a message was not sent in its own chat only, also after other chats", async () => {
    const { fake, chats, route } = setup("here", false);
    fake.messages["chat-9"] = [];
    await chats.open("chat-9");
    fake.provider.remote = ["m"];
    await chats.send({ chatId: "chat-9", text: "q", route }, () => {});
    fake.provider.remote = [];

    chats.setDraft("new", "อื่น");
    await chats.send({ chatId: null, text: "อื่น", route }, () => {});

    expect(chats.store.get().notices.new ?? "").toBe("");
    expect(chats.store.get().notices["chat-9"]).toContain("คลาวด์");
  });

  it("can be sent again after a stop", async () => {
    const { fake, chats, send, release } = held();
    const sending = send();
    chats.stopEverything();
    release();
    await sending;

    await send();

    expect(fake.named("provider_request")).toHaveLength(1);
    expect(chats.store.get().notices.new).toBe("");
  });

  it("says why a message of another chat is not taken, and nothing of a second press", async () => {
    const { fake, chats, route, send, release } = held();
    fake.messages["chat-9"] = [];
    await chats.open("chat-9");
    const sending = send();

    await send();
    const afterSecondPress = chats.store.get().notices.new;
    await chats.send({ chatId: "chat-9", text: "อีกแชต", route }, () => {});
    release();
    await sending;

    expect(afterSecondPress ?? "").toBe("");
    // Also after the check of the first message has passed.
    expect(chats.store.get().notices["chat-9"]).toContain("กำลังตรวจโมเดลของอีกข้อความ");
    expect(fake.named("turn_begin")).toHaveLength(1);
  });
});

describe("FR-CONN-06_15e_85_only_what_is_known_is_said", () => {
  it("does not say that a cloud model was local when the runtime no longer answers", async () => {
    const { fake, chats, send } = setup("elsewhere", false);
    fake.fail.model_places = "db_failed";

    await send();

    expect(fake.named("turn_begin")).toEqual([]);
    expect(chats.store.get().notices.new).toContain("ยืนยันไม่ได้ว่าตอนนี้โมเดลนี้รันที่ไหน");
    expect(chats.store.get().notices.new).not.toContain("ในเครื่อง");
  });

  it("does not say that a model moved when nobody knew where it ran", async () => {
    const { fake, chats, send } = setup("unknown", false);
    fake.provider.unplaced = [];

    await send();

    expect(fake.named("turn_begin")).toEqual([]);
    expect(chats.store.get().notices.new).toContain("ตอนนี้ทราบแล้วว่าโมเดลนี้รันที่: ในเครื่อง");
    expect(chats.store.get().notices.new).not.toContain("ที่เดิม");
  });

  it("says only that the place could not be confirmed when the core refuses", async () => {
    const { fake, chats, send } = setup("here", false);
    fake.provider.refusals = ["place_changed"];

    await send();

    const [, shown] = threadView(chats.store.get().threads["chat-1"].rows, null);
    expect(shown).toMatchObject({ notice: expect.stringContaining("ยืนยันไม่ได้แล้วว่าโมเดลนี้ยังรันที่เดิม") });
    expect(shown).toMatchObject({ notice: expect.stringContaining("ตรวจว่าตัวรันเปิดอยู่") });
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
    expect(chats.store.get().notices["chat-1"]).toContain("ใช้เฉพาะโมเดลในเครื่อง");

    await chats.send({ chatId: "chat-1", text: "", isResume: true, route }, () => {});

    expect(chats.store.get().notices["chat-1"]).toBe("");
  });
});
