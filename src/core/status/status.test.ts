import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import {
  STATUS_CATALOG,
  WORK_STATUSES,
  alreadyDecidedMessage,
  applyStatusEvent,
  approveBatch,
  batchApprovable,
  countUnseen,
  decide,
  markSeen,
  pendingList,
  pendingSummary,
  resumeItem,
  rollUp,
  rowStatusText,
  statusDisplay,
  waitingSeconds,
  type PendingDecision,
  type WorkItem,
  type WorkStatus,
} from "./index";

const NOW = new Date(2026, 11, 18, 9, 5).getTime();
const defs = Object.values(STATUS_CATALOG);
const item = (id: string, status: WorkStatus, parentId: string | null = null): WorkItem => ({
  id,
  parentId,
  status,
  seenAt: null,
});
const pending = (id: string, over: Partial<PendingDecision> = {}): PendingDecision => ({
  id,
  workItemId: "w1",
  source: "chat",
  kind: "command_approval",
  risk: 1,
  usesNetwork: false,
  touchesOutsideFolder: false,
  waitingSince: NOW,
  resolvedAt: null,
  outcome: null,
  ...over,
});

describe("status catalog", () => {
  it("FR-STAT-01 TC-STAT-001 has all 12 statuses in one catalog with name, colour token, shape, label and motion", () => {
    const tokens = readFileSync("src/styles/tokens.css", "utf8");

    expect(Object.keys(STATUS_CATALOG).sort()).toEqual([...WORK_STATUSES].sort());
    expect(WORK_STATUSES).toHaveLength(12);
    for (const d of defs) {
      expect(tokens).toContain(`--${d.colorToken}:`);
      expect(d.shape).not.toBe("");
      expect(d.label).not.toBe("");
      expect(typeof d.animated).toBe("boolean");
    }
  });

  it("FR-STAT-02 TC-STAT-002 never leaves a pair of statuses apart by colour alone", () => {
    expect(defs).toHaveLength(12);
    const pairs = defs.flatMap((a, i) => defs.slice(i + 1).map((b) => [a, b] as const));

    const colourOnly = pairs.filter(([a, b]) => a.colorToken !== b.colorToken && a.shape === b.shape);
    const sameColourSameShape = pairs.filter(([a, b]) => a.colorToken === b.colorToken && a.shape === b.shape);

    expect(colourOnly).toEqual([]);
    expect(sameColourSameShape).toEqual([]);
  });

  it("FR-STAT-03 TC-STAT-003 animates only brain_processing and running", () => {
    const moving = defs.filter((d) => d.animated).map((d) => d.name);

    expect(moving.sort()).toEqual(["brain_processing", "running"]);
  });

  it("FR-STAT-04 TC-STAT-004 gives awaiting_approval its own static shape and a wait counter that grows", () => {
    const p = pending("p1", { waitingSince: NOW });
    const others = defs.filter((d) => d.name !== "awaiting_approval");

    expect(others.map((d) => d.shape)).not.toContain(STATUS_CATALOG.awaiting_approval.shape);
    expect(waitingSeconds(p, NOW + 60_000)).toBe(60);
    expect(waitingSeconds(p, NOW + 61_000)).toBe(61);
  });
});

describe("seen flag", () => {
  it("FR-STAT-05 TC-STAT-005 clears done_unseen when the item is opened", () => {
    const opened = markSeen(item("a", "done_unseen"), NOW);

    expect(opened.status).not.toBe("done_unseen");
    expect(opened.seenAt).toBe(NOW);
  });

  it("FR-STAT-05 TC-STAT-021 shows no dot for a finish seen live and leaves one dot for the other unopened item", () => {
    const live = applyStatusEvent(
      item("live", "running"),
      { workItemId: "live", status: "done_unseen", at: NOW },
      true,
    );
    const first = item("x", "done_unseen");
    const second = item("y", "done_unseen");

    const afterOpening = [live, markSeen(first, NOW), second];

    expect(live.status).not.toBe("done_unseen");
    expect(countUnseen(afterOpening)).toBe(1);
    expect(afterOpening.find((i) => i.status === "done_unseen")?.id).toBe("y");
  });
});

