import { describe, expect, it } from "vitest";
import { OPENROUTER_KEY } from "../../secrets/fixtures";
import { bundledPresets } from "./bundled";
import { addConnection, createConnectionStore } from "./connection";
import { discoverModels, MAX_MODELS, parseModelIds } from "./discovery";
import { createRegistry } from "../registry/registry";
import { createNameMap } from "../registry/name-map";
import { stubClient, stubInvoke } from "./test-helpers";

const invoke = stubInvoke("…abcd");
const modelIds = Array.from({ length: 12 }, (_, i) => `vendor/model-${i}`);
const listing = () => ({ status: 200, body: { data: modelIds.map((id) => ({ id })) } });

async function openRouterConnection() {
  const store = createConnectionStore();
  const preset = bundledPresets().find((p) => p.id === "openrouter")!;
  const { client } = stubClient(listing);
  const result = await addConnection(store, { name: "OR", preset, secret: OPENROUTER_KEY }, { client, invoke });
  if (!result.ok) throw new Error("setup failed");
  return { connection: result.connection, client };
}

describe("FR-CONN-03_TC-CONN-004_discovery_then_import_only_the_chosen", () => {
  it("shows the count found and imports just the 5 picked, not all", async () => {
    const { connection, client } = await openRouterConnection();
    const registry = createRegistry(createNameMap([]));

    const found = await discoverModels(connection, client);
    registry.importModels(
      connection,
      found.slice(0, 5).map((upstreamModelId) => ({ upstreamModelId })),
    );

    expect(found).toHaveLength(12);
    expect(connection.discoveredModelCount).toBe(12);
    expect(registry.routes()).toHaveLength(5);
  });
});

describe("FR-CONN-03_TC-CONN-025_import_zero_models", () => {
  it("imports nothing, keeps the connection, and shows no model in the picker", async () => {
    const store = createConnectionStore();
    const { connection, client } = await openRouterConnection();
    store.add(connection);
    const registry = createRegistry(createNameMap([]));

    await discoverModels(connection, client);
    const imported = registry.importModels(connection, []);

    expect(imported).toEqual([]);
    expect(registry.models()).toEqual([]);
    expect(store.list()).toHaveLength(1);
  });
});

describe("FR-CONN-03_discovery_input_limits", () => {
  it("fails on a non-2xx answer", async () => {
    const { connection } = await openRouterConnection();
    const { client } = stubClient(() => ({ status: 500, body: { data: [{ id: "x" }] } }));

    await expect(discoverModels(connection, client)).rejects.toThrow("HTTP 500");
  });

  it("keeps at most 5,000 models", () => {
    const data = Array.from({ length: 6000 }, (_, i) => ({ id: `m-${i}` }));

    expect(parseModelIds({ data })).toHaveLength(MAX_MODELS);
  });

  it("drops ids over 256 characters and strips control characters", () => {
    const data = [{ id: "x".repeat(257) }, { id: "ok\u0000-\u001b[31mred\u007f" }, { id: "\u0007" }];

    expect(parseModelIds({ data })).toEqual(["ok-[31mred"]);
  });
});
