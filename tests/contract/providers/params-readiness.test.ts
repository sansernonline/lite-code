import { describe, expect, it } from "vitest";
import { DIALECTS } from "../../../src/core/providers/connections/types";
import { createMemoryParamsStore, createThreadParams, limitsFor } from "../../../src/core/providers/stream/params";
import { MODEL_STATUS_LABEL, recordOutcome, selectRefusal } from "../../../src/core/providers/stream/readiness";
import { streamChat } from "../../../src/core/providers/stream/chat";
import { toCanonicalJson } from "../../../src/core/schema/content";
import { answerFrames, ask, collect, targetFor } from "./fixtures";
import { startMock } from "./mock-server";
import { nodeClient } from "./node-client";

const client = nodeClient();
const RANGE = { temperature: { min: 0, max: 1 } };
const outOfRange = "ค่านี้อยู่นอกช่วงที่โมเดลรับได้ (0–1) — ใช้ค่าล่าสุดที่ถูกต้องให้แล้ว";

describe("FR-MDL-13 params per thread", () => {
  it("FR-MDL-13_TC-MDL-014_one_thread_does_not_change_another_and_a_new_reader_sees_it", async () => {
    const store = createMemoryParamsStore();
    const limits = limitsFor("openai_compat");

    await createThreadParams(store).set("a", { temperature: 0.2 }, limits);
    const reader = createThreadParams(store);

    expect(await reader.get("a")).toEqual({ temperature: 0.2 });
    expect(await reader.get("b")).toEqual({});
  });

  it("FR-MDL-13_TC-MDL-032_saves_the_edge_and_refuses_beyond_the_models_range", async () => {
    const thread = createThreadParams(createMemoryParamsStore());
    const limits = limitsFor("openai_compat", { paramLimits: RANGE });
    await thread.set("t", { temperature: 0.2 }, limits);

    expect(await thread.set("t", { temperature: 1 }, limits)).toEqual({ isSaved: true, params: { temperature: 1 } });
    for (const temperature of [1.1, -0.1, Number.NaN])
      expect(await thread.set("t", { temperature }, limits)).toEqual({
        isSaved: false,
        params: { temperature: 1 },
        message: outOfRange,
      });
    expect(await thread.get("t")).toEqual({ temperature: 1 });
  });

  it("FR-MDL-13_refuses_a_bad_top_p_and_output_token_count", async () => {
    const thread = createThreadParams(createMemoryParamsStore());
    const limits = limitsFor("anthropic");

    expect((await thread.set("t", { topP: 1.5 }, limits)).isSaved).toBe(false);
    expect((await thread.set("t", { maxOutputTokens: 0.5 }, limits)).isSaved).toBe(false);
  });
});

describe.each(DIALECTS)("readiness: %s", (dialect) => {
  it("FR-MDL-15_TC-MDL-034_a_401_marks_the_key_bad_blocks_selection_and_is_not_retried", async () => {
    const mock = await startMock(() => ({ status: 401, json: {} }));
    const target = targetFor(dialect, mock.url);
    const events = await collect(streamChat(target, ask("hi"), { client }));
    await mock.close();
    events.forEach((event) => recordOutcome(target.connection, event));

    expect(events).toEqual([
      expect.objectContaining({
        message: "ปลายทางปฏิเสธคำขอ (รหัส 401) — ตรวจกุญแจหรือคำขอ ระบบไม่ลองซ้ำเพราะจะได้ผลเดิม",
        isRetryable: false,
      }),
    ]);
    expect(mock.requests).toHaveLength(1);
    expect(MODEL_STATUS_LABEL[target.connection.status]).toBe("กุญแจไม่ถูกต้อง");
    expect(selectRefusal(target.connection)).toBe(
      "เลือกโมเดลนี้ไม่ได้ตอนนี้: กุญแจไม่ถูกต้อง — ไปที่การเชื่อมต่อเพื่อแก้ หรือเลือกเส้นทางอื่นของโมเดลเดียวกัน",
    );
  });

  it("FR-MDL-15_TC-MDL-016_status_follows_a_failed_call_and_recovers_on_success", async () => {
    let status = 402;
    const mock = await startMock(() => (status ? { status, json: {} } : { frames: answerFrames(dialect, ["ok"]) }));
    const target = targetFor(dialect, mock.url);
    const send = async () => {
      for await (const event of streamChat(target, ask("hi"), { client })) recordOutcome(target.connection, event);
      return target.connection.status;
    };

    expect(await send()).toBe("quota_low");
    status = 0;
    expect(await send()).toBe("ready");
    await mock.close();
    expect(await send()).toBe("unreachable");
  });
});

describe("FR-MDL-02 export", () => {
  it("FR-MDL-02_TC-MDL-002_the_export_holds_only_canonical_message_fields", () => {
    const [message] = ask("hi").messages;

    const exported = JSON.parse(toCanonicalJson([{ ...message, cache_control: {} } as typeof message]));

    expect(Object.keys(exported[0])).toEqual(["id", "role", "origin", "blocks"]);
  });
});
