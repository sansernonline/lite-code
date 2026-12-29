/** Row 16e: "วางแผนก่อนทำ" from the send to the approval, over the fake core. */
import { describe, expect, it, vi } from "vitest";
import { PLAN } from "../../../core/plan/sample-plan";
import type { ToolOutcome } from "../../../core/tools/commands";
import { createChats, retryOf } from "./chat-store";
import { threadView } from "./thread-view";
import { group, read, setup } from "./tool-rig";

const PLANNED = [{ pieces: [PLAN] }];
const write = (id: string): [string, string, string] => [
  id,
  "fs_write",
  JSON.stringify({ path: "a.txt", content: "x" }),
];
const NAMES = ["fs_read", "fs_write", "fs_list", "fs_search", "shell", "web", "code", "mcp__x__fs_read"];

function planRig() {
  const rig = setup();
  const { fake, chats, route, thread } = rig;
  const tools = NAMES.map((name) => group(name.startsWith("fs_") ? "builtin:fs" : `builtin:${name}`, name));
  fake.tools.list = { tools, toolSchemaTokens: 10 };
  const base = () => ({ chatId: thread() ? "chat-1" : null, text: "ขอแผน", route });
  const plan = (text = "ขอแผน") => chats.send({ ...base(), text, job: { kind: "plan" } }, () => {});
  const retry = () => chats.send({ ...base(), isRetry: true }, () => {});
  const latest = () => thread().plans.find((p) => p.isLatest)!;
  const approve = (planId = latest().id) => chats.approvePlan({ chatId: "chat-1", planId, route });
  const revise = (planId = latest().id) => chats.revisePlan({ chatId: "chat-1", planId, route });
  const cards = () => threadView(thread().rows, null, thread().plans).flatMap((m) => (m.kind === "ai" && m.plan) || []);
  const toolNames = (at: number) => (rig.bodies()[at].tools ?? []).map((t: any) => t.function.name);
  const system = (at: number) => rig.bodies()[at].messages.find((m: any) => m.role === "system")?.content ?? "";
  /** The app closed and opened again: only the core's data is left. */
  const reopened = async () => {
    const again = createChats(fake.core);
    await again.open("chat-1");
    return again;
  };
  return { ...rig, plan, retry, latest, approve, revise, cards, toolNames, system, reopened, base };
}

async function planned() {
  const rig = planRig();
  rig.fake.provider.script = [...PLANNED];
  await rig.plan();
  return rig;
}

describe("FR-EASE-04_TC-EASE-004_16e_a_planning_round_can_only_read", () => {
  it("offers the three reading tools and nothing else", async () => {
    const { toolNames } = await planned();

    expect(toolNames(0)).toEqual(["fs_read", "fs_list", "fs_search"]);
  });

  it("leaves out reading tools that are off", async () => {
    const { fake, plan, toolNames } = planRig();
    fake.tools.list = {
      tools: [group("builtin:fs", "fs_read", false), group("builtin:fs", "fs_list"), group("builtin:fs", "fs_write")],
      toolSchemaTokens: 0,
    };

    await plan();

    expect(toolNames(0)).toEqual(["fs_list"]);
  });

  it("does not let a write the model calls by itself reach the core, even one always allowed", async () => {
    const { fake, plan, results } = planRig();
    for (const { functions } of fake.tools.list!.tools) functions[0].policy = "allow_always";
    fake.provider.script = [{ calls: [write("w1"), read("r1")] }, ...PLANNED];

    await plan();

    expect(fake.named("tool_call").map((a) => a.call.name)).toEqual(["fs_read"]);
    expect(results()[0]).toContain("จึงไม่ได้ทำ");
  });

  it("sends a reading call through the usual approval", async () => {
    const { fake, plan, chats } = planRig();
    const waiting: ToolOutcome = { state: "awaiting_approval", pendingId: "p1" };
    fake.tools.call = () => waiting;
    fake.provider.script = [{ calls: [read("r1")] }];

    const sending = plan();
    await expect.poll(() => chats.store.get().threads["chat-1"]?.notice).toContain("รออนุมัติ");
    chats.stop("chat-1", Date.now() + 1000);
    await sending;

    expect(fake.named("tool_call")).toHaveLength(1);
  });
});

