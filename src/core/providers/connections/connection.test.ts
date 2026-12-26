import { describe, expect, it, afterEach } from "vitest";
import { createLogger } from "../../log";
import { clearRegisteredSecrets } from "../../secrets";
import { OPENAI_KEY } from "../../secrets/fixtures";
import { bundledPresets } from "./bundled";
import { addConnection, connectionFromPreset, createConnectionStore } from "./connection";
import { testConnection } from "./status";
import { loadPresets } from "./preset";
import { connectionRow, DATA_ROUTE_LABEL } from "./view";
import { refuse, stubClient, stubInvoke } from "./test-helpers";
import type { Preset } from "./types";
import { createRegistry } from "../registry/registry";
import { createNameMap } from "../registry/name-map";
import { createRouteLog } from "../registry/route-log";

afterEach(clearRegisteredSecrets);

const invoke = stubInvoke("…7890");
const preset = (id: string) => bundledPresets().find((p) => p.id === id) as Preset;
const ok = () => ({ status: 200, body: { data: [{ id: "m1" }] } });

const customPresetFile = (baseUrl: string) => ({
  name: "acme.preset.json",
  content: JSON.stringify({
    schemaVersion: 1,
    id: "acme",
    displayName: "Acme AI",
    dialect: "openai_compat",
    baseUrl,
    auth: { scheme: "bearer" },
    defaultDataRoute: "direct",
    discovery: { path: "/models" },
    quirks: {},
    privacyParams: null,
    credit: null,
  }),
});

describe("FR-MDL-01_TC-MDL-001_bundled_presets_cover_the_required_sources", () => {
  it("ships at least the 9 sources, all built from the 3 dialects and editable", () => {
    const presets = bundledPresets();

    expect(presets.map((p) => p.id).sort()).toEqual([
      "anthropic",
      "deepseek",
      "google",
      "lmstudio",
      "moonshot",
      "ollama",
      "openai",
      "openrouter",
      "xai",
    ]);
    expect(presets.every((p) => ["anthropic", "google", "openai_compat"].includes(p.dialect))).toBe(true);
  });
});

describe("FR-CONN-01_TC-CONN-023_bad_key_connection_is_not_added", () => {
  it("shows the auth message and leaves Bad-Key out of the list", async () => {
    const store = createConnectionStore();
    const { client } = stubClient(() => ({ status: 401 }));

    const result = await addConnection(
      store,
      { name: "Bad-Key", preset: preset("openai"), secret: OPENAI_KEY },
      { client, invoke },
    );

    expect(result).toMatchObject({
      ok: false,
      status: "bad_credentials",
      message: "เชื่อมต่อไม่สำเร็จ: ปลายทางไม่ยอมรับกุญแจนี้ — ตรวจว่าคัดลอกกุญแจครบ แล้วลองใหม่",
    });
    expect(store.list()).toEqual([]);
  });
});

describe("FR-MDL-01_TC-MDL-020_preset_with_wrong_key_is_rejected_without_leaking_it", () => {
  it("reports bad credentials, imports nothing and keeps the key out of the log", async () => {
    const lines: string[] = [];
    const log = createLogger({ source: "conn", write: (l) => lines.push(l) });
    const store = createConnectionStore();
    const { client, calls } = stubClient(() => ({ status: 401 }));

    const result = await addConnection(
      store,
      { name: "OpenAI", preset: preset("openai"), secret: OPENAI_KEY },
      { client, invoke, log },
    );

    expect(result).toMatchObject({ ok: false, status: "bad_credentials" });
    expect(calls[0]).toMatchObject({ connectionId: expect.any(String), path: "/models" });
    expect(JSON.stringify(calls)).not.toContain(OPENAI_KEY);
    expect(lines.length).toBeGreaterThan(0);
    expect(lines.join("\n")).not.toContain(OPENAI_KEY);
    expect(store.list()).toEqual([]);
  });
});

describe("FR-CONN-12_TC-CONN-016_all_four_statuses_are_reported", () => {
  it("maps wrong key, low quota, closed endpoint and a good key to the four statuses", async () => {
    const statusOf = async (
      reply: () => { status: number; body?: unknown },
      quotaRemaining?: () => Promise<number>,
    ) => {
      const { client } = stubClient(reply);
      const connection = connectionFromPreset("x", preset("openai"));
      return (await testConnection(connection, { client, quotaRemaining })).status;
    };

    const statuses = [
      await statusOf(() => ({ status: 401 })),
      await statusOf(ok, async () => 0.1),
      await statusOf(refuse),
      await statusOf(ok, async () => 0.9),
    ];

    expect(statuses).toEqual(["bad_credentials", "quota_low", "unreachable", "ready"]);
  });
});

