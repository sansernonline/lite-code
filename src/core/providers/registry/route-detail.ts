import type { ModelEntry, Route } from "./types";

export const MIXED_ROUTE_WARNING = "โมเดลนี้มีทั้งเส้นทางตรงและผ่านตัวกลาง — ตรวจธงของแต่ละเส้นทางก่อนเลือก";

/** The 7 fields FR-MDL-03 asks for. Speed stays null until measured from real use (display text: OQ). */
export function routeDetail(route: Route, connectionName: string) {
  return {
    connection: connectionName,
    upstreamModelId: route.upstreamModelId,
    contextWindow: route.contextWindow,
    price: { inMicros: route.priceInMicros, outMicros: route.priceOutMicros },
    speedTps: route.speedTps,
    capabilities: route.capabilities,
    dataRoute: route.dataRoute,
  };
}

export function mixedRouteWarning(model: ModelEntry): string | null {
  const flags = new Set(model.routes.map((r) => r.dataRoute));
  return flags.has("direct") && flags.has("third_party") ? MIXED_ROUTE_WARNING : null;
}
