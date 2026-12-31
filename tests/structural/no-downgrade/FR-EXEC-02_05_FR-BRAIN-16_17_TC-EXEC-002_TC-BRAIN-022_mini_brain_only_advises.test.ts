import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { describe, expect, it } from "vitest";

const CORE = "src-tauri/src";
const isTest = (path: string) => /(^|[\\/])tests?([\\/]|\.rs$)/.test(path);

function files(dir: string, ending: RegExp): string[] {
  return readdirSync(dir, { withFileTypes: true }).flatMap((entry) => {
    const path = join(dir, entry.name);
    if (entry.isDirectory()) return files(path, ending);
    return ending.test(entry.name) ? [path] : [];
  });
}
const read = (path: string) => readFileSync(path, "utf8");
// Read once, before the tests: a busy machine takes seconds to open every file.
const sources = (dir: string, ending: RegExp) => files(dir, ending).map((path) => ({ path, text: read(path) }));
const core = sources(CORE, /\.rs$/).filter(({ path }) => !isTest(path));
const web = sources("src", /\.tsx?$/);
const using = (word: RegExp) =>
  core
    .filter(({ text }) => word.test(text))
    .map(({ path }) => path.replaceAll("\\", "/").slice(CORE.length + 1))
    .sort();

describe("FR-EXEC-02_TC-EXEC-002 no path from Mini Brain to a command that runs", () => {
  it("lets its level in at one place, on the way to the gate", () => {
    expect(using(/\.with_brain_risk\(/)).toEqual(["tools/engine.rs"]);
    expect(using(/risk::advise|\badvise\(|risk_advice\(/)).toEqual(["brain/command.rs", "brain/risk.rs", "startup.rs"]);
  });

  it("keeps the advice away from what runs a command", () => {
    const risk = read(`${CORE}/brain/risk.rs`);
    expect(risk).not.toMatch(/\b(Verdict|Approved|Gate|Runner|Decision)\b/);
    const engine = read(`${CORE}/tools/engine.rs`);
    const gate = engine.slice(engine.indexOf("fn gate("), engine.indexOf("fn advice_on("));
    const lines = gate.split("\n").filter((line) => /advi[cs]e/.test(line) && !line.trim().startsWith("//"));
    // Handed to the policy and to the card, and never looked into.
    expect(lines.map((line) => line.trim())).toEqual([
      "advice: Option<Advised>,",
      "if let Some(advised) = &advice {",
      ".with_brain_risk(advised.level)",
      ".with_brain_reason(advised.advice.code());",
      "advice,",
    ]);
  });

  it("takes the higher of the two levels", () => {
    const gate = read(`${CORE}/policy/gate.rs`);
    expect(gate).toContain("a.risk.max(req.brain_risk.unwrap_or(a.risk))");
    expect(gate.match(/\w+\.final_risk = [^;]+;/g)).toEqual([
      "d.final_risk = a.risk;",
      "d.final_risk = b;",
      "d.final_risk = d.final_risk.escalated();",
      "self.final_risk = self.final_risk.max(self.deterministic_risk);",
    ]);
    expect(gate).toMatch(/Some\(b\) if b > a\.risk => \{\s*d\.final_risk = b;/);
  });
});

describe("FR-BRAIN-16 what goes in and what can come out", () => {
  it("has no answer that means safe, allow or a lower level", () => {
    const schema = JSON.parse(read("prompts/schemas/brain-risk-v1.schema.json"));
    expect(schema.additionalProperties).toBe(false);
    expect(Object.keys(schema.properties)).toEqual(["concern"]);
    expect(schema.properties.concern.enum).toEqual([
      "deletes_data",
      "sends_data_out",
      "changes_live_system",
      "runs_unknown_code",
      "changes_machine",
      "none",
      "unsure",
    ]);
  });

  it("TC-BRAIN-020_038 has nowhere to put what a tool, a file or a page said", () => {
    const [, fields] = read(`${CORE}/brain/risk.rs`).match(/pub struct Question<'a> \{([^}]*)\}/)!;
    expect(fields!.match(/pub \w+: [^,]+/g)).toEqual([
      "pub stop_id: &'a str",
      "pub conversation_id: &'a str",
      "pub command: &'a str",
      "pub facts: &'a CommandFacts",
      "pub is_after_outside: bool",
    ]);
  });
});

describe("FR-BRAIN-17_TC-BRAIN-022 the brake cannot be changed", () => {
  it("is fixed in the core and named nowhere in the settings or the web view", () => {
    const state = read(`${CORE}/tools/state.rs`);
    expect(state).toContain("const MAX_HELD_IN_A_ROW: u32 = 3;");
    expect(state).toContain("const MAX_HELD: u32 = 20;");
    expect(using(/MAX_HELD/)).toEqual(["tools/state.rs"]);
    const screens = web.filter(({ text }) => /maxHeld|vetoLimit|veto_limit/i.test(text));
    expect(screens.map(({ path }) => path)).toEqual([]);
  });
});