describe("FR-CONN-12_TC-CONN-033_healthy_connection_is_ready", () => {
  it("adds the connection as ready with the Thai label and no warning status", async () => {
    const store = createConnectionStore();
    const { client } = stubClient(ok);

    await addConnection(
      store,
      { name: "Main", preset: preset("openai"), secret: OPENAI_KEY },
      { client, invoke, quotaRemaining: async () => 0.8 },
    );

    expect(connectionRow(store.list()[0]).statusLabel).toBe("พร้อมใช้งาน");
  });
});

describe("FR-CONN-06_TC-CONN-009_data_route_flag_shows_all_three_values", () => {
  it("labels direct, third_party and on_device connections from their type", async () => {
    const store = createConnectionStore();
    const { client } = stubClient(ok);
    const deps = { client, invoke };

    await addConnection(store, { name: "A", preset: preset("anthropic"), secret: OPENAI_KEY }, deps);
    await addConnection(store, { name: "B", preset: preset("openrouter"), secret: OPENAI_KEY }, deps);
    await addConnection(store, { name: "C", preset: preset("lmstudio") }, deps);

    expect(store.list().map((c) => connectionRow(c).dataPathLabel)).toEqual([
      DATA_ROUTE_LABEL.direct,
      DATA_ROUTE_LABEL.third_party,
      DATA_ROUTE_LABEL.on_device,
    ]);
    expect(Object.values(DATA_ROUTE_LABEL)).toEqual(["ต่อตรง", "ตัวกลาง (OpenRouter)", "ในเครื่อง"]);
  });
});

describe("NFR-MAINT-01_TC-NFR-020_new_openai_style_provider_needs_only_a_config_file", () => {
  it("adds a provider from a new JSON file and discovers its models with no code change", async () => {
    const { presets } = loadPresets([customPresetFile("https://api.acme.example/v1")]);
    const store = createConnectionStore();
    const { client, calls } = stubClient(ok);

    const result = await addConnection(
      store,
      { name: "Acme", preset: presets[0], secret: OPENAI_KEY },
      { client, invoke },
    );

    expect(result.ok).toBe(true);
    expect(calls[0].path).toBe("/models");
    expect(result).toMatchObject({ connection: { baseUrl: "https://api.acme.example/v1" } });
  });
});

describe("NFR-MAINT-01_TC-NFR-039_config_file_with_unreachable_url_does_not_crash", () => {
  it("lists the provider, reports unreachable, and rejects a broken file without throwing", async () => {
    const broken = { name: "broken.preset.json", content: "{not json" };
    const { presets, rejected } = loadPresets([customPresetFile("https://down.example/v1"), broken]);
    const store = createConnectionStore();
    const { client } = stubClient(refuse);

    const result = await addConnection(
      store,
      { name: "Down", preset: presets[0], secret: OPENAI_KEY },
      { client, invoke },
    );

    expect(presets.map((p) => p.id)).toEqual(["acme"]);
    expect(rejected.map((r) => r.name)).toEqual(["broken.preset.json"]);
    expect(result).toMatchObject({
      ok: false,
      status: "unreachable",
      message: "เชื่อมต่อปลายทางไม่ได้ — ตรวจที่อยู่ปลายทางและอินเทอร์เน็ต หรือเปิดโปรแกรมในเครื่องก่อน",
    });
  });
});

