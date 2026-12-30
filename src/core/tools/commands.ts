/** The core's tool, approval and grant commands (src-tauri/src/tools/command.rs). */
import type { Invoke } from "../secrets";
import type { BrainReason } from "../brain/brain";
import type { ToolDefinition } from "../schema/content";

export type ToolOrigin = "tool_result" | "file_content" | "web_content";

export interface ToolResult {
  origin: ToolOrigin;
  content: string;
  truncated: boolean;
  isError?: boolean;
  /** The command was not seen to its end: how much of it was done is not known. */
  unfinished?: boolean;
  page?: string;
  exitCode?: number;
  httpStatus?: number;
}

export type ToolOutcome =
  | { state: "done"; result: ToolResult }
  | { state: "awaiting_approval"; pendingId: string }
  | { state: "denied"; message: string; page?: string };

export interface ToolCall {
  conversationId: string;
  /** One per user turn: "allow for this run" ends with it. */
  runId: string;
  callId: string;
  name: string;
  args: unknown;
}

export type ApprovalScope = "this_call" | "this_run" | "always_for_tool" | "always_for_path";
export type ApprovalPolicy = "ask_every" | "allow_this_run" | "allow_always";

/** What Mini Brain said of a command (core `brain/risk.rs`): it can raise the level, never lower it. */
export type RiskConcern =
  "deletes_data" | "sends_data_out" | "changes_live_system" | "runs_unknown_code" | "changes_machine";
export type RiskAdvice =
  { kind: "no_concern" } | { kind: "raised"; concern: RiskConcern } | { kind: "failed"; reason: BrainReason };

export interface PendingRequest {
  pendingId: string;
  conversationId: string;
  runId: string;
  callId: string;
  toolKey: string;
  args: unknown;
  title: string;
  /** The resolved folder, file or address. */
  target: string;
  /** The chat had read content from outside when this was asked for. */
  outside: boolean;
  risk: number | null;
  /** `null`: Mini Brain was not asked. */
  advice: RiskAdvice | null;
  /** Mini Brain held too many commands of this chat, so all of it asks (FR-BRAIN-17). */
  asksEveryTime: boolean;
  waitingSince: number;
}

export interface ToolGroup {
  toolKey: string;
  enabled: boolean;
  schemaTokens: number;
  functions: {
    name: string;
    description: string;
    parameters: object;
    toolKey: string;
    policy: ApprovalPolicy;
    changes: boolean;
  }[];
}
export interface ToolList {
  tools: ToolGroup[];
  /** Of the groups that are on. */
  toolSchemaTokens: number;
  sandbox?: { state: "available" } | { state: "unavailable"; reason: string; remedy: string };
}

/** `unusable`: why a listed rule no longer lets anything through. */
export type Rule = { kind: "path" | "command"; value: string; unusable?: string | null };

export type GrantLevel = "read_only" | "rw_ask" | "rw_noask";
export type GrantExpiry = "conversation" | "1h" | "24h" | "until_revoked";

export interface Grant {
  id: string;
  workspaceId: string | null;
  path: string;
  isDir: boolean;
  level: GrantLevel;
  expiryKind: "conversation" | "one_hour" | "twenty_four_hours" | "until_revoked";
  expiresAt: number | null;
  conversationId: string | null;
  revokedAt: number | null;
  localOnly: boolean;
}
export type GrantView = Grant & { status: "active" | "expired" | "revoked" | "moved" };

/** No path: core opens the folder box itself. */
export interface NewGrant {
  workspaceId?: string;
  level: GrantLevel;
  expiry: GrantExpiry;
  conversationId?: string;
  localOnly?: boolean;
}
export type GrantChange = Partial<Omit<NewGrant, "workspaceId">> & { grantId: string };

export type ShellName = "bash" | "pwsh" | "cmd";

