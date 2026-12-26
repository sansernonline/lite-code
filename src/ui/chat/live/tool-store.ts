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

export interface ToolsState {
  /** Every open request, the longest waiting first. */
  pending: PendingRequest[];
  /** By chat (`new` for the one not created yet): its switches and the token count of what is on. */
  chats: Record<string, ToolList>;
  rules: Rule[];
  /** `null` until read. */
  grants: GrantView[] | null;
}

export function createToolStore(core: TauriCore) {
  const tools = tauriTools(core.invoke);
  const approvals = createApprovals(tools);
  const store = createStore<ToolsState>({ pending: [], chats: {}, rules: [], grants: null });

  async function refresh() {
    try {
      store.set({ pending: (await tools.pending()) ?? [] });
    } catch (error) {
      appLog.error("requests not read", { code: String(error) });
    }
  }

  async function loadTools(chatId?: string) {
    const list = await tools.list(chatId);
    if (list) store.set((s) => ({ chats: { ...s.chats, [chatId ?? "new"]: list } }));
  }
  const loadRules = async () => store.set({ rules: (await tools.rules()) ?? [] });
  let grantsOf: string | undefined;
  const loadGrants = async (chatId = grantsOf) => {
    grantsOf = chatId;
    store.set({ grants: (await tools.grants(chatId)) ?? [] });
  };

  /** A refused or failed command still leaves the screen with what core holds. */
  const thenReload = async <T>(work: Promise<T>, reload: () => Promise<void>) => {
    try {
      return await work;
    } finally {
      await reload();
    }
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
    loadGrants().catch((error) => appLog.error("grants not read", { code: String(error) }));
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
      thenReload(tools.setThreadTool(chatId, toolKey, enabled), () => loadTools(chatId)),
    loadRules,
    simulate: tools.simulate,
    sandboxSetupInfo: tools.sandboxSetupInfo,
    /** The status on screen is read again, however the setup ended. */
    setUpSandbox: () => thenReload(tools.setUpSandbox(), () => loadTools()),
    addRule: (rule: Rule) => thenReload(tools.addRule(rule), loadRules),
    removeRule: (rule: Rule) => thenReload(tools.removeRule(rule), loadRules),
    loadGrants,
    createGrant: (grant: NewGrant) => thenReload(tools.createGrant(grant), () => loadGrants()),
    updateGrant: (change: GrantChange) => thenReload(tools.updateGrant(change), () => loadGrants()),
    revokeGrant: (grantId: string) => thenReload(tools.revokeGrant(grantId), () => loadGrants()),
  };
}
export type ToolStore = ReturnType<typeof createToolStore>;