describe("FR-CONN-01_TC-CONN-023_manual_openai_compatible_provider", () => {
  it("adds a hand-typed endpoint as third_party", async () => {
    const store = createConnectionStore();
    const { client, calls } = stubClient(ok);

    const result = await addConnection(
      store,
      { name: "My Gateway", dialect: "openai_compat", baseUrl: "https://gw.example/v1", secret: OPENAI_KEY },
      { client, invoke },
    );

    expect(result).toMatchObject({ ok: true, connection: { presetId: null, dataRoute: "third_party" } });
    expect(calls[0].path).toBe("/models");
    expect(result).toMatchObject({ connection: { baseUrl: "https://gw.example/v1" } });
  });

  it.each([
    "http://evil.example/v1",
    "http://localhost:1234/v1",
    "file:///etc/passwd",
    "javascript:alert(1)",
    "https://user:pass@gw.example/v1",
  ])("refuses %s without calling it", async (baseUrl) => {
    const store = createConnectionStore();
    const { client, calls } = stubClient(ok);

    const result = await addConnection(store, { name: "X", dialect: "openai_compat", baseUrl }, { client, invoke });

    expect([result.ok, calls.length, store.list().length]).toEqual([false, 0, 0]);
  });

  it("refuses a second connection with the same name", async () => {
    const store = createConnectionStore();
    const { client } = stubClient(ok);
    const input = { name: "Main", preset: preset("openai"), secret: OPENAI_KEY };
    await addConnection(store, input, { client, invoke });

    const second = await addConnection(store, input, { client, invoke });

    expect([second.ok, store.list().length]).toEqual([false, 1]);
  });
});

describe("NFR-SEC_preset_base_url_is_checked_when_edited", () => {
  it.each([
    ["openai", "http://evil.example/v1"],
    ["openai", "https://user:pass@api.openai.com/v1"],
    ["openai", "file:///etc/passwd"],
    ["lmstudio", "http://evil.example/v1"],
  ])("refuses %s edited to %s", async (id, baseUrl) => {
    const store = createConnectionStore();
    const { client, calls } = stubClient(ok);

    const result = await addConnection(store, { name: "X", preset: preset(id), baseUrl }, { client, invoke });

    expect([result.ok, calls.length]).toEqual([false, 0]);
  });

  it("turns an on_device preset pointed at a remote https host into third_party", async () => {
    const store = createConnectionStore();
    const { client } = stubClient(ok);

    const result = await addConnection(
      store,
      { name: "X", preset: preset("lmstudio"), baseUrl: "https://gpu.example/v1" },
      { client, invoke },
    );

    expect(result).toMatchObject({ ok: true, connection: { dataRoute: "third_party" } });
  });
});

describe("FR-CONN-12_status_edges", () => {
  it("treats 403 as bad credentials", async () => {
    const { client } = stubClient(() => ({ status: 403 }));

    const { status } = await testConnection(connectionFromPreset("x", preset("openai")), { client });

    expect(status).toBe("bad_credentials");
  });

  it.each([
    [0.14, "quota_low"],
    [0.15, "ready"],
    [0.16, "ready"],
  ])("quota left %s → %s", async (left, expected) => {
    const { client } = stubClient(ok);
    const deps = { client, quotaRemaining: async () => left };

    const { status } = await testConnection(connectionFromPreset("x", preset("openai")), deps);

    expect(status).toBe(expected);
  });
});

