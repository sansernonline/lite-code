import { describe, expect, it } from "vitest";
import { bundledPresets } from "../../../src/core/providers/connections/bundled";
import { addConnection, createConnectionStore } from "../../../src/core/providers/connections/connection";
import { connectionRow } from "../../../src/core/providers/connections/view";
import { streamChat } from "../../../src/core/providers/stream/chat";
import { answerFrames, ask, collect, textOf } from "./fixtures";
import { startMock } from "./mock-server";
import { fakeCore, KEY, nodeClient, remember } from "./node-client";

const preset = (id: string) => bundledPresets().find((p) => p.id === id)!;

describe("openai_compat connections", () => {
  it("FR-CONN-02_TC-CONN-001_is_saved_as_ready_and_shows_no_full_key", async () => {
    const mock = await startMock(() => ({ json: { data: [] } }));
    const store = createConnectionStore();

    // A plain endpoint must be https; the fetch stand-in points it at the mock.
    const added = await addConnection(
      store,
      { name: "Test-Gateway", dialect: "openai_compat", baseUrl: "https://gw.example", secret: KEY },
      { client: nodeClient(), invoke: fakeCore(() => mock.url) },
    );
    await mock.close();

    expect(added.ok).toBe(true);
    expect(connectionRow(store.list()[0])).toMatchObject({ statusLabel: "พร้อมใช้งาน", keyHint: "6789" });
    expect(JSON.stringify(store.list())).not.toContain(KEY);
  });

  it("FR-CONN-02_TC-CONN-003_one_adapter_serves_four_endpoints_that_differ_by_url_and_key", async () => {
    const answers: string[] = [];
    for (const [id, key] of [
      ["openai", "key-a"],
      ["openrouter", "key-b"],
      ["deepseek", "key-c"],
      ["lmstudio", undefined],
    ]) {
      const mock = await startMock(() => ({ frames: answerFrames("openai_compat", [`from ${id}`]) }));
      const { dialect, auth } = preset(id!);
      const connection = remember({ id: `conn-${id}`, dialect, auth, baseUrl: `${mock.url}/v1` }, key ?? "");
      const events = await collect(streamChat({ connection, model: "m-1" }, ask("hi"), { client: nodeClient() }));
      await mock.close();
      expect(mock.requests[0].headers.authorization).toBe(key && `Bearer ${key}`);
      answers.push(textOf(events));
    }

    expect(answers).toEqual(["from openai", "from openrouter", "from deepseek", "from lmstudio"]);
  });

  it("FR-CONN-02_TC-CONN-024_a_closed_endpoint_is_not_saved_and_says_how_to_fix_it", async () => {
    const mock = await startMock(() => ({}));
    await mock.close();
    const store = createConnectionStore();

    const added = await addConnection(
      store,
      { name: "closed", preset: preset("ollama"), baseUrl: `${mock.url}/v1` },
      { client: nodeClient(), invoke: fakeCore() },
    );

    expect(added).toEqual({
      ok: false,
      status: "unreachable",
      message: "เชื่อมต่อปลายทางไม่ได้ — ตรวจที่อยู่ปลายทางและอินเทอร์เน็ต หรือเปิดโปรแกรมในเครื่องก่อน",
    });
    expect(store.list()).toEqual([]);
  });
});
