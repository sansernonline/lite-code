/** The tool loop's edges: stopping, cut answers, retrying, saving, and the store the screens use. */
import { describe, expect, it, vi } from "vitest";
import { fakeCore } from "../../../core/chat/fake-core";
import { createApprovals, STOPPED_BY_USER } from "../../../core/tools/approvals";
import type { ToolOutcome } from "../../../core/tools/commands";
import { createChats, retryOf } from "./chat-store";
import { threadView } from "./thread-view";
import { createToolStore } from "./tool-store";
import { expectSendable, group, read, setup } from "./tool-rig";

const offered = vi.hoisted(() => ({ value: true }));
vi.mock("../../../core/tools/offered", () => ({
  get ARE_TOOLS_OFFERED() {
    return offered.value;
  },
}));

type Fake = ReturnType<typeof fakeCore>;

const request = (conversationId = "chat-1", runId = "turn-1", callId = "c1") => ({
  pendingId: "p1",
  conversationId,
  runId,
  callId,
  toolKey: "builtin:fs",
  args: {},
  title: "t",
  target: "",
  outside: false,
  advice: null,
  asksEveryTime: false,
  risk: 1,
  waitingSince: 0,
});
const waiting = (fake: Fake) => {
  fake.tools.call = () => {
    fake.tools.pending.push(request());
    fake.emit("pending:created", { pendingId: "p1" });
    return { state: "awaiting_approval", pendingId: "p1" };
  };
};
const failedRound = { status: 500, body: "boom" };
const last = (view: ReturnType<typeof threadView>) => view.at(-1)!;

describe("FR-TOOL-10_stopping", () => {
  it.each(["stop", "stopEverything"] as const)("stores a call that waited as not run after %s", async (how) => {
    const { fake, chats, send, results, stop } = setup();
    waiting(fake);
    fake.provider.script = [{ calls: [read("c1")] }];
    const sending = send();
    await vi.waitFor(() => expect(chats.tools.countFor()).toBe(1));

    if (how === "stop") stop();
    else chats.stopEverything();
    await sending;

    expect(results()).toEqual([STOPPED_BY_USER]);
    await expect(chats.tools.approve("p1", "this_call")).rejects.toBeDefined();
  });

  it("cancels in the fake core too, which then refuses a decision", async () => {
    const fake = fakeCore();
    fake.tools.pending.push(request());

    await fake.core.invoke("emergency_stop", {});

    await expect(
      fake.core.invoke("pending_decide", { pendingId: "p1", decision: "approve", scope: "this_call" }),
    ).rejects.toBeDefined();
  });

  it("says an approved call that was still running may have run", async () => {
    const { fake, chats, send, results, stop } = setup();
    waiting(fake);
    fake.provider.script = [{ calls: [read("c1")] }];
    let finish = () => {};
    const running = new Promise<void>((resolve) => (finish = resolve));
    const invoke = fake.core.invoke;
    fake.core.invoke = async (command, args) => {
      if (command !== "pending_decide") return invoke(command, args);
      if (args!.decision === "reject") throw "คำขอนี้ตัดสินไปแล้ว";
      await running;
      return invoke(command, args);
    };
    const sending = send();
    await vi.waitFor(() => expect(chats.tools.countFor()).toBe(1));
    const approving = chats.tools.approve("p1", "this_call").catch(() => {});

    stop();
    await sending;
    finish();
    await approving;

    expect(results()[0]).toContain("อาจทำไปแล้ว");
  });

  it("refuses a request the core opened after the stop", async () => {
    const { fake, chats, send, stop } = setup();
    let open = (_: ToolOutcome) => {};
    fake.tools.call = () => new Promise<ToolOutcome>((resolve) => (open = resolve));
    fake.provider.script = [{ calls: [read("c1")] }];
    const sending = send();
    await vi.waitFor(() => expect(fake.named("tool_call")).toHaveLength(1));
    stop();
    await sending;

    fake.tools.pending.push(request());
    open({ state: "awaiting_approval", pendingId: "p1" });

    await vi.waitFor(() => expect(fake.tools.pending).toEqual([]));
    expect(fake.named("pending_decide")).toEqual([{ pendingId: "p1", decision: "reject", scope: "this_call" }]);
    expect(chats.tools.countFor()).toBe(0);
  });

  it("remembers a cancel that arrives before anyone waits for it", async () => {
    const approvals = createApprovals({ decide: vi.fn() });

    approvals.cancel("p1");

    await expect(approvals.wait("p1")).resolves.toEqual({ state: "denied", message: STOPPED_BY_USER });
  });

  it("reads the open requests again after a stop of everything", async () => {
    const fake = fakeCore();
    fake.tools.pending.push(request());
    // No events: only the stop's own refresh can clear the list.
    const chats = createChats({ ...fake.core, listen: undefined });
    await vi.waitFor(() => expect(chats.tools.countFor()).toBe(1));

    chats.stopEverything();

    await vi.waitFor(() => expect(chats.tools.countFor()).toBe(0));
  });
});