describe("parent roll-up", () => {
  it("FR-STAT-06 TC-STAT-006 shows awaiting_approval over three running children", () => {
    expect(rollUp(["running", "running", "running", "awaiting_approval"])).toBe("awaiting_approval");
  });

  it("FR-STAT-06 TC-STAT-022 walks the urgency order from decision down to running", () => {
    const steps = [
      rollUp(["running", "done_unseen", "blocked_external", "failed", "awaiting_decision"]),
      rollUp(["running", "done_unseen", "blocked_external", "failed"]),
      rollUp(["running", "done_unseen", "blocked_external"]),
      rollUp(["running", "done_unseen"]),
      rollUp(["running"]),
    ];

    expect(steps).toEqual(["awaiting_decision", "failed", "blocked_external", "running", "running"]);
  });

  it("FR-STAT-06 D88 gives one word per chat row for the four row statuses", () => {
    expect(rowStatusText("running")).toBe("กำลังทำ");
    expect(rowStatusText("awaiting_approval")).toBe("รออนุมัติ");
    expect(rowStatusText("awaiting_decision")).toBe("รอคุณตอบ");
    expect(rowStatusText("done_unseen")).toBe("เสร็จ ยังไม่ได้ดู");
    expect(rowStatusText("failed")).toBe("ล้มเหลว");
    expect(rowStatusText("idle")).toBeNull();
  });
});

describe("pending decisions", () => {
  it("FR-STAT-08 TC-STAT-008 gathers chat, loop and swarm sources, longest wait first, resolved ones out", () => {
    const all = [
      pending("swarm", { source: "swarm", waitingSince: NOW - 1000 }),
      pending("done", { waitingSince: NOW - 9000, resolvedAt: NOW, outcome: "allow" }),
      pending("chat", { source: "chat", waitingSince: NOW - 5000 }),
      pending("loop", { source: "loop", waitingSince: NOW - 3000 }),
    ];

    expect(pendingList(all).map((p) => p.id)).toEqual(["chat", "loop", "swarm"]);
    expect(pendingSummary(all).count).toBe(3);
    expect(pendingSummary(all).first?.id).toBe("chat");
  });

  it("FR-STAT-08 FR-EASE-06 D87 TC-STAT-013 counts one way and offers only level 1 requests for the batch", () => {
    const all = [
      pending("read", { risk: 1 }),
      pending("write", { risk: 2, kind: "write_approval" }),
      pending("question", { kind: "question" }),
      pending("outside", { risk: 1, touchesOutsideFolder: true }),
    ];

    expect(pendingSummary(all).count).toBe(3);
    expect(pendingSummary(all, ["other-chat"]).count).toBe(0);
    expect(batchApprovable(all).map((p) => p.id)).toEqual(["read"]);
  });

  it("FR-STAT-04 TC-STAT-019 keeps awaiting_approval static whatever the motion setting and the counter running", () => {
    const requests = [pending("a"), pending("b"), pending("c")];

    for (const reducedMotion of [false, true]) {
      expect(statusDisplay("awaiting_approval", { reducedMotion }).animated).toBe(false);
    }
    expect(requests.map((p) => waitingSeconds(p, NOW + 30_000))).toEqual([30, 30, 30]);
  });

  it("FR-STAT-04 TC-STAT-020 refuses a second decision with the first result and stops the counter", () => {
    const first = decide(pending("p", { waitingSince: NOW - 10_000 }), "allow", NOW);
    if (!first.ok) throw new Error("first decision should succeed");

    const second = decide(first.decision, "allow", NOW + 5000);

    expect(second).toEqual({ ok: false, message: "รายการนี้ตัดสินไปแล้ว (อนุญาต เมื่อ 09:05)" });
    expect(alreadyDecidedMessage(first.decision)).toBe("รายการนี้ตัดสินไปแล้ว (อนุญาต เมื่อ 09:05)");
    expect(waitingSeconds(first.decision, NOW + 60_000)).toBe(10);
  });

  it("FR-STAT-08 TC-STAT-024 approves only the 2 still-open level 1 requests and writes one audit entry", () => {
    const all = [pending("a"), pending("b"), pending("c"), pending("net", { usesNetwork: true })];
    const shown = batchApprovable(all).map((p) => p.id);
    const decidedElsewhere = all.map((p) =>
      p.id === "a" ? { ...p, resolvedAt: NOW - 1000, outcome: "allow" as const } : p,
    );

    const result = approveBatch(decidedElsewhere, shown, NOW);

    expect(shown).toEqual(["a", "b", "c"]);
    expect(result.approved.map((p) => p.id)).toEqual(["b", "c"]);
    expect(result.alreadyDecided.map((r) => r.id)).toEqual(["a"]);
    expect(result.alreadyDecided[0]?.message).toContain("รายการนี้ตัดสินไปแล้ว (อนุญาต เมื่อ");
    expect(result.audit.approvedIds).toEqual(["b", "c"]);
    expect(decidedElsewhere.find((p) => p.id === "net")?.resolvedAt).toBeNull();
  });
});

