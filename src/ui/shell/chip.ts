/** What the connection chip says (FR-CONN-03): the connection the chat would use, and its state. */
import { STATUS_LABEL } from "../../core/providers/connections/status";
import type { ConnectionsState } from "../connections/connections-store";

export type ChipTone = "ok" | "warn" | "none";
export type Chip = { name: string; status: string; tone?: ChipTone };

const NONE_STATUS = { loading: "กำลังอ่าน…", failed: "อ่านรายการไม่ได้", ready: "ยังไม่มี" };

export function chipOf(
  { load, items, models }: Pick<ConnectionsState, "load" | "items" | "models">,
  activeId?: string,
): Chip {
  const connection = items.find((c) => c.id === activeId) ?? items[0];
  if (!connection) {
    return { name: "การเชื่อมต่อ", status: NONE_STATUS[load], tone: load === "failed" ? "warn" : "none" };
  }
  const { name } = connection;
  const listing = models[connection.id]?.status;
  if (listing === "loading") return { name, status: "กำลังค้นหาโมเดล…", tone: "none" };
  const status = listing === "failed" ? "unreachable" : connection.status;
  return { name, status: STATUS_LABEL[status], tone: status === "ready" ? "ok" : "warn" };
}