/** API-SPEC 4.2.7 `command_simulate`. */
export interface Simulation {
  parse: { ok: boolean; commands: string[]; opaque: string[] };
  deterministicRisk: "read_only" | "reversible_change" | "irreversible_change" | "destructive";
  verdict: "allow" | "ask" | "deny";
  message: string | null;
  disclaimer: string;
}

/** What core says about setting the sandbox up on this machine. */
export interface SetupInfo {
  /** Whether setup mends what is wrong. */
  helps: boolean;
  /** Why this copy of the program may not be given administrator rights. */
  refusal: string | null;
  /** How to take the sandbox away when this copy may not. */
  uninstallRefusal: string | null;
  /** `sandbox setup` as typed in a terminal, with the path of the running program; not with a refusal. */
  commands: { setup: string; uninstall: string } | null;
  changes: [what: string, how: string][];
}

export function tauriTools(invoke: Invoke) {
  const run = <T>(command: string, args: Record<string, unknown> = {}) => invoke(command, args) as Promise<T>;
  return {
    list: (conversationId?: string) => run<ToolList | null>("tool_list", { conversationId }),
    call: (call: ToolCall) => run<ToolOutcome>("tool_call", { call }),
    /** Ends Mini Brain's look at the command, and with it the call. A command already running goes on. */
    stopLook: ({ runId, callId }: ToolCall) => run<void>("brain_cancel", { turnId: `${runId}:${callId}` }),
    decide: (pendingId: string, decision: "approve" | "reject", scope: ApprovalScope) =>
      run<{ pendingId: string; callId: string; outcome: ToolOutcome }>("pending_decide", {
        pendingId,
        decision,
        scope,
      }),
    pending: () => run<PendingRequest[] | null>("pending_list"),
    setThreadTool: (conversationId: string, toolKey: string, enabled: boolean) =>
      run<{ toolSchemaTokens: number }>("thread_tool_set", { conversationId, toolKey, enabled }),
    setPolicy: (toolKey: string, policy: ApprovalPolicy) => run<void>("tool_policy_set", { toolKey, policy }),
    rules: () => run<Rule[] | null>("policy_rule_list"),
    addRule: (rule: Rule) => run<void>("policy_rule_upsert", { rule }),
    removeRule: (rule: Rule) => run<void>("policy_rule_delete", { rule }),
    grants: (conversationId?: string) => run<GrantView[] | null>("grant_list", { conversationId }),
    /** `null` when the user closed the folder box. */
    createGrant: (grant: NewGrant) => run<Grant | null>("grant_create", { ...grant }),
    updateGrant: (change: GrantChange) => run<Grant>("grant_update", { ...change }),
    sandboxSetupInfo: () => run<SetupInfo | null>("sandbox_setup_info"),
    /** `false` when the user said no in core's own box. */
    setUpSandbox: () => run<boolean>("sandbox_setup"),
    revokeGrant: (grantId: string) => run<boolean>("grant_revoke", { grantId }),
    simulate: (commandLine: string, shell: ShellName) => run<Simulation>("command_simulate", { commandLine, shell }),
  };
}
export type Tools = ReturnType<typeof tauriTools>;

/** What a planning round may use (D181). They read, and still go through the approval gate. */
export const READ_TOOLS = ["fs_read", "fs_list", "fs_search"];

/** The list with the app's own reading tools only. */
export const readingOnly = (list: ToolList | null): ToolList | null =>
  list && {
    ...list,
    tools: list.tools
      .filter((group) => group.toolKey === "builtin:fs")
      .map((group) => ({ ...group, functions: group.functions.filter((f) => READ_TOOLS.includes(f.name)) })),
  };

/** The schemas of the tools switched on for the chat. */
export const definitionsOf = (list: ToolList | null): ToolDefinition[] =>
  (list?.tools ?? [])
    .filter((group) => group.enabled)
    .flatMap((group) => group.functions)
    .map(({ name, description, parameters }) => ({ name, description, inputSchema: parameters }));
