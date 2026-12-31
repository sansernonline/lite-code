import { describe, expect, it } from "vitest";
import { setup } from "./tool-rig";

/** About 3,000 tokens. */
const long = (name: string) => `${name} ${"word ".repeat(2400)}`;

async function longChat() {
  const rig = setup();
  rig.fake.provider.script = ["one", "two", "three"].map((name) => ({ pieces: [long(name)] }));
  for (const q of ["q1", "q2", "q3"]) await rig.send(q);
  const before = structuredClone(rig.thread().rows);
  const sentBefore = rig.bodies().length;
  const last = () => JSON.stringify(rig.bodies().at(-1).messages);
  const notice = () => rig.chats.store.get().notices["chat-1"];
  return { ...rig, before, last, notice, later: () => rig.bodies().slice(sentBefore) };
}

describe("FR-CTX-14_the_user_sums_up_a_chat_between_two_messages", () => {
  it("TC-CTX-015_the_next_message_goes_with_the_summary_until_it_is_taken_back", async () => {
    const { fake, chats, route, thread, send, before, last, later } = await longChat();
    expect(chats.compact.preview("chat-1")).toMatchObject({ messageCount: 4 });
    expect(chats.compact.inUse("chat-1")).toBeUndefined();

    fake.provider.script = [{ pieces: ["the summary"] }, { pieces: ["four"] }, { pieces: ["five"] }];
    expect(await chats.compact.run("chat-1", route)).toBeNull();
    expect(later()).toHaveLength(1);
    expect(fake.named("usage_record_add").at(-1)!.record).toMatchObject({ kind: "summary", conversationId: "chat-1" });
    expect(fake.named("provider_request").at(-1)).toMatchObject({ conversationId: "chat-1", turnId: undefined });
    expect(thread().rows).toEqual(before);
    const { tokensBefore, tokensAfter } = chats.compact.inUse("chat-1")!;
    expect(tokensAfter).toBeLessThan(tokensBefore / 2);

    await send("q4");
    expect(last()).toMatch(/the summary.*q3.*three.*q4/s);
    expect(last()).not.toMatch(/one word|two word/);

    expect(await chats.compact.revert("chat-1")).toBeNull();
    expect(chats.compact.inUse("chat-1")).toBeUndefined();
    await send("q5");
    expect(last()).toMatch(/one word.*two word.*three.*q4.*q5/s);
    expect(last()).not.toContain("the summary");
  });

  it("TC-CTX-045_stopped_or_failed_it_replaces_nothing", async () => {
    const { fake, chats, route, thread, send, stop, before, last } = await longChat();

    fake.provider.isHeld = true;
    const run = chats.compact.run("chat-1", route);
    expect(thread().isCompacting).toBe(true);
    await expect.poll(() => fake.named("provider_request").length).toBe(4);
    stop();
    expect(await run).toContain("ยกเลิกการย่อแล้ว");
    fake.provider.isHeld = false;
    expect(thread().isCompacting).toBe(false);

    const failed = { status: 400 };
    fake.provider.script = [failed, failed, failed, failed];
    expect(await chats.compact.run("chat-1", route)).toContain("ย่อบริบทไม่สำเร็จ");
    expect(fake.named("compaction_save_by_user")).toEqual([]);
    expect(thread().rows).toEqual(before);

    fake.provider.script = [{ pieces: ["four"] }];
    await send("q4");
    expect(last()).toMatch(/one word.*two word.*three.*q4/s);
  });

  it("holds messages back while it runs, and does not start in the middle of an answer", async () => {
    const { fake, chats, route, send, stop, notice } = await longChat();
    fake.provider.isHeld = true;
    const run = chats.compact.run("chat-1", route);
    await expect.poll(() => fake.named("provider_request").length).toBe(4);
    await send("q4");
    expect(notice()).toContain("กำลังย่อบริบทของแชตนี้");
    expect(fake.named("provider_request")).toHaveLength(4);
    expect(await chats.compact.run("chat-1", route)).toContain("จึงยังย่อไม่ได้");
    stop();
    await run;
  });

  it("a chat for this machine only is not summed up elsewhere", async () => {
    const { fake, chats, route } = await longChat();
    const away = {
      ...route,
      dataRoute: "direct" as const,
      connection: { ...route.connection, dataRoute: "direct" as const },
    };
    fake.provider.isLocalOnly = true;
    const sent = fake.named("provider_request").length;
    expect(await chats.compact.run("chat-1", away)).toBeTruthy();
    expect(fake.named("provider_request")).toHaveLength(sent);
  });

  it("is used in a chat where a question was asked again after it never left", async () => {
    const { fake, chats, route, thread, send, last } = await longChat();
    fake.provider.refusals = ["local_only"];
    await send("q4");
    // As when the summary that had to go first failed.
    const [{ trace }] = fake.named("turn_trace_save").slice(-1);
    await fake.core.invoke("turn_trace_save", {
      turnId: "turn-4",
      trace: { ...trace, status: "error", errorCode: "compaction_failed" },
    });
    await chats.open("chat-1");
    expect(thread().rows.at(-1)!.errorCode).toBe("compaction_failed");
    fake.provider.script = [{ pieces: [long("four")] }, { pieces: ["the summary"] }, { pieces: ["six"] }];
    await send("q4");
    expect(thread().rows.filter((m) => m.contentJson.includes("q4"))).toHaveLength(2);

    expect(await chats.compact.run("chat-1", route)).toBeNull();
    await send("q5");

    expect(last()).toMatch(/the summary.*q4.*four.*q5/s);
    expect(last()).not.toContain("one word");
  });
});