describe("FR-TOOL-01_a_cut_answer_runs_nothing", () => {
  it.each([
    ["length", "ความยาวสูงสุด"],
    ["content_filter", "กรอง"],
  ])("when it ends with %s, and says why", async (finishReason, notice) => {
    const { fake, send, results, view, bodies } = setup();
    fake.provider.script = [{ calls: [read("c1")], finishReason }];

    await send();

    expect(fake.named("tool_call")).toHaveLength(0);
    expect(results()[0]).toContain("ถูกตัด");
    expect(fake.named("provider_request")).toHaveLength(1);
    expect(last(view())).toMatchObject({ status: "complete", notice: expect.stringContaining(notice) });
    await send("ต่อ");
    expectSendable(bodies()[1].messages);
  });

  it.each(["max_tokens", "model_context_window_exceeded", "refusal"])("on Anthropic with %s", async (stopReason) => {
    const { fake, send } = setup("anthropic");
    fake.provider.script = [{ calls: [read("c1")], stopReason }];

    await send();

    expect(fake.named("tool_call")).toHaveLength(0);
    expect(fake.named("provider_request")).toHaveLength(1);
  });

  it("when the stream was cut after a call", async () => {
    const { fake, send, results, view } = setup("anthropic");
    fake.provider.script = [{ calls: [read("c1")], stopReason: "" }];

    await send();

    expect(fake.named("tool_call")).toHaveLength(0);
    expect(results()).toHaveLength(1);
    expect(fake.named("provider_request")).toHaveLength(1);
    expect(last(view())).not.toMatchObject({ status: "complete" });
  });
});

describe("FR-MDL-02_the_loop_on_anthropic", () => {
  it("runs a tool stream and sends its result back in Anthropic's shape", async () => {
    const { fake, send, bodies, view } = setup("anthropic");
    fake.provider.script = [{ pieces: ["ดูก่อน"], calls: [read("toolu_1")] }, { pieces: ["จบ"] }];

    await send();

    expect(fake.named("tool_call")[0].call.args).toEqual({ path: "a.txt" });
    expect(bodies()[0].tools[0]).toMatchObject({ name: "fs_read", input_schema: { type: "object" } });
    expect(bodies()[1].messages.at(-1).content[0]).toMatchObject({ type: "tool_result", tool_use_id: "toolu_1" });
    expect(last(view())).toMatchObject({ text: "ดูก่อน\n\nจบ", status: "complete" });
  });
});

