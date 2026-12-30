/** The model's tool loop on the real path: chat store, turn, adapter and a fake core and provider. */
import { describe, expect, it, vi } from "vitest";
import { fakeCore } from "../../../core/chat/fake-core";
import { createChats, retryOf } from "./chat-store";
import { threadView } from "./thread-view";
import { STOPPED_MIDWAY } from "../../../core/tools/run-call";
import { expectSendable, group, read, setup } from "./tool-rig";

vi.mock("../../../core/tools/offered", () => ({ ARE_TOOLS_OFFERED: true }));

describe("FR-TOOL-01_the_tool_loop", () => {
  it("runs a call and gives the result back until the model asks for nothing", async () => {
    const { fake, send, bodies, stored, view } = setup();
    fake.provider.script = [{ pieces: ["ขอดูก่อน"], calls: [read("c1")] }, { pieces: ["เสร็จแล้ว"] }];
    fake.tools.call = () => ({ state: "done", result: { origin: "file_content", content: "hello", truncated: false } });

    await send();

    expect(fake.named("tool_call")).toEqual([
      { call: { conversationId: "chat-1", runId: "turn-1", callId: "c1", name: "fs_read", args: { path: "a.txt" } } },
    ]);
    expect(bodies()[0].tools[0].function.name).toBe("fs_read");
    expect(bodies()[1].messages.at(-1)).toEqual({ role: "tool", tool_call_id: "c1", content: "hello" });
    expect(stored().map((m) => [m.role, m.origin])).toEqual([
      ["user", "user"],
      ["assistant", "model"],
      ["tool", "file_content"],
      ["assistant", "model"],
    ]);
    expect(view()).toHaveLength(2);
    expect(view()[1]).toMatchObject({ text: "ขอดูก่อน\n\nเสร็จแล้ว", status: "complete" });
    expect(fake.named("usage_record_add")).toHaveLength(2);
    expect(fake.named("turn_trace_save")).toHaveLength(1);
  });

  it("answers several calls of one reply, each with its own result and one run id", async () => {
    const { fake, send, bodies } = setup();
    fake.provider.script = [{ calls: [read("c1", "a"), read("c2", "b")] }, { pieces: ["จบ"] }];

    await send();

    expect(fake.named("tool_call").map((a) => [a.call.callId, a.call.runId])).toEqual([
      ["c1", "turn-1"],
      ["c2", "turn-1"],
    ]);
    expectSendable(bodies()[1].messages);
  });

  it("gives ids of its own to calls a server numbered the same", async () => {
    const { fake, send, bodies } = setup();
    fake.provider.script = [{ calls: [read("call_0")] }, { calls: [read("call_0")] }, { pieces: ["จบ"] }];

    await send();

    const ids = fake.named("tool_call").map((a) => a.call.callId);
    expect(new Set(ids).size).toBe(2);
    expectSendable(bodies()[2].messages);
  });

  it("returns unreadable arguments to the model without running anything", async () => {
    const { fake, send, results, bodies } = setup();
    fake.provider.script = [{ calls: [["c1", "fs_read", "{not json"]] }, { pieces: ["จบ"] }];

    await send();

    expect(fake.named("tool_call")).toHaveLength(0);
    expect(results()[0]).toContain("JSON");
    expectSendable(bodies()[1].messages);
  });

  it("stops after 25 rounds and says so", async () => {
    const { fake, send, view, results } = setup();
    fake.provider.script = Array.from({ length: 30 }, (_, i) => ({ calls: [read(`c${i}`)] }));

    await send();

    expect(fake.named("provider_request")).toHaveLength(25);
    expect(fake.named("tool_call")).toHaveLength(24);
    expect(results()).toHaveLength(25);
    expect(view()[1]).toMatchObject({ notice: expect.stringContaining("รอบ") });
  });

  it("FR-CONN-06_15d_75_ends_when_the_model_moved_between_two_rounds, with a record of the first only", async () => {
    const { fake, send, view } = setup();
    fake.provider.script = [{ calls: [read("c1")] }];
    fake.provider.refusals = ["", "place_changed"];

    await send();

    const sent = fake.named("provider_request").map(({ turnId, place }) => ({ turnId, place }));
    expect(sent).toEqual(Array(2).fill({ turnId: "turn-1", place: "here" }));
    expect(fake.named("usage_record_add")).toHaveLength(1);
    expect(view().at(-1)).toMatchObject({ notice: expect.stringContaining("แอปไม่ได้ส่งคำขอนี้") });
  });

  it("asks again, keeping the results, when the round after a call failed", async () => {
    const { fake, send, chats, thread } = setup();
    fake.provider.script = [
      { pieces: ["ขอดูก่อน"], calls: [read("c1")] },
      { status: 500, body: "boom" },
    ];
    await send();

    const view = threadView(thread().rows, null).at(-1)!;

    expect(retryOf(thread().rows, view.id)).toMatchObject({ isResume: true });
    expect(chats.store.get().unsaved).toEqual([]);
  });

  it("sends no tool field when every tool is off", async () => {
    const { fake, send, bodies } = setup();
    fake.tools.list = { tools: [group("builtin:fs", "fs_read", false)], toolSchemaTokens: 0 };

    await send();

    expect(bodies()[0]).not.toHaveProperty("tools");
    expect(bodies()[0]).not.toHaveProperty("tool_choice");
  });

  it("keeps the chat going with a model that takes no tools, and says so", async () => {
    const { fake, send, bodies, thread, view } = setup();
    fake.provider.script = [
      { status: 400, body: '{"error":{"message":"llama3 does not support tools"}}' },
      { pieces: ["คุยได้"] },
    ];

    await send();

    expect(bodies()).toHaveLength(2);
    expect(bodies()[1]).not.toHaveProperty("tools");
    expect(view()[1]).toMatchObject({ text: "คุยได้", status: "complete" });
    expect(thread().notice).toContain("เครื่องมือ");
  });
});

