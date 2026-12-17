import { describe, expect, it } from "vitest";
import { bundledPresets } from "../connections/bundled";
import { connectionFromPreset } from "../connections/connection";
import { probeRoute, routeCapabilityCheck } from "./capability";
import { createNameMap } from "./name-map";
import { createRegistry } from "./registry";

function twoRoutes() {
  const registry = createRegistry(createNameMap([{ pattern: "*sonnet*", canonicalName: "Sonnet" }]));
  const preset = (id: string) => bundledPresets().find((p) => p.id === id)!;
  const [direct] = registry.importModels(connectionFromPreset("a", preset("anthropic")), [
    { upstreamModelId: "sonnet" },
  ]);
  const [gateway] = registry.importModels(connectionFromPreset("b", preset("openrouter")), [
    { upstreamModelId: "x/sonnet" },
  ]);
  return { registry, direct, gateway };
}

describe("FR-MDL-05_TC-MDL-005_ui_disables_what_the_route_cannot_do", () => {
  it("disables reasoning effort with a reason, and enables it again on a supporting route", () => {
    const { registry, direct, gateway } = twoRoutes();
    registry.setCapabilities(direct.id, { reasoning: "supported" });
    registry.setCapabilities(gateway.id, { reasoning: "unsupported" });

    const onGateway = routeCapabilityCheck(gateway, ["reasoningEffort"]);
    const onDirect = routeCapabilityCheck(direct, ["reasoningEffort"]);

    expect(onGateway.ok).toBe(false);
    expect(onGateway.disabledOptions).toEqual([
      { option: "reasoningEffort", reason: expect.stringContaining("ให้เหตุผล") },
    ]);
    expect(onDirect).toEqual({ ok: true, disabledOptions: [] });
  });
});

describe("FR-MDL-04_TC-MDL-023_failed_vision_probe_records_only_that_routes_flags", () => {
  it("reports the failed check and leaves the direct route's vision flag alone", async () => {
    const { registry, direct, gateway } = twoRoutes();
    registry.setCapabilities(direct.id, { vision: "supported" });

    const message = await probeRoute(registry, gateway.id, {
      streaming: async () => true,
      vision: async () => false,
    });

    expect(message).toBe("ตรวจความสามารถไม่ครบ: รับภาพ — ไม่ผ่าน ตัวเลือกที่เกี่ยวข้องจะถูกปิดกับเส้นทางนี้");
    expect(registry.route(gateway.id)!.capabilities).toMatchObject({ streaming: "supported", vision: "unknown" });
    expect(registry.route(direct.id)!.capabilities.vision).toBe("supported");
  });
});

describe("FR-MDL-05_TC-MDL-024_attach_image_follows_the_route", () => {
  it("disables attach-image on the route without vision and re-enables it on switching back", async () => {
    const { registry, direct, gateway } = twoRoutes();
    registry.setCapabilities(direct.id, { vision: "supported" });
    await probeRoute(registry, gateway.id, { vision: async () => false });

    const onGateway = routeCapabilityCheck(registry.route(gateway.id)!, ["attachImage"]);
    const backOnDirect = routeCapabilityCheck(registry.route(direct.id)!, ["attachImage"]);

    expect(onGateway.disabledOptions).toEqual([{ option: "attachImage", reason: expect.stringContaining("รับภาพ") }]);
    expect(backOnDirect.ok).toBe(true);
  });
});
