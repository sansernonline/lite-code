import { DATA_ROUTES } from "../connections/types";
import type { DataRoute } from "../connections/types";
import type { createLogger } from "../../log";
import type { Route } from "./types";

export const NO_ROUTE_MESSAGE = "ไม่พบเส้นทางของข้อความนี้ — ข้อความยังอ่านได้ตามปกติ";

export interface RouteLogEntry {
  messageId: string;
  routeId: string;
  connectionId: string;
  upstreamModelId: string;
  dataRoute: DataRoute;
}
export type RouteLookup = ({ found: true } & Omit<RouteLogEntry, "messageId">) | { found: false; message: string };

const isComplete = (e: Partial<RouteLogEntry>): e is RouteLogEntry =>
  typeof e.messageId === "string" &&
  typeof e.routeId === "string" &&
  typeof e.connectionId === "string" &&
  typeof e.upstreamModelId === "string" &&
  DATA_ROUTES.includes(e.dataRoute as DataRoute);

/** Which route answered each message (FR-CONN-09). `entries()` is what gets saved; loading drops damaged rows. */
export function createRouteLog(saved: Partial<RouteLogEntry>[] = [], log?: ReturnType<typeof createLogger>) {
  const complete = saved.filter(isComplete);
  // CONN-020-E2: missing route data is an error in the log, never a blocked conversation.
  if (complete.length < saved.length) log?.error("route log rows dropped", { dropped: saved.length - complete.length });
  const byMessage = new Map(complete.map((e) => [e.messageId, e]));
  return {
    record(messageId: string, route: Route) {
      const { id: routeId, connectionId, upstreamModelId, dataRoute } = route;
      byMessage.set(messageId, { messageId, routeId, connectionId, upstreamModelId, dataRoute });
    },
    lookup(messageId: string): RouteLookup {
      const entry = byMessage.get(messageId);
      if (!entry) {
        log?.error("route not found for message", { messageId });
        return { found: false, message: NO_ROUTE_MESSAGE };
      }
      const { messageId: _id, ...route } = entry;
      return { found: true, ...route };
    },
    entries: (): RouteLogEntry[] => [...byMessage.values()],
  };
}