describe("FR-TOOL-10_waiting_for_the_user", () => {
  const waiting = (fake: ReturnType<typeof fakeCore>) => {
    fake.tools.call = (call) => {
      fake.tools.pending.push({
        pendingId: "p1",
        conversationId: call.conversationId,
        runId: call.runId,
        callId: call.callId,
        toolKey: "builtin:fs_write",
        args: call.args,
        title: "t",
        target: "",
        outside: false,
        advice: null,
        asksEveryTime: false,
        risk: 1,
        waitingSince: 0,
      });
      fake.emit("pending:created", { pendingId: "p1" });
      return { state: "awaiting_approval", pendingId: "p1" };
    };
    fake.provider.script = [{ calls: [read("c1")] }, { pieces: ["จบ"] }];
  };

  it("goes on with the result once approved", async () => {
    const { fake, chats, send, results, thread } = setup();
    waiting(fake);
    const sending = send();
    await vi.waitFor(() => expect(thread()?.notice).toContain("รออนุมัติ"));
    expect(chats.tools.countFor("chat-1")).toBe(1);
    expect(fake.named("provider_request")).toHaveLength(1);

    await chats.tools.approve("p1", "this_call");
    await sending;

    expect(results()).toEqual(["approved run"]);
    expect(chats.tools.countFor()).toBe(0);
  });

  it("tells the model the user refused, and the turn goes on", async () => {
    const { fake, chats, send, results, view } = setup();
    waiting(fake);
    const sending = send();
    await vi.waitFor(() => expect(chats.tools.countFor()).toBe(1));

    await chats.tools.reject("p1");
    await sending;

    expect(results()[0]).toContain("ไม่อนุญาต");
    expect(view()[1]).toMatchObject({ text: "จบ", status: "complete", calls: [{ state: "refused" }] });
  });

  it("says a tool that ran and failed did not succeed", async () => {
    const { fake, send, view } = setup();
    fake.tools.call = () => ({
      state: "done",
      result: { origin: "tool_result", content: "exit 1", truncated: false, isError: true },
    });
    fake.provider.script = [{ calls: [read("c1")] }, { pieces: ["จบ"] }];

    await send();

    expect(view()[1]).toMatchObject({ calls: [{ name: "fs_read", state: "failed", result: "exit 1" }] });
  });

  it.each(["stop", "stopEverything"] as const)("leaves nothing waiting after %s", async (how) => {
    const { fake, chats, send, results, stop, bodies, view } = setup();
    waiting(fake);
    const sending = send();
    await vi.waitFor(() => expect(chats.tools.countFor()).toBe(1));

    if (how === "stop") stop();
    else chats.stopEverything();
    await sending;

    expect(fake.tools.pending).toEqual([]);
    expect(results()).toHaveLength(1);
    expect(fake.named("provider_request")).toHaveLength(1);
    expect(view()[1]).toMatchObject({ status: "stopped" });
    fake.provider.script = [{ pieces: ["ต่อ"] }];
    await send("อีกข้อ");
    expectSendable(bodies()[1].messages);
  });

  it("goes on with what core brought back when a new setting released the request", async () => {
    const { fake, chats, send, results } = setup();
    waiting(fake);
    const sending = send();
    await vi.waitFor(() => expect(chats.tools.countFor()).toBe(1));

    fake.tools.pending.length = 0;
    fake.emit("pending:resolved", { pendingId: "p1", resolution: "approved" });
    fake.emit("pending:outcome", {
      pendingId: "p1",
      outcome: { state: "done", result: { origin: "tool_result", content: "released run", truncated: false } },
    });
    await sending;

    expect(results()).toEqual(["released run"]);
    expect(chats.tools.approvals.isApproved("p1")).toBe(true);
    await vi.waitFor(() => expect(chats.tools.countFor()).toBe(0));
  });

  it("does not call a released call not done when the stop comes before core's event", async () => {
    const { fake, chats, send, results, stop } = setup();
    waiting(fake);
    // Core has let it go and it is running; the event saying so is still on its way.
    fake.tools.decideRefusal = "คำขอนี้ตัดสินไปแล้ว (อนุญาตเมื่อ 10:00)";
    const sending = send();
    await vi.waitFor(() => expect(chats.tools.countFor()).toBe(1));

    stop();
    await sending;

    expect(results()).toEqual([STOPPED_MIDWAY]);
  });

  it("ends the turn when the core says an emergency stop cancelled the request", async () => {
    const { fake, chats, send, results } = setup();
    waiting(fake);
    const sending = send();
    await vi.waitFor(() => expect(chats.tools.countFor()).toBe(1));

    fake.emit("pending:resolved", { pendingId: "p1", resolution: "cancelled" });
    await sending;

    expect(results()).toHaveLength(1);
  });
});

