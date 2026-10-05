import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { CONTEXT_ITEM_TYPES, LEDGER_CATEGORIES } from "./context-item";
import { CONTENT_ORIGINS, MESSAGE_ROLES, MESSAGE_STATUSES } from "./message";
import { TURN_STATUSES } from "./turn";

function checkValues(sqlFile: string, column: string): string[] {
  const sql = readFileSync(new URL(sqlFile, import.meta.url), "utf8");
  const list = new RegExp(String.raw`CHECK \(${column} IN \(([^)]*)\)\)`).exec(sql)?.[1] ?? "";
  return [...list.matchAll(/'([^']+)'/g)].map((m) => m[1]);
}

describe("FR-CTX-15_TC-CTX-046_ts_types_match_the_sql_the_rust_core_migrates", () => {
  it.each([
    ["message.sql", "role", MESSAGE_ROLES],
    ["message.sql", "origin", CONTENT_ORIGINS],
    ["message.sql", "status", MESSAGE_STATUSES],
    ["turn.sql", "status", TURN_STATUSES],
    ["context-item.sql", "item_type", CONTEXT_ITEM_TYPES],
    ["context-item.sql", "category", LEDGER_CATEGORIES],
  ])("%s %s", (file, column, values) => {
    expect(checkValues(file, column)).toEqual([...values]);
  });
});

describe("FR-CTX-20_TC-CTX-022_raw_log_is_append_only_in_the_schema", () => {
  it("rejects UPDATE of a final message and DELETE outside its conversation", () => {
    const sql = readFileSync(new URL("message.sql", import.meta.url), "utf8");

    expect(sql).toMatch(/BEFORE UPDATE ON messages\s+WHEN OLD\.status <> 'streaming'[\s\S]*?RAISE\(ABORT/);
    expect(sql).toMatch(/BEFORE DELETE ON messages[\s\S]*?RAISE\(ABORT/);
  });

  it("rejects INSERT OR REPLACE / upsert over an existing message id", () => {
    const sql = readFileSync(new URL("message.sql", import.meta.url), "utf8");

    expect(sql).toMatch(/BEFORE INSERT ON messages\s+WHEN EXISTS[\s\S]*?RAISE\(ABORT/);
  });
});

function sqlColumns(sqlFile: string): string[] {
  const sql = readFileSync(new URL(sqlFile, import.meta.url), "utf8");
  const body = /CREATE TABLE \w+ \(([\s\S]*?)\n\) STRICT;/.exec(sql)?.[1] ?? "";
  return [...body.matchAll(/^\s+([a-z_]+) [A-Z]+/gm)].map((m) => m[1]);
}

function tsColumns(tsFile: string, name: string): string[] {
  const ts = readFileSync(new URL(tsFile, import.meta.url), "utf8");
  const body = new RegExp(String.raw`interface ${name} \{([^}]*)\}`).exec(ts)?.[1] ?? "";
  return [...body.matchAll(/^\s+(\w+)\??:/gm)].map((m) => m[1].replace(/[A-Z]/g, (c) => `_${c.toLowerCase()}`));
}

describe("FR-CTX-15_TC-CTX-046_ts_interfaces_name_the_same_columns_as_the_sql", () => {
  it.each([
    ["workspace", "Workspace"],
    ["conversation", "Conversation"],
    ["message", "Message"],
    ["turn", "Turn"],
    ["draft", "Draft"],
  ])("%s.ts %s has exactly the columns of its .sql", (file, name) => {
    const columns = sqlColumns(`${file}.sql`);

    expect(columns.length).toBeGreaterThan(2);
    expect(tsColumns(`${file}.ts`, name)).toEqual(columns);
  });

  it("context-item.ts ContextItem is a subset of context-item.sql", () => {
    const columns = sqlColumns("context-item.sql");

    expect(tsColumns("context-item.ts", "ContextItem").filter((c) => !columns.includes(c))).toEqual([]);
  });

  it("conversations carry workspace_id (DATA-DICTIONARY 4.4.2)", () => {
    expect(sqlColumns("conversation.sql")).toContain("workspace_id");
  });
});
