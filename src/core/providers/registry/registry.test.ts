import { describe, expect, it } from "vitest";
import { connectionFromPreset } from "../connections/connection";
import { bundledPresets } from "../connections/bundled";
import type { Connection } from "../connections/types";
import { bundledNameMap } from "./bundled";
import { createNameMap } from "./name-map";
import { createRegistry } from "./registry";
import { mixedRouteWarning, routeDetail } from "./route-detail";

const connectionOf = (presetId: string): Connection =>
  connectionFromPreset(
    presetId,
    bundledPresets().find((p) => p.id === presetId)!,
  );

const newRegistry = () => createRegistry(bundledNameMap());

describe("FR-CONN-05_TC-CONN-007_same_model_from_two_connections_is_one_logical_model", () => {
  it("shows one Claude Sonnet 5 entry with 2 routes", () => {
    const registry = newRegistry();

    registry.importModels(connectionOf("anthropic"), [{ upstreamModelId: "claude-sonnet-5" }]);
    registry.importModels(connectionOf("openrouter"), [{ upstreamModelId: "anthropic/claude-sonnet-5" }]);

    const models = registry.models();
    expect(models).toHaveLength(1);
    expect(models[0].displayName).toBe("Claude Sonnet 5");
    expect(models[0].routes.map((r) => r.upstreamModelId)).toEqual(["claude-sonnet-5", "anthropic/claude-sonnet-5"]);
  });
});

describe("FR-CONN-05_TC-CONN-008_user_can_split_a_wrong_merge", () => {
  it("moves the route to its own named model and keeps its settings", () => {
    const registry = newRegistry();
    registry.importModels(connectionOf("anthropic"), [{ upstreamModelId: "claude-sonnet-5", contextWindow: 200_000 }]);
    const [wrong] = registry.importModels(connectionOf("openrouter"), [
      { upstreamModelId: "anthropic/claude-sonnet-5", contextWindow: 150_000, priceInMicros: 3_000_000 },
    ]);

    registry.splitRoute(wrong.id, "Sonnet via gateway");

    const byName = Object.fromEntries(registry.models().map((m) => [m.displayName, m]));
    expect(Object.keys(byName).sort()).toEqual(["Claude Sonnet 5", "Sonnet via gateway"]);
    expect(byName["Sonnet via gateway"].isUserMerged).toBe(true);
    expect(byName["Sonnet via gateway"].routes[0]).toMatchObject({ contextWindow: 150_000, priceInMicros: 3_000_000 });
    expect(byName["Claude Sonnet 5"].routes).toHaveLength(1);
  });
});

describe("FR-CONN-05_TC-CONN-026_merged_routes_with_different_data_flags_warn", () => {
  it("warns about direct plus gateway and keeps both routes separately flagged", () => {
    const registry = newRegistry();
    registry.importModels(connectionOf("anthropic"), [{ upstreamModelId: "claude-sonnet-5" }]);
    registry.importModels(connectionOf("openrouter"), [{ upstreamModelId: "anthropic/claude-sonnet-5" }]);

    const [model] = registry.models();

    expect(mixedRouteWarning(model)).toBe("โมเดลนี้มีทั้งเส้นทางตรงและผ่านตัวกลาง — ตรวจธงของแต่ละเส้นทางก่อนเลือก");
    expect(model.routes.map((r) => r.dataRoute)).toEqual(["direct", "third_party"]);
  });
});

describe("FR-MDL-03_TC-MDL-003_registry_keeps_all_fields_per_route", () => {
  it("shows connection, upstream id, context, prices, speed, capabilities and data flag for each route", () => {
    const registry = newRegistry();
    const connection = connectionOf("openai");
    const [route] = registry.importModels(connection, [
      { upstreamModelId: "gpt-x", contextWindow: 128_000, priceInMicros: 1_000_000, priceOutMicros: 4_000_000 },
    ]);

    expect(routeDetail(route, connection.name)).toEqual({
      connection: connection.name,
      upstreamModelId: "gpt-x",
      contextWindow: 128_000,
      price: { inMicros: 1_000_000, outMicros: 4_000_000 },
      speedTps: null,
      capabilities: route.capabilities,
      dataRoute: "direct",
    });
  });
});

describe("FR-MDL-03_TC-MDL-022_one_name_one_route_shows_all_seven_fields", () => {
  it("returns 7 fields for an unmeasured route, with speed left empty", () => {
    const registry = newRegistry();
    const connection = connectionOf("deepseek");
    const [route] = registry.importModels(connection, [{ upstreamModelId: "only-here" }]);

    const detail = routeDetail(route, connection.name);

    expect(registry.models()).toHaveLength(1);
    expect(registry.models()[0].routes).toHaveLength(1);
    expect(Object.keys(detail)).toHaveLength(7);
    expect(detail.speedTps).toBeNull();
  });
});

describe("FR-MDL-04_TC-MDL-004_capability_flags_differ_between_routes_of_one_model", () => {
  it("keeps prompt caching on the direct route only", () => {
    const registry = newRegistry();
    const [direct] = registry.importModels(connectionOf("anthropic"), [{ upstreamModelId: "claude-sonnet-5" }]);
    const [gateway] = registry.importModels(connectionOf("openrouter"), [
      { upstreamModelId: "anthropic/claude-sonnet-5" },
    ]);

    registry.setCapabilities(direct.id, { promptCache: "supported" });
    registry.setCapabilities(gateway.id, { promptCache: "unsupported" });

    const [model] = registry.models();
    expect(model.routes.map((r) => r.capabilities.promptCache)).toEqual(["supported", "unsupported"]);
  });
});

describe("FR-CONN-05_name_map_unit", () => {
  it("lets a user entry win over the system entry", () => {
    const map = createNameMap([{ pattern: "m-*", canonicalName: "System" }]);

    map.addUser("m-1", "Mine");

    expect([map.resolve("m-1"), map.resolve("m-2")]).toEqual(["Mine", "System"]);
  });
});

describe("FR-CONN-03_import_skips_models_already_imported", () => {
  it("adds a model once even when picked twice", () => {
    const registry = newRegistry();
    const connection = connectionOf("openai");

    registry.importModels(connection, [{ upstreamModelId: "gpt-x" }]);
    const again = registry.importModels(connection, [{ upstreamModelId: "gpt-x" }]);

    expect([again.length, registry.routes().length]).toEqual([0, 1]);
  });
});

describe("FR-CONN-05_split_is_remembered_in_the_name_map", () => {
  it("names the same upstream id the user's way on the next import", () => {
    const nameMap = createNameMap([]);
    const registry = createRegistry(nameMap);
    const [route] = registry.importModels(connectionOf("openrouter"), [{ upstreamModelId: "vendor/m" }]);

    registry.splitRoute(route.id, "My M");

    expect(nameMap.resolve("vendor/m")).toBe("My M");
  });
});