describe("FR-CTX-15_13b_tool_messages_are_kept", () => {
  it("are there after the app starts again, and go with the next question", async () => {
    const { fake, route, send, view } = setup();
    fake.provider.script = [{ calls: [read("c1")] }, { pieces: ["จบ"] }];
    await send();

    const reopened = createChats(fake.core);
    await reopened.open("chat-1");
    await reopened.send({ chatId: "chat-1", text: "ต่อ", route }, () => {});

    const body = JSON.parse(fake.named("provider_request").at(-1)!.request.body);
    expectSendable(body.messages);
    expect(body.messages.map((m: { role: string }) => m.role)).toEqual([
      "user",
      "assistant",
      "tool",
      "assistant",
      "user",
    ]);
    expect(view()).toHaveLength(2);
  });

  it("are written again when a save failed, and nothing runs while they cannot be", async () => {
    const { fake, chats, send, results } = setup();
    fake.provider.script = [{ calls: [read("c1")] }, { pieces: ["จบ"] }];
    fake.fail.message_save = (args) => (args.status === "streaming" ? undefined : "db_failed");

    await send();

    expect(fake.named("tool_call")).toHaveLength(0);
    delete fake.fail.message_save;
    await chats.saveAgain("chat-1");
    expect(chats.store.get().unsaved).toEqual([]);
    expect(results()).toHaveLength(1);
  });
});
