/** Whether a chat may go over to another model right now (FR-MDL-06, FR-CTX-01). */
import { STATUS_LABEL } from "../../providers/connections/status";
import type { Connection } from "../../providers/connections/types";

export interface Side {
  name: string;
  connection: Connection;
}

const isReady = ({ connection }: Side) => connection.status === "ready";

/**
 * Why the chat stays on `from`; `null` when it may go. `recheck` updates a connection's status, so a
 * problem that is over locks nothing out; except a quota, which a list of models says nothing about: it
 * clears with the next answer or the test on the connections page. With no working model to stay on,
 * the user may try any.
 */
export async function switchRefusal(
  from: Side | undefined,
  to: Side,
  recheck: (connection: Connection) => Promise<unknown>,
) {
  if (isReady(to)) return null;
  if (to.connection.status !== "quota_low") await recheck(to.connection);
  if (isReady(to) || !from || !isReady(from)) return null;
  const label = STATUS_LABEL[to.connection.status];
  return `สลับไป ${to.name} ไม่ได้ตอนนี้: ${label} — ยังใช้ ${from.name} ต่อได้ หรือเปิดหน้า “การเชื่อมต่อ (API key)” เพื่อแก้`;
}
