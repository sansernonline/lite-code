import { describe, expect, it } from "vitest";
import { createLogger } from "../../log";
import { bundledPresets } from "../connections/bundled";
import { connectionFromPreset } from "../connections/connection";
import { createNameMap } from "./name-map";
import { createRegistry } from "./registry";
import { createRouteLog, NO_ROUTE_MESSAGE } from "./route-log";

function routes() {
  const registry = createRegistry(createNameMap([]));
  const of = (id: string, model: string) =>
    registry.importModels(
      connectionFromPreset(
        id,
        bundledPresets().find((p) => p.id === id)!,
      ),
      [{ upstreamModelId: model }],
    )[0];
  return [of("openai", "a"), of("openrouter", "b")];
}

describe("FR-CONN-09_TC-CONN-013_every_message_records_its_route", () => {
  it("returns the right route per message, also after a save and reload", () => {
    const [routeA, routeB] = routes();
    const log = createRouteLog();
    log.record("m1", routeA);
    log.record("m2", routeB);

    const reloaded = createRouteLog(JSON.parse(JSON.stringify(log.entries())));

    expect([reloaded.lookup("m1"), reloaded.lookup("m2")]).toMatchObject([
      { found: true, routeId: routeA.id, dataRoute: "direct" },
      { found: true, routeId: routeB.id, dataRoute: "third_party" },
    ]);
  });
});

describe("FR-CONN-06_TC-CONN-027_message_without_route_record_is_still_readable", () => {
  it("says the route was not found and shows no flag", () => {
    const log = createRouteLog();

    expect(log.lookup("lost")).toEqual({ found: false, message: NO_ROUTE_MESSAGE });
    expect(NO_ROUTE_MESSAGE).toBe("ไม่พบเส้นทางของข้อความนี้ — ข้อความยังอ่านได้ตามปกติ");
  });
});

describe("FR-CONN-09_TC-CONN-029_lookup_with_incomplete_route_data", () => {
  it("shows the normal message's route and the not-found text for a damaged one, without throwing", () => {
    const [route] = routes();
    const damaged = { messageId: "bad", routeId: route.id, dataRoute: "garbage" } as never;
    const log = createRouteLog([damaged]);
    log.record("good", route);

    expect(log.lookup("good")).toMatchObject({ found: true, dataRoute: "direct" });
    expect(log.lookup("bad")).toEqual({ found: false, message: NO_ROUTE_MESSAGE });
  });
});

describe("FR-CONN-09_CONN-020-E2_missing_route_is_logged_as_error", () => {
  it("writes one error line for a damaged row and one for a lookup miss", () => {
    const lines: string[] = [];
    const logger = createLogger({ source: "route", write: (l) => lines.push(l) });
    const log = createRouteLog([{ messageId: "bad", dataRoute: "garbage" } as never], logger);

    log.lookup("bad");

    expect(lines.map((l) => / ERROR /.test(l))).toEqual([true, true]);
  });
});
