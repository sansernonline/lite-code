/** Mini Brain as the Rust core runs it (src-tauri/src/brain). It only advises (CON-09). */
import type { Invoke } from "../secrets";

export type BrainReason =
  | "no_connection"
  | "no_model"
  | "not_local"
  | "unreachable"
  | "http_status"
  | "too_large"
  | "bad_body"
  | "off_schema"
  | "abstain"
  | "timeout"
  | "cancelled";

export interface BrainDecision {
  turnId: string;
  /** `null`: no local model was found. */
  model: string | null;
  isOnDevice: boolean;
  intent: string | null;
  intentConfidence: number | null;
  fallback: "none" | "timeout" | "schema_invalid" | "error";
  /** Why, when skipped. */
  reason: BrainReason | null;
  isSchemaValid: boolean;
  durationMs: number;
  promptVersions: Record<string, string | null>;
  /** Functions that do not run yet. */
  notRun: ("rewrite" | "route" | "skill" | "context" | "risk")[];
}

export interface BrainOutcome {
  /** `off`: switched off or sent raw, so there is no step to show. */
  state: "off" | "ran" | "skipped";
  /** The first turn of an outage: tell the user once. */
  isNoticeDue: boolean;
  decision: BrainDecision | null;
}

export interface BrainConfig {
  enabled: boolean;
  timeoutMs: number;
  idleUnloadMin: number;
  /** With `model`; `null` takes the first local connection and its Ministral. */
  connectionId: string | null;
  model: string | null;
  /** Of the chat asked about; `null` follows `enabled`. */
  chatEnabled: boolean | null;
}

/** What is left out stays as it is. An empty `connectionId` returns to the default. */
export type BrainChange = Partial<Omit<BrainConfig, "chatEnabled">>;

export function tauriBrain(invoke: Invoke) {
  return {
    run: (turnId: string, directSend: boolean) =>
      invoke("brain_run", { turnId, directSend }) as Promise<BrainOutcome | null>,
    cancel: async (turnId: string) => void (await invoke("brain_cancel", { turnId })),
    decision: (turnId: string) => invoke("brain_decision_get", { turnId }) as Promise<BrainDecision | null>,
    config: (conversationId?: string) => invoke("brain_config_get", { conversationId }) as Promise<BrainConfig>,
    setConfig: (change: BrainChange) => invoke("brain_config_set", { change }) as Promise<BrainConfig>,
    setChat: async (conversationId: string, enabled: boolean | null) =>
      void (await invoke("brain_thread_set", { conversationId, enabled })),
  };
}
export type Brain = ReturnType<typeof tauriBrain>;
