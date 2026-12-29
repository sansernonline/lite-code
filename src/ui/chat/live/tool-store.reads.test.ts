/** Late answers, and readings that fail after a change that did not (second review of row 16). */
import { describe, expect, it } from "vitest";
import { fakeCore } from "../../../core/chat/fake-core";
import { createToolStore } from "./tool-store";
import { group } from "./tool-rig";

/** `grant_list` answers only when the test says so, in the order it says. */
function heldRig() {
  const fake = fakeCore();
  const waiting: Record<string, { resolve: (grants: unknown[]) => void; reject: (code: string) => void }> = {};
  const invoke: typeof fake.core.invoke = (command, args) =>
    command === "grant_list"
      ? new Promise((resolve, reject) => (waiting[String(args?.conversationId)] = { resolve, reject }))
      : fake.core.invoke(command, args);
  return { tools: createToolStore({ ...fake.core, invoke }), waiting };
}

describe("FR-EASE-07_TC-EASE-009_a_late_answer_says_nothing_about_the_chat_on_screen", () => {
  it("does not mark the grants of this chat unread when those of the one before fail late", async () => {
    const { tools, waiting } = heldRig();
    const before = tools.loadGrants("a").catch(() => {});
    const now = tools.loadGrants("b");
    waiting.b.resolve([{ id: "g-b" }]);
    await now;

    waiting.a.reject("db_failed");
    await before;

    expect(tools.store.get()).toMatchObject({ grants: [{ id: "g-b" }], unread: { grants: false } });
  });

  it("keeps the failed mark of this chat when those of the one before arrive late", async () => {
    const { tools, waiting } = heldRig();
    const before = tools.loadGrants("a");
    const now = tools.loadGrants("b").catch(() => {});
    waiting.b.reject("db_failed");
    await now;

    waiting.a.resolve([{ id: "g-a" }]);
    await before;

    expect(tools.store.get()).toMatchObject({ grants: null, unread: { grants: true } });
  });
});

describe("FR-EASE-07_TC-EASE-009_a_change_that_was_made_is_not_called_failed", () => {
  const unreadable = async () => {
    const fake = fakeCore();
    fake.tools.grants.push({ id: "g1", status: "active" } as never);
    fake.tools.list = { tools: [group("builtin:fs", "fs_read")], toolSchemaTokens: 0 };
    const tools = createToolStore(fake.core);
    await tools.loadGrants("c");
    await tools.loadTools("c");
    fake.fail.grant_list = "db_failed";
    fake.fail.tool_list = "db_failed";
    return { fake, tools };
  };

  it("revokes and marks the list as unread", async () => {
    const { fake, tools } = await unreadable();

    await tools.revokeGrant("g1");

    expect(fake.named("grant_revoke")).toHaveLength(1);
    expect(tools.store.get().unread.grants).toBe(true);
  });

  it("gives access once, so the dialog closes", async () => {
    const { fake, tools } = await unreadable();

    await tools.createGrant({ level: "read_only", expiry: "1h" });

    expect(fake.named("grant_create")).toHaveLength(1);
  });

  it("says that a switch was changed but could not be read back", async () => {
    const { tools } = await unreadable();

    await expect(tools.setTool("c", "builtin:fs", false)).rejects.toContain("เปลี่ยนแล้ว");
  });

  it("gives the reason of a refused change, not that of the reading after it", async () => {
    const { fake, tools } = await unreadable();
    fake.fail.grant_revoke = "not_found";

    await expect(tools.revokeGrant("g1")).rejects.toBe("not_found");
  });
});
