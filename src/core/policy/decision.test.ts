import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import {
  CAUTION_LEVELS,
  DECIDED_BY,
  DENY_REASONS,
  HARD_DENY_CATEGORIES,
  LAYER_OUTCOMES,
  PROTECTED_CLASSES,
  RISK_LEVELS,
  SHELL_KINDS,
  SIMULATE_RESULT_FIELDS,
  VERDICTS,
} from "./decision";
import { EXTERNAL_SOURCE_KINDS } from "./origin";

const rust = (file: string) => readFileSync(new URL(`../../../src-tauri/src/policy/${file}`, import.meta.url), "utf8");

/** Variant names of `pub enum <name>` in serde snake_case, in declaration order. */
function rustVariants(file: string, name: string): string[] {
  const body = rust(file).split(`pub enum ${name} {`)[1].split("\n}")[0];
  return [...body.matchAll(/^\s+([A-Z]\w*)/gm)].map(([, v]) => v.replace(/(?<!^)([A-Z])/g, "_$1").toLowerCase());
}

describe("FR-EXEC-04_TC-EXEC-004_ts_policy_types_mirror_the_rust_core", () => {
  it.each([
    ["risk.rs", "RiskLevel", RISK_LEVELS],
    ["gate.rs", "Verdict", VERDICTS],
    ["gate.rs", "DecidedBy", DECIDED_BY],
    ["gate.rs", "DenyReason", DENY_REASONS],
    ["gate.rs", "LayerOutcome", LAYER_OUTCOMES],
    ["rules.rs", "CautionLevel", CAUTION_LEVELS],
    ["denylist.rs", "HardDeny", HARD_DENY_CATEGORIES],
    ["paths.rs", "ProtectedClass", PROTECTED_CLASSES],
    ["origin.rs", "ExternalSource", EXTERNAL_SOURCE_KINDS],
    ["shell/mod.rs", "ShellKind", SHELL_KINDS],
  ] as const)("%s %s", (file, name, mirror) => {
    expect(rustVariants(file, name)).toEqual([...mirror]);
  });
});

describe("NFR-SEC-10_TC-NFR-032_simulate_result_mirrors_the_rust_struct", () => {
  it("has the API-SPEC fields in the order Rust serialises them", () => {
    const body = rust("command.rs").split("pub struct SimulateResult {")[1].split("\n}")[0];
    const fields = [...body.matchAll(/^\s+pub (\w+):/gm)].map(([, f]) =>
      f.replace(/_(\w)/g, (_, c) => c.toUpperCase()),
    );

    expect(fields).toEqual([...SIMULATE_RESULT_FIELDS]);
  });
});
