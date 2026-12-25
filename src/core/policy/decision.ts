/** Mirror of the Rust policy engine (src-tauri/src/policy), which stays the authority. Wire names are its serde names. */
import type { ExternalSource } from "./origin";

export const RISK_LEVELS = ["read_only", "reversible_change", "irreversible_change", "destructive"] as const;
export const VERDICTS = ["allow", "ask", "deny"] as const;
export const CAUTION_LEVELS = ["ask_always", "balanced", "allow_listed"] as const;
export const DECIDED_BY = ["policy", "allowlist", "user"] as const;
export const DENY_REASONS = [
  "capability_missing",
  "hard_deny",
  "protected_path",
  "user_rule",
  "hook_blocked",
  "too_many_commands",
] as const;
export const HARD_DENY_CATEGORIES = [
  "fs_wipe",
  "block_device",
  "disk_format",
  "boot_config",
  "security_off",
  "download_exec",
  "mass_encrypt",
  "security_config",
] as const;
export const PROTECTED_CLASSES = [
  "vcs",
  "lite_code_config",
  "shell_config",
  "package_manager_config",
  "key_or_cert",
] as const;
export const LAYER_OUTCOMES = ["pass", "deny", "raise", "ignored", "no_advice", "allow", "ask", "skipped"] as const;
/** API-SPEC `command_simulate.shell`: PowerShell and cmd keep `\` as a path separator. */
export const SHELL_KINDS = ["bash", "pwsh", "cmd"] as const;

/** FR-EXEC-04, ordered lowest to highest. */
export type RiskLevel = (typeof RISK_LEVELS)[number];
export type Verdict = (typeof VERDICTS)[number];
export type CautionLevel = (typeof CAUTION_LEVELS)[number];
export type DecidedBy = (typeof DECIDED_BY)[number];
export type DenyReason = (typeof DENY_REASONS)[number];
export type HardDeny = (typeof HARD_DENY_CATEGORIES)[number];
export type ProtectedClass = (typeof PROTECTED_CLASSES)[number];
export type LayerOutcome = (typeof LAYER_OUTCOMES)[number];
export type ShellKind = (typeof SHELL_KINDS)[number];

export interface LayerVerdict {
  layer: 1 | 2 | 3 | 4;
  outcome: LayerOutcome;
  risk: RiskLevel | null;
  note: string;
}

/** Rust `gate::Decision`, the full record behind an approval card and an audit row. */
export interface Decision {
  verdict: Verdict;
  denyReason: DenyReason | null;
  hardDeny: HardDeny | null;
  protected: ProtectedClass | null;
  ruleId: string | null;
  deterministicRisk: RiskLevel;
  brainRisk: RiskLevel | null;
  finalRisk: RiskLevel;
  originEscalated: boolean;
  originSources: ExternalSource[];
  decidedBy: DecidedBy;
  decidingLayer: number;
  layers: LayerVerdict[];
  message: string | null;
  parseFailed: boolean;
  opaque: string[];
  commands: string[];
}

/** API-SPEC 4.2.7 `command_simulate` (Rust `command::SimulateResult`). The UI must show `disclaimer` (NFR-SEC-10). */
export interface SimulateResult {
  parse: { ok: boolean; commands: string[]; opaque: string[] };
  deterministicRisk: RiskLevel;
  layerVerdicts: LayerVerdict[];
  hardDenyHit?: HardDeny;
  wouldAsk: boolean;
  verdict: Verdict;
  message: string | null;
  securityBoundary: "os_sandbox";
  disclaimer: string;
}

export const SIMULATE_RESULT_FIELDS = [
  "parse",
  "deterministicRisk",
  "layerVerdicts",
  "hardDenyHit",
  "wouldAsk",
  "verdict",
  "message",
  "securityBoundary",
  "disclaimer",
] as const satisfies readonly (keyof SimulateResult)[];