describe("FR-TOOL-11_16e_only_a_tool_offered_in_the_round_runs", () => {
  it("refuses a name that was not offered in an ordinary round, and lets the model go on", async () => {
    const { fake, send, results, bodies } = setup();
    fake.provider.script = [{ calls: [write("w1")] }, { pieces: ["ได้"] }];

    await send();

    expect(fake.named("tool_call")).toHaveLength(0);
    expect(results()[0]).toContain("จึงไม่ได้ทำ");
    expect(bodies()).toHaveLength(2);
  });

  it("refuses every call once the provider would not take tools", async () => {
    const { fake, send } = setup();
    const refusal = { error: { message: "llama3 does not support tools" } };
    fake.provider.script = [{ status: 400, body: JSON.stringify(refusal) }, { calls: [read("r1")] }];

    await send();

    expect(fake.named("tool_call")).toHaveLength(0);
  });

  it("refuses every call when the list of tools could not be read, and still answers in words", async () => {
    const { fake, send, view } = setup();
    fake.fail.tool_list = "db_failed";
    fake.provider.script = [{ calls: [read("r1")] }];
    await send();
    expect(fake.named("tool_call")).toHaveLength(0);

    fake.provider.script = [{ pieces: ["ตอบได้"] }];
    await send("ต่อ");

    expect(view().at(-1)).toMatchObject({ kind: "ai", text: "ตอบได้", status: "complete" });
  });
});

describe("FR-EASE-04_TC-EASE-004_16e_the_answer_becomes_a_card", () => {
  it("asks for the five parts in the app's own voice, never in the user's stored words", async () => {
    const { system, stored } = await planned();

    for (const heading of ["เป้าหมาย", "ไฟล์ที่จะแก้", "ขั้นตอน", "วิธีตรวจว่าเสร็จ", "ความเสี่ยง"])
      expect(system(0)).toContain(`## ${heading}`);
    expect(system(0)).not.toContain("supersedes");
    expect(stored()[0].blocks).toEqual([{ type: "text", text: "ขอแผน" }]);
  });

  it("shows the plan as a card with the counts of the plan", async () => {
    const { cards, thread } = await planned();

    expect(cards()).toEqual([
      expect.objectContaining({ title: "ย้ายปุ่มบันทึก", rev: 1, stepCount: 3, fileCount: 2, state: "open" }),
    ]);
    const answer = threadView(thread().rows, null, thread().plans).at(-1);
    expect(answer).toMatchObject({ kind: "ai", text: "" });
  });

  it.each([
    ["does not read as a plan", { pieces: ["ตอบธรรมดา"] }],
    ["was cut", { pieces: [PLAN], finishReason: "length" }],
  ])("shows an answer that %s as an ordinary one", async (_, round) => {
    const { fake, plan, cards, view, thread } = planRig();
    fake.provider.script = [round];

    await plan();

    expect(cards()).toEqual([]);
    expect(view().at(-1)).toMatchObject({ text: round.pieces[0] });
    expect(thread().plans.some((p) => p.isLatest)).toBe(false);
  });

  it("shows a stopped plan as an ordinary answer", async () => {
    const { fake, plan, cards, stop, thread } = planRig();
    Object.assign(fake.provider, { isHeld: true, pieces: [PLAN] });

    const sending = plan();
    await expect.poll(() => thread()?.live?.text).toBeTruthy();
    stop();
    await sending;

    expect(cards()).toEqual([]);
  });

  it("makes no card of an ordinary chat's answer that looks like a plan", async () => {
    const { fake, send, cards } = planRig();
    fake.provider.script = [...PLANNED];

    await send();

    expect(cards()).toEqual([]);
  });

  it("keeps the plan at the next start when the app closed before it was kept", async () => {
    const { fake, plan, reopened } = planRig();
    fake.fail.plan_save = "db_failed";
    fake.provider.script = [...PLANNED];
    await plan();
    delete fake.fail.plan_save;

    const again = await reopened();

    expect(again.store.get().threads["chat-1"].plans[0]).toMatchObject({ isLatest: true, bodyMd: PLAN });
  });
});