describe("NFR-REL-02_retrying_a_turn_with_tools", () => {
  it.each([["ขอดูก่อน"], [""]])("goes on from the results, running nothing again (text %j)", async (text) => {
    const { fake, chats, route, send, thread, view } = setup();
    fake.provider.script = [{ pieces: text ? [text] : [], calls: [read("c1")] }, failedRound];
    await send();
    const bubble = last(view());

    expect(bubble).toMatchObject({ retryLabel: "ลองต่อ" });
    const retry = retryOf(thread().rows, bubble.id)!;
    expect(retry).toEqual({ text: "", isResume: true });
    fake.provider.script = [{ pieces: ["จบ"] }];
    await chats.send({ chatId: "chat-1", route, ...retry }, () => {});

    expect(fake.named("tool_call")).toHaveLength(1);
  });

  it("keeps the results when the answer before them is cut back to", async () => {
    const { fake, chats, route, send, bodies } = setup();
    fake.provider.script = [{ pieces: ["ข้อแรก"] }];
    await send();
    fake.provider.script = [{ calls: [read("c1")] }, failedRound];
    await send("ข้อสอง");

    fake.provider.script = [{ pieces: ["จบ"] }];
    await chats.send({ chatId: "chat-1", text: "", isResume: true, route }, () => {});

    const sent = bodies().at(-1)!.messages;
    expect(sent.map((m: { role: string }) => m.role)).toEqual([
      "user",
      "assistant",
      "user",
      "assistant",
      "tool",
      "user",
    ]);
  });

  it("does not continue the words of an answer that made calls", async () => {
    const { fake, chats, route, send, bodies } = setup();
    fake.provider.script = [{ pieces: ["ขอดูก่อน"], calls: [read("c1")] }, { pieces: ["จบ"] }];
    await send();
    // As after a crash between the call's answer and its result.
    fake.messages["chat-1"].splice(2);
    await chats.reload();
    await chats.open("chat-1");

    await chats.send({ chatId: "chat-1", text: "", isResume: true, route }, () => {});

    // Asked to go on, not to finish a sentence: that would lose the calls behind it.
    expect(bodies().at(-1)!.messages.at(-1).content).toBe("ลองต่อจากคำตอบที่ค้างไว้");
  });

  it("shows a turn that ends in a result as unfinished, with a way on", async () => {
    const { fake, send, chats, thread } = setup();
    fake.provider.script = [{ calls: [read("c1")] }, { pieces: ["จบ"] }];
    await send();
    const rows = thread().rows.slice(0, 3);
    rows[1] = { ...rows[1], turnStatus: "error", errorCode: "interrupted" };

    expect(last(threadView(rows, null))).toMatchObject({
      status: "failed",
      retryLabel: "ลองต่อ",
      notice: expect.stringContaining("แอปปิด"),
    });
    expect(chats.store.get().unsaved).toEqual([]);
  });
});

describe("FR-CTX-15_what_is_stored", () => {
  it("gives ids of its own to a call numbered like one of an earlier turn", async () => {
    const { fake, send, bodies } = setup();
    fake.provider.script = [{ calls: [read("call_0")] }, { pieces: ["จบ"] }];
    await send();
    fake.provider.script = [{ calls: [read("call_0")] }, { pieces: ["จบ"] }];

    await send("อีกข้อ");

    expect(new Set(fake.named("tool_call").map((a) => a.call.callId)).size).toBe(2);
    expectSendable(bodies().at(-1)!.messages);
  });

  it("tells the model that a result was cut", async () => {
    const { fake, send, results } = setup();
    fake.tools.call = () => ({ state: "done", result: { origin: "tool_result", content: "ab", truncated: true } });
    fake.provider.script = [{ calls: [read("c1")] }, { pieces: ["จบ"] }];

    await send();

    expect(results()[0]).toContain("ถูกตัด");
  });

  it("closes a turn whose result could not be saved with an error, not as stopped", async () => {
    const { fake, chats, send, view } = setup();
    fake.provider.script = [{ pieces: ["ขอดูก่อน"], calls: [read("c1")] }];
    fake.fail.tool_message_save = "db_failed";
    await send();

    delete fake.fail.tool_message_save;
    await chats.saveAgain("chat-1");

    const rows = fake.messages["chat-1"];
    expect(rows.at(-1)).toMatchObject({ role: "assistant", status: "error" });
    expect(fake.named("turn_trace_save")[0].trace).toMatchObject({ status: "error", errorCode: "save_failed" });
    expect(last(view())).toMatchObject({ status: "stream_dropped", notice: expect.stringContaining("บันทึก") });
  });
});

describe("FR-TOOL-01_models_without_tools", () => {
  it("is said only of a refusal in the first round", async () => {
    const { fake, send, thread } = setup();
    fake.provider.script = [
      { calls: [read("c1")] },
      { status: 400, body: '{"error":{"message":"tools: bad request"}}' },
    ];

    await send();

    expect(fake.named("provider_request")).toHaveLength(2);
    expect(thread().notice).not.toContain("เรียกเครื่องมือไม่ได้");
  });
});

