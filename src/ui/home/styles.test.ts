import { describe, expect, it } from "vitest";
import { modelChoices } from "../../core/chat/models";
import { runsElsewhere, runsHere } from "../../core/providers/connections/test-helpers";
import { storedConnection } from "../../core/providers/connections/stored";
import type { ToolList } from "../../core/tools/commands";
import { askNote, defaultSteps, planMessage, planModel } from "./styles";

const connection = storedConnection(
  {
    id: "conn-1",
    name: "Ollama",
    dialect: "openai_compat",
    baseUrl: "http://localhost:11434/v1",
    presetId: "ollama",
    dataRoute: "on_device",
    status: "ready",
    hasSecret: false,
    secretHint: null,
  },
  [],
);
const choices = modelChoices([connection], {
  "conn-1": [...runsElsewhere("big-cloud"), ...runsHere("llama3", "qwen")],
});
const [cloud, llama, qwen] = ["big-cloud", "llama3", "qwen"].map((m) => choices.find((c) => c.route.model === m)!);

const tool = (name: string, policy = "ask_every") => ({
  name,
  description: name,
  parameters: {},
  toolKey: `builtin:${name}`,
  policy: policy as "ask_every",
  changes: false,
});
const tools = (functions: ReturnType<typeof tool>[], enabled = true): ToolList => ({
  tools: [{ toolKey: "g", enabled, schemaTokens: 1, functions }],
  toolSchemaTokens: 1,
});

describe("FR-EASE-04_TC-EASE-005_the_plan_is_sent_as_it_is_shown", () => {
  it("puts the prompt first and numbers the steps", () => {
    const steps = [
      { id: "a", text: "อ่านไฟล์" },
      { id: "b", text: "  " },
      { id: "c", text: " สรุป " },
    ];

    expect(planMessage("  แก้บั๊ก  ", steps)).toBe("แก้บั๊ก\n\nทำตามขั้นตอนนี้:\n1. อ่านไฟล์\n2. สรุป");
  });

  it("sends the prompt alone when every step was removed", () => {
    expect(planMessage("แก้บั๊ก", [])).toBe("แก้บั๊ก");
  });

  it("has four steps in the balanced style and one more, a review, in the detailed one", () => {
    const balanced = defaultSteps("balanced").map((s) => s.text);
    const deep = defaultSteps("deep").map((s) => s.text);

    expect(balanced).toHaveLength(4);
    expect(deep.slice(0, 4)).toEqual(balanced);
    expect(deep[4]).toContain("ตรวจทาน");
  });
});

describe("FR-EASE-03_TC-EASE-021_the_model_of_a_plan", () => {
  const remembered = { choice: cloud, chosenBy: "carried" as const };

  it("is the remembered one, with who chose it", () => {
    expect(planModel(choices, remembered, "", "balanced")).toEqual(remembered);
  });

  it("is the user's when picked on this page", () => {
    expect(planModel(choices, remembered, qwen.id, "balanced")).toEqual({ choice: qwen, chosenBy: "user" });
  });

  it("is never one outside the machine in the local style", () => {
    expect(planModel(choices, remembered, cloud.id, "local")).toEqual({ choice: llama, chosenBy: "system" });
  });

  it("is nothing when the local style has no local model", () => {
    expect(planModel([cloud], remembered, "", "local").choice).toBeUndefined();
  });

  it("is nothing when the model picked here is gone", () => {
    expect(planModel(choices, remembered, "conn-1\ngone", "balanced")).toEqual({ isGone: true });
    expect(planModel(choices, remembered, "conn-1\ngone", "local")).toEqual({ isGone: true });
  });

  it("is nothing when the remembered model is gone, not another one", () => {
    expect(planModel(choices, { choice: undefined }, "", "balanced").choice).toBeUndefined();
  });
});

describe("FR-EASE-04_TC-EASE-004_what_will_be_asked_follows_the_rules_in_force", () => {
  it("names what asks first", () => {
    const list = tools([tool("fs_read", "allow_always"), tool("fs_write"), tool("shell"), tool("web")]);

    expect(askNote("balanced", list)).toContain("จะถามก่อนแก้ไฟล์ · รันคำสั่ง · เปิดเว็บ");
  });

  it("asks nothing in the fast style, which offers no tool", () => {
    expect(askNote("fast", tools([tool("fs_write")]))).toContain("ไม่ต้องขออนุญาต");
  });

  it("asks nothing when every tool is off", () => {
    expect(askNote("balanced", tools([tool("shell")], false))).toContain("ไม่ต้องขออนุญาต");
  });

  it("tells reading from not readable", () => {
    expect(askNote("balanced", undefined)).toContain("กำลังอ่าน");
    expect(askNote("balanced", null)).toContain("อ่านรายการเครื่องมือไม่ได้");
  });
});
