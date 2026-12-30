import { describe, expect, it } from "vitest";
import { fakeCore } from "../../chat/fake-core";
import { tauriClient } from "../../providers/connections/tauri-client";
import type { CanonicalMessage } from "../../schema/content";
import { partsOf, summarize } from "./summarize";

const say = (id: string, text: string): CanonicalMessage => ({
  id,
  role: "user",
  origin: "user",
  blocks: [{ type: "text", text }],
});
const target = {
  connection: { id: "conn-1", dialect: "openai_compat" as const, baseUrl: "http://localhost:11434/v1" },
  model: "A",
};
function setup() {
  const fake = fakeCore();
  const run = (messages: CanonicalMessage[], window: number | null = null, before?: string) =>
    summarize(
      { messages, before, target: target as never, window, maxTokens: 1_000 },
      {
        client: tauriClient(fake.core),
      },
    );
  const bodies = () => fake.named("provider_request").map((call) => call.request.body as string);
  return { fake, run, bodies };
}

describe("FR-CTX-03_17c_the_summary_covers_everything_it_stands_for", () => {
  it("reads a chat longer than the model's window in parts, each with the summary so far", async () => {
    const { fake, run, bodies } = setup();
    fake.provider.script = [{ pieces: ["สรุปหนึ่ง"] }, { pieces: ["สรุปสอง"] }];

    expect(await run([say("1", "a".repeat(1_200)), say("2", "b".repeat(1_200))], 1_000)).toBe("สรุปสอง");

    expect(bodies()).toHaveLength(2);
    expect(bodies()[0]).toContain("aaa");
    expect(bodies()[1]).toContain("bbb");
    expect(bodies()[1]).toContain("สรุปหนึ่ง");
  });

  it("starts from an earlier summary", async () => {
    const { fake, run, bodies } = setup();
    fake.provider.script = [{ pieces: ["รวม"] }];
    await run([say("1", "ใหม่")], null, "ของเดิม");
    expect(bodies()[0]).toContain("ของเดิม");
  });

  it.each([
    ["an error", { status: 500 }],
    ["nothing", { pieces: [] }],
    ["half a summary", { pieces: ["ครึ่ง"], finishReason: "length" }],
    ["more than there is room for", { pieces: ["ก".repeat(5_000)] }],
  ])("TC-CTX-031_rejects_on_%s", async (_, round) => {
    const { fake, run } = setup();
    fake.provider.script = [round, round, round];
    await expect(run([say("1", "ก")])).rejects.toThrow();
  });

  it("has a summary that is too long written again, shorter", async () => {
    const { fake, run, bodies } = setup();
    fake.provider.script = [{ pieces: ["ก".repeat(5_000)] }, { pieces: ["ข".repeat(4_000)] }, { pieces: ["สั้นแล้ว"] }];
    expect(await run([say("1", "ใหม่")])).toBe("สั้นแล้ว");
    expect(bodies()).toHaveLength(3);
    expect(bodies()[2]).toContain("ขขข");
  });

  it("gives up when it stays too long, instead of cutting it", async () => {
    const { fake, run, bodies } = setup();
    fake.provider.script = Array.from({ length: 5 }, () => ({ pieces: ["ก".repeat(5_000)] }));
    await expect(run([say("1", "ใหม่")])).rejects.toThrow("too long");
    expect(bodies()).toHaveLength(3);
  });

  it("cuts one very long message instead of leaving any of it out", () => {
    const text = Array.from({ length: 500 }, (_, i) => `ข้อ${i}`).join(" ");
    expect(
      partsOf([say("1", text)], 200)
        .join("")
        .replaceAll("\n\n", ""),
    ).toBe(`ผู้ใช้: ${text}`);
  });
});