describe("FR-EASE-04_16e_a_planning_round_asked_again_is_one_still", () => {
  it.each([
    ["nothing came", { status: 500 }],
    ["it was cut", { pieces: ["# แผน"], finishReason: "length" }],
  ])("after a restart, when %s", async (_, round) => {
    const { fake, plan, reopened, base, toolNames, system } = planRig();
    fake.provider.script = [round, { calls: [write("w1")] }, ...PLANNED];
    await plan();
    const again = await reopened();

    await again.send({ ...base(), isRetry: true, isResume: "pieces" in round }, () => {});

    expect(toolNames(1)).toEqual(["fs_read", "fs_list", "fs_search"]);
    expect(system(1)).toContain("## ขั้นตอน");
    expect(fake.named("tool_call")).toHaveLength(0);
  });

  it("asks for the whole plan again when the first one broke off, and gets its card", async () => {
    const { fake, plan, reopened, base, bodies } = planRig();
    fake.provider.script = [{ pieces: ["# แผน\n## เป้าหมาย"] }, ...PLANNED];
    fake.provider.isFinished = false;
    await plan("ย้ายปุ่ม");
    fake.provider.isFinished = true;
    const again = await reopened();
    const shown = () => again.store.get().threads["chat-1"];
    const broken = threadView(shown().rows, null, shown().plans).at(-1)!;
    expect(broken).toMatchObject({ retryLabel: "ลองใหม่" });

    await again.send({ ...base(), ...retryOf(shown().rows, broken.id)!, isRetry: true }, () => {});

    expect(bodies()[1].messages.at(-1)).toMatchObject({ role: "user", content: "ย้ายปุ่ม" });
    expect(shown().plans.at(-1)).toMatchObject({ isLatest: true, bodyMd: PLAN });
  });

  it("sends nothing when the core cannot say what the round was", async () => {
    const { fake, plan, retry, chats, bodies } = planRig();
    fake.provider.script = [{ status: 500 }];
    await plan();
    fake.fail.plan_get = "db_failed";

    await retry();

    expect(bodies()).toHaveLength(1);
    expect(chats.store.get().notices["chat-1"]).toContain("ยังไม่ได้ส่ง");
  });

  it("leaves an ordinary round ordinary", async () => {
    const { fake, send, retry, toolNames, system } = planRig();
    fake.provider.script = [{ status: 500 }];
    await send();

    await retry();

    expect(toolNames(1)).toEqual(NAMES);
    expect(system(1)).toBe("");
  });
});

describe("FR-EASE-04_16e_comments_make_the_next_revision", () => {
  it("sends the comments as the user's words and gets revision 2 under a new id", async () => {
    const { fake, chats, latest, revise, stored, cards, toolNames } = await planned();
    const first = latest().id;
    await chats.addPlanComment("chat-1", first, "ย้ายปุ่ม", "ไม่ต้องย้าย");
    fake.provider.script = [...PLANNED];

    await revise();

    const question = stored()[2].blocks[0].text;
    expect(question).toContain("ย้ายปุ่ม");
    expect(question).toContain("ไม่ต้องย้าย");
    expect(latest()).toMatchObject({ rev: 2, comments: [] });
    expect(latest().id).not.toBe(first);
    expect(cards().map((c) => c.state)).toEqual(["old", "open"]);
    expect(toolNames(1)).toEqual(["fs_read", "fs_list", "fs_search"]);
  });

  it("keeps the comments when the request could not be stored or failed on the way", async () => {
    const { fake, chats, latest, revise, reopened } = await planned();
    await chats.addPlanComment("chat-1", latest().id, "ก", "ข");
    fake.fail.plan_revise = "db_failed";
    await revise();
    expect(latest().comments).toMatchObject([{ text: "ข", sentAt: null }]);
    expect(chats.store.get().notices["chat-1"]).toContain("ยังไม่ได้ส่ง");

    delete fake.fail.plan_revise;
    fake.provider.script = [{ status: 500 }];
    await revise();

    const again = await reopened();
    const kept = again.store.get().threads["chat-1"].plans.find((p) => p.isLatest)!;
    expect(kept).toMatchObject({ rev: 1, comments: [{ text: "ข" }] });
  });

  it("sends nothing without a comment", async () => {
    const { revise, bodies, chats } = await planned();

    await revise();

    expect(bodies()).toHaveLength(1);
    expect(chats.store.get().notices["chat-1"]).toContain("ยังไม่มีความเห็น");
  });

  it("deletes a comment, and says when one could not be kept", async () => {
    const { fake, chats, latest } = await planned();
    await chats.addPlanComment("chat-1", latest().id, "ก", "ข");
    await chats.deletePlanComment("chat-1", latest().comments[0].id);
    expect(latest().comments).toEqual([]);

    fake.fail.plan_comment_add = "db_failed";

    expect(await chats.addPlanComment("chat-1", latest().id, "ก", "ข")).toBe(false);
  });

  it("does not call a comment lost, or a deleted one kept, when only the plans cannot be read again", async () => {
    const { fake, chats, latest } = await planned();
    fake.fail.plan_get = "db_failed";

    expect(await chats.addPlanComment("chat-1", latest().id, "ก", "ข")).toBe(true);
    expect(latest().comments).toMatchObject([{ quote: "ก", text: "ข", sentAt: null }]);

    expect(await chats.deletePlanComment("chat-1", latest().comments[0].id)).toBe(true);
    expect(latest().comments).toEqual([]);
  });
});