describe("NFR-SEC-01_key_goes_to_the_keychain_only", () => {
  async function addRefused(remove: () => void = () => {}) {
    const commands: [string, unknown?][] = [];
    const lines: string[] = [];
    const spyInvoke = async (command: string, args: Record<string, unknown>) => {
      commands.push([command, args]);
      if (command === "connection_remove") remove();
      return { connection: { id: "core-id" }, hasSecret: true, secretHint: "…7890" };
    };
    const { client } = stubClient(() => (commands.push(["call"]), { status: 401 }));
    const result = await addConnection(
      createConnectionStore(),
      { name: "Main", preset: preset("openai"), secret: OPENAI_KEY },
      { client, invoke: spyInvoke, log: createLogger({ source: "conn", write: (l) => lines.push(l) }) },
    );
    return { commands, lines, result };
  }

  it("adds the record, stores the key, tests, and removes the record when the endpoint refuses", async () => {
    const { commands } = await addRefused();

    const { baseUrl } = preset("openai");
    expect(commands).toEqual([
      ["connection_add", { name: "Main", dialect: "openai_compat", baseUrl, presetId: "openai" }],
      ["connection_set_secret", { connectionId: "core-id", secret: OPENAI_KEY }],
      ["call"],
      ["connection_remove", { connectionId: "core-id" }],
    ]);
  });

  it("still says why the test failed when the removal fails too, and warns", async () => {
    const { lines, result } = await addRefused(() => {
      throw new Error("core is down");
    });

    expect(result).toMatchObject({ ok: false, status: "bad_credentials", message: expect.stringContaining("กุญแจ") });
    expect(lines.join("\n")).toContain("could not remove");
  });

  it("removes the record when storing the key throws, and passes the error on", async () => {
    const commands: string[] = [];
    const failingInvoke = async (command: string) => {
      commands.push(command);
      if (command === "connection_set_secret") throw new Error("keychain is locked");
      return { connection: { id: "core-id" } };
    };
    const store = createConnectionStore();
    const adding = addConnection(
      store,
      { name: "Main", preset: preset("openai"), secret: OPENAI_KEY },
      { client: stubClient(ok).client, invoke: failingInvoke },
    );

    await expect(adding).rejects.toThrow("keychain is locked");
    expect(commands).toEqual(["connection_add", "connection_set_secret", "connection_remove"]);
    expect(store.list()).toEqual([]);
  });

  it("NFR-SEC-01_removes_the_record_when_it_cannot_be_confirmed", async () => {
    const commands: string[] = [];
    const failingInvoke = async (command: string) => {
      commands.push(command);
      if (command === "connection_confirm") throw new Error("store is gone");
      return { connection: { id: "core-id" }, hasSecret: true, secretHint: "…7890" };
    };
    const store = createConnectionStore();
    const adding = addConnection(
      store,
      { name: "Main", preset: preset("openai"), secret: OPENAI_KEY },
      { client: stubClient(ok).client, invoke: failingInvoke },
    );

    await expect(adding).rejects.toThrow("store is gone");
    expect(commands.slice(-2)).toEqual(["connection_confirm", "connection_remove"]);
    expect(store.list()).toEqual([]);
  });

  it.each([
    ["duplicate_name", "ชื่อนี้ถูกใช้แล้ว"],
    ["refused_by_user", "ยกเลิกการเพิ่ม"],
    ["ask_open", "ตอบหรือปิดหน้าต่างนั้นก่อน"],
    ["invalid_base_url", "https://"],
    ["db_failed", "db_failed"],
  ])("FR-CONN-01_a_%s_from_the_core_is_a_result_with_a_thai_message", async (code, text) => {
    const refusing = async () => Promise.reject(code);

    const result = await addConnection(
      createConnectionStore(),
      { name: "Main", preset: preset("openai"), secret: OPENAI_KEY },
      { client: stubClient(ok).client, invoke: refusing },
    );

    expect(result).toEqual({ ok: false, status: "invalid", message: expect.stringContaining(text) });
    expect(!result.ok && result.message).toMatch(/[ก-๙]/);
  });

  async function addWithKey() {
    const calls: [string, Record<string, unknown>][] = [];
    const spyInvoke = async (cmd: string, args: Record<string, unknown>) => {
      calls.push([cmd, args]);
      return { connection: { id: "core-id" }, hasSecret: true, secretHint: "…7890" };
    };
    const store = createConnectionStore();
    const { client } = stubClient(ok);
    const result = await addConnection(
      store,
      { name: "Main", preset: preset("openai"), secret: OPENAI_KEY },
      { client, invoke: spyInvoke },
    );
    return { calls, store, result };
  }

  it("writes the key through connection_set_secret", async () => {
    const { calls, result } = await addWithKey();

    expect(calls.slice(1)).toEqual([
      ["connection_set_secret", { connectionId: result.ok && result.connection.id, secret: OPENAI_KEY }],
      ["connection_confirm", { connectionId: "core-id", status: "ready" }],
    ]);
  });

  it("keeps the key out of the saved list and the route log", async () => {
    const { store } = await addWithKey();
    const registry = createRegistry(createNameMap([]));
    const routeLog = createRouteLog();
    routeLog.record("m1", registry.importModels(store.list()[0], [{ upstreamModelId: "gpt-x" }])[0]);

    const saved = JSON.stringify(store.list()) + JSON.stringify(routeLog.entries());

    expect(saved).not.toContain(OPENAI_KEY);
  });

  it("keeps the key out of a failed add's message", async () => {
    const { client } = stubClient(() => ({ status: 500 }));

    const result = await addConnection(
      createConnectionStore(),
      { name: "Main", preset: preset("openai"), secret: OPENAI_KEY },
      { client, invoke },
    );

    expect(JSON.stringify(result)).not.toContain(OPENAI_KEY);
  });

  it("keeps the last-4 hint and shows it in the table row", async () => {
    const { store } = await addWithKey();

    expect(connectionRow(store.list()[0]).keyHint).toBe("…7890");
  });
});