describe("reduced motion", () => {
  it("FR-STAT-10 NFR-USE-05 TC-STAT-010 stops every animation yet keeps all 12 shapes and labels distinct", () => {
    const shown = WORK_STATUSES.map((s) => statusDisplay(s, { reducedMotion: true }));

    expect(shown.some((d) => d.animated)).toBe(false);
    expect(new Set(shown.map((d) => d.shape)).size).toBe(12);
    expect(new Set(shown.map((d) => d.label)).size).toBe(12);
  });

  it("FR-STAT-10 TC-STAT-026 shows running as a fixed shape with its label, then moves again when the setting is off", () => {
    const still = statusDisplay("running", { reducedMotion: true });
    const moving = statusDisplay("running", { reducedMotion: false });

    expect(still.animated).toBe(false);
    expect(still.label).toBe("กำลังทำงาน");
    expect(still.shape).not.toBe(statusDisplay("awaiting_approval", { reducedMotion: true }).shape);
    expect(moving.animated).toBe(true);
    expect(statusDisplay("awaiting_approval", { reducedMotion: false }).animated).toBe(false);
  });
});

describe("shared status across screens", () => {
  it("FR-STAT-01 TC-STAT-017 keeps paused with the expired folder message when resume is refused", () => {
    const paused = item("a", "paused");

    const result = resumeItem(paused, "C:/work/app");

    expect(result.item.status).toBe("paused");
    expect(result.message).toBe(
      "ทำต่อไม่ได้ทันที: สิทธิ์โฟลเดอร์ C:/work/app หมดอายุ — ให้สิทธิ์ใหม่ที่หน้า “โฟลเดอร์และสิทธิ์ไฟล์” แล้วกดทำต่อ",
    );
  });

  it("FR-STAT-02 TC-STAT-018 tells done_unseen from failed by shape and label even when hue is close", () => {
    const done = STATUS_CATALOG.done_unseen;
    const failed = STATUS_CATALOG.failed;

    expect(done.shape).not.toBe(failed.shape);
    expect(done.label).not.toBe(failed.label);
    expect(done.animated).toBe(failed.animated);
  });
});

describe("batch approve guard", () => {
  it("FR-STAT-08 TC-STAT-024 never approves a level 2, network or outside-folder request even when its id is passed", () => {
    const all = [
      pending("ok"),
      pending("risk2", { risk: 2 }),
      pending("net", { usesNetwork: true }),
      pending("outside", { touchesOutsideFolder: true }),
    ];

    const result = approveBatch(all, ["ok", "risk2", "net", "outside"], NOW);

    expect(result.approved.map((p) => p.id)).toEqual(["ok"]);
    expect(result.notEligible).toEqual(["risk2", "net", "outside"]);
    expect(result.audit.approvedIds).toEqual(["ok"]);
  });
});