describe("FR-EASE-04_16e_going_on_with_the_plan", () => {
  it("does not start while the plan has comments it does not follow, and says so", async () => {
    const { chats, latest, approve, bodies, fake } = await planned();
    await chats.addPlanComment("chat-1", latest().id, "ก", "ห้ามแตะไฟล์ ข");

    await approve();

    expect(fake.named("plan_approve")).toEqual([]);
    expect(bodies()).toHaveLength(1);
    expect(chats.store.get().notices["chat-1"]).toContain("ลบความเห็น");
  });

  it("stays within the plan when the work broke off and is continued", async () => {
    const { fake, approve, send, reopened, base, bodies, system } = await planned();
    fake.provider.script = [{ pieces: ["คุยอย่างอื่น"] }];
    await send("ถามก่อน");
    fake.provider.script = [{ pieces: ["ทำไปครึ่ง"] }, { pieces: ["ต่อ"] }];
    fake.provider.isFinished = false;
    await approve();
    fake.provider.isFinished = true;
    const again = await reopened();

    await again.send({ ...base(), text: "", isRetry: true, isResume: true }, () => {});

    expect(fake.named("plan_approve")).toHaveLength(1);
    expect(system(3)).toContain("approved");
    const sent = bodies()[3].messages.map((m: any) => m.content);
    expect(sent[sent.findIndex((c: string) => c?.startsWith("ดำเนินการต่อตามแผน")) - 1]).toBe(PLAN);
  });

  it("can approve again after an import, when a round that never began was cleared away", async () => {
    const { fake, approve, chats, cards } = await planned();
    fake.fail.message_save = "db_failed";
    await approve();
    delete fake.fail.message_save;
    // The import ended the turn, so the core takes no answer for it any more.
    fake.endTurns();
    await chats.reload();
    await chats.open("chat-1");

    await approve();

    expect(fake.named("plan_approve")).toHaveLength(2);
    expect(cards()[0].state).toBe("approved");
  });

  it("starts one round however fast it is pressed", async () => {
    const { approve, fake, bodies, cards } = await planned();

    await Promise.all([approve(), approve(), approve()]);

    expect(fake.named("plan_approve")).toHaveLength(1);
    expect(bodies()).toHaveLength(2);
    expect(cards()[0].state).toBe("approved");
  });

  it("gives the model the approved revision right before the go-ahead, as the model's own words", async () => {
    const { fake, approve, send, bodies, system } = await planned();
    fake.provider.script = [{ pieces: ["คุยอย่างอื่น"] }, { pieces: ["เริ่มแล้ว"] }];
    await send("ถามก่อน");

    await approve();

    const sent = bodies()[2].messages;
    expect(sent.at(-2)).toMatchObject({ role: "assistant", content: PLAN });
    expect(sent.at(-1).role).toBe("user");
    expect(system(2)).toContain("approved");
    expect(system(2)).not.toContain("ย้ายปุ่มบันทึก");
  });

  it("gives no permission with the approval: every call still goes through the gate", async () => {
    const { fake, approve, toolNames } = await planned();
    fake.provider.script = [{ calls: [write("w1")] }];
    fake.tools.call = () => ({ state: "denied", message: "ไม่อนุญาต" });

    await approve();

    expect(toolNames(1)).toEqual(NAMES);
    expect(fake.named("tool_call").map((a) => a.call.name)).toEqual(["fs_write"]);
    for (const command of ["tool_policy_set", "grant_create", "grant_update", "policy_rule_upsert", "pending_decide"])
      expect(fake.named(command)).toEqual([]);
  });

  it("does not approve an old revision", async () => {
    const { fake, chats, latest, revise, approve, bodies } = await planned();
    const first = latest().id;
    await chats.addPlanComment("chat-1", first, "ก", "ข");
    fake.provider.script = [...PLANNED];
    await revise();

    await approve(first);

    expect(bodies()).toHaveLength(2);
    expect(latest().status).toBe("draft");
  });

  it.each([
    ["was refused before it left", (fake: any) => void (fake.provider.isLocalOnly = true)],
    ["could not be stored", (fake: any) => void (fake.fail.plan_approve = "db_failed")],
    ["failed at the provider", (fake: any) => void (fake.provider.script = [{ status: 500 }])],
    ["had no place for its answer", (fake: any) => void (fake.fail.message_save = "db_failed")],
  ])("is not left approved when the round %s", async (name, breakIt) => {
    const { fake, approve, cards, route, bodies } = await planned();
    if (name.includes("refused")) route.dataRoute = "direct";
    breakIt(fake);

    await approve();
    expect(cards()[0].state).toBe("open");

    route.dataRoute = "on_device";
    fake.provider.isLocalOnly = false;
    for (const command of Object.keys(fake.fail)) delete fake.fail[command];
    const before = bodies().length;
    await approve();
    expect(bodies()).toHaveLength(before + 1);
    expect(cards()[0].state).toBe("approved");
  });

  it("approves again when the round that never began is asked again", async () => {
    const { fake, approve, reopened, base, cards, system } = await planned();
    fake.provider.script = [{ status: 500 }];
    await approve();
    const again = await reopened();

    await again.send({ ...base(), isRetry: true }, () => {});

    expect(fake.named("plan_approve")).toHaveLength(2);
    expect(system(2)).toContain("approved");
    expect(cards()).toHaveLength(1);
  });

  it("says what is in the way when the round is asked again after a comment was added", async () => {
    const { fake, chats, approve, retry, latest } = await planned();
    fake.provider.script = [{ status: 500 }];
    await approve();
    await chats.addPlanComment("chat-1", latest().id, "ก", "ห้ามแตะไฟล์ ข");

    await retry();

    expect(fake.named("plan_approve")).toHaveLength(1);
    expect(chats.store.get().notices["chat-1"]).toContain("ลบความเห็น");
  });
});

