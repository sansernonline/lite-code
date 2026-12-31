import { describe, expect, it } from "vitest";
import type { ContextPart } from "../../../core/obs/store";
import { group, read, setup } from "./tool-rig";

const sum = (parts: ContextPart[]) => parts.reduce((n, p) => n + p.tokens, 0);
type Rig = ReturnType<typeof setup>;
const contexts = ({ fake }: Rig) => fake.named("turn_trace_save").map((a) => a.trace.context as ContextPart[]);
const counted = ({ fake }: Rig) => fake.named("usage_record_add").map((a) => a.record.tokensIn as number);

describe("FR-CTX-02_the_ledger_is_what_was_really_sent", () => {
  it("TC-CTX-030_adds_up_to_the_providers_count_after_the_first_message", async () => {
    const rig = setup();
    rig.fake.provider.script = [{ pieces: ["ok"], tokensIn: 1234 }];

    await rig.send("สวัสดี");

    expect(sum(contexts(rig)[0])).toBe(1234);
    expect(counted(rig)).toEqual([1234]);
  });

  it("TC-CTX-002_lists_tools_memory_and_history_and_the_last_request_of_the_round", async () => {
    const rig = setup();
    const { fake } = rig;
    fake.tools.list = {
      tools: [group("builtin:fs", "fs_read"), group("a", "a_tool"), group("b", "b_tool")],
      toolSchemaTokens: 30,
    };
    fake.memory.items = [
      {
        id: "m1",
        tier: "user",
        category: "constraint",
        text: "ห้ามแก้ไฟล์ใน /prod",
        author: "user",
        lastUsedAt: null,
        revision: 1,
        isFromFile: false,
      },
    ];
    fake.provider.script = [
      { calls: [read("c1")], tokensIn: 500 },
      { pieces: ["done"], tokensIn: 900 },
    ];

    await rig.send();

    const [context] = contexts(rig);
    expect(context.map((p) => [p.category, p.itemCount])).toEqual([
      ["memory_items", 1],
      ["tool_schemas", 3],
      ["history", 3],
    ]);
    expect(sum(context)).toBe(900);
  });

  it("adds up to the app's own count when the provider gives none", async () => {
    const rig = setup();
    rig.fake.provider.script = [{ pieces: ["ok"] }];

    await rig.send();

    expect(sum(contexts(rig)[0])).toBe(counted(rig)[0]);
  });
});
