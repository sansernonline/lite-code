/**
 * What the approval, switch, rule and grant screens read and do. Core is the truth: every change is
 * read back from it.
 */
import { createApprovals } from "../../../core/tools/approvals";
import {
  tauriTools,
  type ApprovalPolicy,
  type ApprovalScope,
  type GrantChange,
  type GrantView,
  type NewGrant,
  type PendingRequest,
  type Rule,
  type ToolList,
  type ToolOutcome,
} from "../../../core/tools/commands";
import type { TauriCore } from "../../../core/providers/connections/tauri-client";
import { appLog } from "../../app-log";
import { createStore } from "../../store";

const CHANGED_NOT_READ = "เปลี่ยนแล้ว แต่อ่านค่าล่าสุดไม่ได้ — เปิดแชตนี้ใหม่เพื่อดูค่าปัจจุบัน";

export interface ToolsState {
  /** Every open request, the longest waiting first. */
  pending: PendingRequest[];
  /** How the last reading of `pending` went. */
  pendingLoad: "loading" | "ready" | "failed";
  /** By chat (`new` for the one not created yet): its switches and the token count of what is on. */
  chats: Record<string, ToolList>;
  /** `null` until read. */
  rules: Rule[] | null;
  /** `null` until read. */
  grants: GrantView[] | null;
  /** The lists whose last reading failed, whoever asked for it. `tools`: the list of no chat. */
  unread: Partial<Record<"tools" | "rules" | "grants", boolean>>;
}

export function createToolStore(core: TauriCore) {
  const tools = tauriTools(core.invoke);
  const approvals = createApprovals(tools);
  const store = createStore<ToolsState>({
    pending: [],
    pendingLoad: "loading",
    chats: {},
    rules: null,
    grants: null,
    unread: {},
  });

  /** `isCurrent`: `false` once the answer is no longer about what is on screen; how it went is dropped then. */
  async function marked(what: keyof ToolsState["unread"], read: () => Promise<void>, isCurrent = () => true) {
    const mark = (isUnread: boolean) => store.set((s) => ({ unread: { ...s.unread, [what]: isUnread } }));
    try {
      await read();
      if (isCurrent()) mark(false);
    } catch (error) {
      appLog.error("list not read", { what, code: String(error) });
      if (!isCurrent()) return;
      mark(true);
      throw error;
    }
  }

  async function refresh() {
    try {
      store.set({ pending: (await tools.pending()) ?? [], pendingLoad: "ready" });
    } catch (error) {
      appLog.error("requests not read", { code: String(error) });
      store.set({ pendingLoad: "failed" });
    }
  }

  const loadTools = (chatId?: string) => (chatId ? readTools(chatId) : marked("tools", () => readTools()));
  async function readTools(chatId?: string) {
    const list = await tools.list(chatId);
    if (list) store.set((s) => ({ chats: { ...s.chats, [chatId ?? "new"]: list } }));
  }
  const loadRules = () => marked("rules", async () => store.set({ rules: (await tools.rules()) ?? [] }));
  let grantsOf: string | undefined;
  let grantReads = 0;
  /** The grants of another chat leave the screen at once, and a late answer about them is dropped. */
  const loadGrants = (chatId?: string) => {
    if (chatId !== grantsOf) store.set((s) => ({ grants: null, unread: { ...s.unread, grants: false } }));
    grantsOf = chatId;
    const read = ++grantReads;
    const isCurrent = () => read === grantReads;
    const readGrants = async () => {
      const grants = (await tools.grants(chatId)) ?? [];
      if (isCurrent()) store.set({ grants });
    };
    return marked("grants", readGrants, isCurrent);
  };
  const reloadGrants = () => loadGrants(grantsOf);

  /**
   * A refused or failed command still leaves the screen with what core holds. When only the reading
   * fails the change was made, so it is not called failed: the list's own mark says it could not be
   * read, or `notRead` does for a list without one.
   */
  const thenReload = async <T>(work: Promise<T>, reload: () => Promise<void>, notRead?: string) => {
    const reread = () =>
      reload().then(
        () => true,
        (error) => {
          appLog.error("not read after a change", { code: String(error) });
          return false;
        },
      );
    let done: T;
    try {
      done = await work;
    } catch (error) {
      await reread();
      throw error;
    }
    if (!(await reread()) && notRead) throw notRead;
    return done;
  };

  void core.listen?.("pending:created", () => void refresh());
  void core.listen?.("pending:resolved", ({ payload }) => {
    const { pendingId, resolution } = (payload ?? {}) as { pendingId?: string; resolution?: string };
    if (pendingId && resolution === "cancelled") approvals.cancel(pendingId);
    if (pendingId && resolution === "approved") approvals.allowed(pendingId);
    void refresh();
  });
  void core.listen?.("pending:outcome", ({ payload }) => {
    const { pendingId, outcome } = (payload ?? {}) as { pendingId?: string; outcome?: ToolOutcome };
    if (pendingId && outcome) approvals.answered(pendingId, outcome);
  });
  void core.listen?.("grant:expired", () => {
    reloadGrants().catch(() => {}); // marked and logged
  });
  void refresh();

  return {
    store,
    tools,
    approvals,
    refresh,
    /** For the number next to a chat; without an id, for all of them. */
    countFor: (chatId?: string) => store.get().pending.filter((p) => !chatId || p.conversationId === chatId).length,
    approve: (pendingId: string, scope: ApprovalScope) =>
      thenReload(approvals.decide(pendingId, "approve", scope), refresh),
    reject: (pendingId: string) => thenReload(approvals.decide(pendingId, "reject", "this_call"), refresh),
    loadTools,
    /** The policy holds for every chat: all that are read are read again. */
    setPolicy: (toolKeys: string[], policy: ApprovalPolicy) =>
      thenReload(Promise.all(toolKeys.map((key) => tools.setPolicy(key, policy))), async () => {
        await Promise.all(Object.keys(store.get().chats).map((id) => loadTools(id === "new" ? undefined : id)));
      }),
    setTool: (chatId: string, toolKey: string, enabled: boolean) =>
      thenReload(tools.setThreadTool(chatId, toolKey, enabled), () => loadTools(chatId), CHANGED_NOT_READ),
    loadRules,
    simulate: tools.simulate,
    sandboxSetupInfo: tools.sandboxSetupInfo,
    /** The status on screen is read again, however the setup ended. */
    setUpSandbox: () => thenReload(tools.setUpSandbox(), () => loadTools()),
    addRule: (rule: Rule) => thenReload(tools.addRule(rule), loadRules),
    removeRule: (rule: Rule) => thenReload(tools.removeRule(rule), loadRules),
    loadGrants,
    createGrant: (grant: NewGrant) => thenReload(tools.createGrant(grant), reloadGrants),
    updateGrant: (change: GrantChange) => thenReload(tools.updateGrant(change), reloadGrants),
    revokeGrant: (grantId: string) => thenReload(tools.revokeGrant(grantId), reloadGrants),
  };
}
export type ToolStore = ReturnType<typeof createToolStore>;
