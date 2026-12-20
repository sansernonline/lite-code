import { describe, expect, it } from "vitest";
import { chatStatus, finishItem, markChatSeen, type WorkItem, type WorkStatus } from "./index";

const NOW = 1_000;
const item = (id: string, status: WorkStatus, parentId: string | null = null): WorkItem => ({
  id,
  parentId,
  status,
  seenAt: null,
});
const statusesOf = (items: WorkItem[]) => Object.fromEntries(items.map((i) => [i.id, i.status]));

describe("chat status from its work tree", () => {
  it("FR-STAT-06 TC-STAT-006 shows awaiting_approval for a parent with 3 running agents and 1 open approval", () => {
    const items = [item("c", "idle"), item("a", "running", "c"), item("b", "running", "c"), item("d", "running", "c")];

    expect(chatStatus(items, "c", 1)).toBe("awaiting_approval");
    expect(chatStatus(items, "c", 0)).toBe("running");
  });

  it("FR-STAT-06 TC-STAT-022 walks decision, failed, blocked, running as children resolve", () => {
    const children = [
      item("w1", "running", "c"),
      item("w2", "done_unseen", "c"),
      item("w3", "blocked_external", "c"),
      item("w4", "failed", "c"),
      item("w5", "awaiting_decision", "c"),
    ];
    const at = (override: Record<string, WorkStatus | null>) =>
      chatStatus(
        [
          item("c", "idle"),
          ...children.filter((i) => override[i.id] !== null).map((i) => ({ ...i, status: override[i.id] ?? i.status })),
        ],
        "c",
        0,
      );

    expect(at({})).toBe("awaiting_decision");
    expect(at({ w5: "running" })).toBe("failed");
    expect(at({ w5: "running", w4: null })).toBe("blocked_external");
    expect(at({ w5: "running", w4: null, w3: "done_unseen" })).toBe("running");
    expect(at({ w5: "running", w4: null, w3: null, w2: null })).toBe("running");
  });
});

describe("seen flag on the tree", () => {
  it("FR-STAT-05 TC-STAT-005 clears done_unseen on the chat and its children when the chat is opened", () => {
    const items = [item("c", "done_unseen"), item("w", "done_unseen", "c"), item("other", "done_unseen")];

    const next = markChatSeen(items, "c", NOW);

    expect(statusesOf(next)).toEqual({ c: "idle", w: "idle", other: "done_unseen" });
  });

  it("FR-STAT-05 TC-STAT-021 never marks a finish unseen while its chat is open, and does when it is not", () => {
    const items = [item("c1", "running"), item("c2", "running"), item("w", "running", "c2")];

    const whileOpen = finishItem(items, "c1", "c1", NOW);
    const elsewhere = finishItem(whileOpen, "w", "c1", NOW);

    expect(statusesOf(whileOpen).c1).toBe("idle");
    expect(statusesOf(elsewhere).w).toBe("done_unseen");
  });

  it("FR-STAT-05 TC-STAT-021 keeps a child finished while its parent chat is open out of done_unseen", () => {
    const items = [item("c", "running"), item("w", "running", "c")];

    const next = finishItem(items, "w", "c", NOW);

    expect(statusesOf(next).w).toBe("idle");
  });
});