describe("FR-UI-12_16e_the_way_of_working_belongs_to_the_chat", () => {
  it("goes along to the chat that the first message creates", async () => {
    const { fake, chats, route } = planRig();
    fake.provider.script = [...PLANNED];
    chats.setMode("new", "agent");

    await chats.send({ chatId: null, text: "ขอแผน", route, job: { kind: "plan" } }, (id) => chats.takeDraft(id));

    expect(chats.store.get().modes).toEqual({ "chat-1": "agent" });
  });

  it("goes along also when the user left the new chat before it was made", async () => {
    const { fake, chats, route } = planRig();
    fake.provider.script = [...PLANNED];
    chats.setMode("new", "agent");

    await chats.send({ chatId: null, text: "ขอแผน", route, job: { kind: "plan" } }, () => {});

    expect(chats.store.get().modes).toEqual({ "chat-1": "agent" });
  });

  it("does not change the round that is running", async () => {
    const { fake, plan, chats, toolNames, thread } = planRig();
    fake.tools.call = async () => {
      chats.setMode("chat-1", "chat");
      return { state: "done", result: { origin: "file_content", content: "x", truncated: false } };
    };
    fake.provider.script = [{ calls: [read("r1")] }, ...PLANNED];

    await plan();

    expect(toolNames(1)).toEqual(["fs_read", "fs_list", "fs_search"]);
    expect(thread().plans[0].isLatest).toBe(true);
  });
});

describe("NFR-SEC_16e_logs_hold_no_plan_or_comment", () => {
  it("logs only the code of what failed", async () => {
    const lines: string[] = [];
    for (const level of ["error", "warn", "info", "log"] as const)
      vi.spyOn(console, level).mockImplementation((...args) => void lines.push(JSON.stringify(args)));
    const { fake, plan, chats, latest, revise, approve } = planRig();
    fake.provider.script = [...PLANNED];
    await plan();
    fake.fail.plan_approve = "db_failed";
    await approve();
    await chats.addPlanComment("chat-1", latest().id, "ย้ายปุ่ม", "ความลับ");
    for (const command of ["plan_revise", "plan_comment_add", "plan_comment_delete", "plan_get"])
      fake.fail[command] = "db_failed";

    await revise();
    await chats.addPlanComment("chat-1", latest().id, "ย้ายปุ่ม", "ความลับ");
    await chats.open("chat-1");
    vi.restoreAllMocks();

    expect(lines.length).toBeGreaterThan(0);
    expect(lines.join("\n")).not.toMatch(/ความลับ|ย้ายปุ่ม/);
  });
});
