import { describe, expect, it } from "vitest";
import { setup } from "./tool-rig";

const plan = (patch = {}) => ({ chatId: null, text: "โจทย์\n\n1. ขั้น", noticeKey: "plan", ...patch });

describe("FR-EASE-02_TC-EASE-005_a_job_started_from_the_plan_page", () => {
  it("offers the model no tool when told to", async () => {
    const { chats, route, bodies } = setup();

    await chats.send({ ...plan({ isToolless: true }), route }, () => {});

    expect(bodies()[0].tools).toBeUndefined();
  });

  it("offers the tools otherwise", async () => {
    const { chats, route, bodies } = setup();

    await chats.send({ ...plan(), route }, () => {});

    expect(bodies()[0].tools).toHaveLength(1);
  });

  it("leaves the new chat's draft and notice alone when it cannot be stored", async () => {
    const { fake, chats, route } = setup();
    chats.setDraft("new", "ร่างค้าง");
    fake.fail.turn_begin = "db_failed";

    await chats.send({ ...plan(), route }, () => {});

    expect(chats.store.get().drafts.new).toBe("ร่างค้าง");
    expect(chats.store.get().notices.new).toBeFalsy();
    expect(chats.store.get().notices.plan).toContain("ยังไม่ได้ส่ง");
  });
});

describe("FR-EASE-04_a_fast_round_stays_without_tools", () => {
  const writes: [string, string, string] = ["c1", "fs_read", JSON.stringify({ path: "a.txt" })];

  it("runs no tool the model calls on its own", async () => {
    const { fake, chats, route } = setup();
    fake.provider.script = [{ calls: [writes] }];

    await chats.send({ ...plan({ isToolless: true }), route }, () => {});

    expect(fake.named("tool_call")).toHaveLength(0);
  });

  it("offers none when the same round is asked again, and offers them to the next message", async () => {
    const { chats, route, bodies } = setup();
    await chats.send({ ...plan({ isToolless: true }), route }, () => {});

    await chats.send({ chatId: "chat-1", text: "อีกที", route, isRetry: true }, () => {});
    await chats.send({ chatId: "chat-1", text: "ต่อ", route }, () => {});

    expect(bodies().map((b) => !!b.tools)).toEqual([false, false, true]);
  });
});

describe("FR-EASE-02_a_plan_job_leaves_the_new_chat_alone", () => {
  it("does not hand its empty chat to the new chat's next message, or take that one's", async () => {
    const { fake, chats, route } = setup();
    fake.fail.turn_begin = "db_failed";
    await chats.send({ ...plan(), route }, () => {});
    await chats.send({ chatId: null, text: "จากแชต", route }, () => {});
    delete fake.fail.turn_begin;

    await chats.send({ chatId: null, text: "จากแชต", route }, () => {});

    expect(fake.named("conversation_create").map((a) => a.title)).toEqual(["โจทย์", "จากแชต"]);
  });

  it("keeps the new chat's Mini Brain switch and send-raw choice", async () => {
    const { chats, route } = setup();
    await chats.brain.choose(null, "off");
    await chats.brain.choose(null, "raw");

    await chats.send({ ...plan(), route }, () => {});

    expect(chats.brain.store.get().chats.new).toBe(false);
    expect(chats.brain.store.get().raw.new).toBe(true);
  });
});