describe("D158_tools_not_offered_yet", () => {
  it("sends no tool field, runs no call a model makes anyway and does not ask again", async () => {
    offered.value = false;
    const { fake, send, bodies, results } = setup();
    fake.provider.script = [{ calls: [read("c1")] }, { pieces: ["จบ"] }];

    await send();
    offered.value = true;

    expect(bodies()).toHaveLength(1);
    expect(bodies()[0]).not.toHaveProperty("tools");
    expect(fake.named("tool_call")).toHaveLength(0);
    expect(results()[0]).toContain("ยังไม่เปิด");
  });

  it("is what the app ships with", async () => {
    const real = await vi.importActual<{ ARE_TOOLS_OFFERED: boolean }>("../../../core/tools/offered");

    expect(real.ARE_TOOLS_OFFERED).toBe(true);
  });
});

describe("FR-TOOL-11_FR-FS-11_the_store_the_screens_use", () => {
  it("has the open requests as soon as it exists", async () => {
    const fake = fakeCore();
    fake.tools.pending.push(request());

    const store = createToolStore(fake.core);

    await vi.waitFor(() => expect(store.countFor()).toBe(1));
  });

  it("switches a tool and reads the switches back", async () => {
    const fake = fakeCore();
    fake.tools.list = { tools: [group("builtin:fs", "fs_read")], toolSchemaTokens: 10 };
    const tools = createToolStore(fake.core);
    await tools.loadTools("c");
    expect(tools.store.get().chats.c.tools[0].enabled).toBe(true);
    const before = fake.named("tool_list").length;

    await tools.setTool("c", "builtin:fs", false);

    expect(fake.named("thread_tool_set")).toEqual([{ conversationId: "c", toolKey: "builtin:fs", enabled: false }]);
    expect(fake.named("tool_list").length).toBe(before + 1);
  });

  it("adds and removes rules, reading them back", async () => {
    const tools = createToolStore(fakeCore().core);
    const rule = { kind: "command" as const, value: "git status *" };
    await tools.loadRules();

    await tools.addRule(rule);
    expect(tools.store.get().rules).toEqual([rule]);
    await tools.removeRule(rule);

    expect(tools.store.get().rules).toEqual([]);
  });

  it("creates, changes and revokes grants, reading them back", async () => {
    const tools = createToolStore(fakeCore().core);
    await tools.loadGrants("c");

    await tools.createGrant({ level: "read_only", expiry: "1h" });
    expect(tools.store.get().grants).toHaveLength(1);
    await tools.updateGrant({ grantId: "g1", level: "rw_ask" });
    expect(tools.store.get().grants![0].level).toBe("rw_ask");
    await tools.revokeGrant("g1");

    expect(tools.store.get().grants![0].status).toBe("revoked");
  });

  it("reads the grants again when one expires", async () => {
    const fake = fakeCore();
    const tools = createToolStore(fake.core);
    await tools.loadGrants("c");
    fake.tools.grants.push({ id: "g1", status: "expired" } as never);

    fake.emit("grant:expired", { grantId: "g1" });

    await vi.waitFor(() => expect(tools.store.get().grants).toHaveLength(1));
  });

  it("FR-EASE-07 TC-EASE-009 clears the failed mark however the list is read again", async () => {
    const fake = fakeCore();
    const tools = createToolStore(fake.core);
    fake.fail.grant_list = "db_failed";
    await tools.loadGrants("c").catch(() => {});
    expect(tools.store.get().unread.grants).toBe(true);
    delete fake.fail.grant_list;

    await tools.createGrant({ level: "read_only", expiry: "1h" });

    expect(tools.store.get().unread.grants).toBe(false);
    expect(tools.store.get().grants).toHaveLength(1);
  });

  it("FR-EASE-07 TC-EASE-009 never shows the grants of one chat as those of another", async () => {
    const fake = fakeCore();
    const tools = createToolStore(fake.core);
    fake.tools.grants.push({ id: "g1", status: "active" } as never);
    await tools.loadGrants("c");
    fake.fail.grant_list = "db_failed";

    await tools.loadGrants("d").catch(() => {});

    expect(tools.store.get().grants).toBeNull();
  });
});
