import type { Route } from "./types";

export interface SendContext {
  workspaceLocalOnly: boolean;
  folderLocalOnly: boolean;
}
export type RouteGate = { allowed: true } | { allowed: false; reason: string; alternatives: Route[] };

const WORKSPACE_REASON = "โหมดใช้เฉพาะโมเดลในเครื่องเปิดอยู่ — เลือกได้เฉพาะเส้นทางในเครื่อง";
const FOLDER_REASON = "โฟลเดอร์ที่แนบมีกฎให้ใช้เฉพาะโมเดลในเครื่อง — ส่งขึ้นคลาวด์ไม่ได้ ลองใช้เส้นทางในเครื่องแทน";

/** FR-CONN-07: pure check, so a blocked route never reaches the network. The core decides again on each request. */
export function gateRoute(
  route: Pick<Route, "dataRoute">,
  context: SendContext,
  allRoutes: readonly Route[],
): RouteGate {
  if (route.dataRoute === "on_device") return { allowed: true };
  if (!context.workspaceLocalOnly && !context.folderLocalOnly) return { allowed: true };
  return {
    allowed: false,
    reason: context.workspaceLocalOnly ? WORKSPACE_REASON : FOLDER_REASON,
    alternatives: allRoutes.filter((r) => r.dataRoute === "on_device" && r.enabled),
  };
}
