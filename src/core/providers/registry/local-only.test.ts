import { describe, expect, it } from "vitest";
import { bundledPresets } from "../connections/bundled";
import { connectionFromPreset } from "../connections/connection";
import { gateRoute } from "./local-only";
import type { SendContext } from "./local-only";
import type { Route } from "./types";
import { createRegistry } from "./registry";
import { createRouteLog } from "./route-log";
import { createNameMap } from "./name-map";
import { stubClient } from "../connections/test-helpers";

function threeRoutes() {
  const registry = createRegistry(createNameMap([]));
  const of = (id: string, model: string) =>
    registry.importModels(
      connectionFromPreset(
        id,
        bundledPresets().find((p) => p.id === id)!,
      ),
      [{ upstreamModelId: model }],
    )[0];
  return [of("anthropic", "cloud"), of("openrouter", "relay"), of("lmstudio", "local")];
}

/** The send path in miniature: gate first, and only an allowed route reaches the (stubbed) network. */
async function sendThroughGate(routes: Route[], context: SendContext) {
  const { client, calls } = stubClient(() => ({ status: 200 }));
  for (const route of routes)
    if (gateRoute(route, context, routes).allowed)
      await client({ connectionId: route.connectionId, path: `route:${route.id}`, method: "GET", headers: {} });
  return calls.map((c) => c.path);
}

describe("FR-CONN-07_TC-CONN-010_local_only_mode_blocks_non_on_device_routes", () => {
  it("blocks direct and third-party routes with a reason and makes no network call", async () => {
    const routes = threeRoutes();
    const context = { workspaceLocalOnly: true, folderLocalOnly: false };

    const sent = await sendThroughGate(routes, context);

    expect(sent).toEqual([`route:${routes[2].id}`]);
    expect(gateRoute(routes[0], context, routes)).toMatchObject({
      allowed: false,
      reason: expect.stringContaining("ในเครื่อง"),
    });
  });
});

describe("FR-CONN-07_TC-CONN-011_folder_rule_blocks_cloud_send", () => {
  it("refuses a cloud route because of the folder rule and offers the on-device route", () => {
    const routes = threeRoutes();

    const gate = gateRoute(routes[0], { workspaceLocalOnly: false, folderLocalOnly: true }, routes);

    expect(gate).toMatchObject({ allowed: false, reason: expect.stringContaining("โฟลเดอร์") });
    expect(gate.allowed === false && gate.alternatives.map((r) => r.dataRoute)).toEqual(["on_device"]);
  });
});

describe("FR-CONN-07_TC-CONN-031_local_only_allows_the_on_device_route", () => {
  it("allows it, records on_device for the message and sends nothing off the machine", async () => {
    const routes = threeRoutes();
    const log = createRouteLog();

    const sent = await sendThroughGate([routes[2]], { workspaceLocalOnly: true, folderLocalOnly: false });
    log.record("msg-1", routes[2]);

    expect(sent).toEqual([`route:${routes[2].id}`]);
    expect(routes[2].dataRoute).toBe("on_device");
    expect(log.lookup("msg-1")).toMatchObject({ found: true, dataRoute: "on_device" });
  });
});
