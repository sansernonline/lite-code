/** Whether a model can be used right now, from a direct check or from what the last call met (FR-MDL-15). */
import { STATUS_LABEL, testConnection } from "../connections/status";
import type { Connection, ConnectionStatus, ProviderClient } from "../connections/types";
import type { ErrorClass, StreamEvent } from "./events";

export const MODEL_STATUS_LABEL: Record<ConnectionStatus, string> = {
  ...STATUS_LABEL,
  bad_credentials: "กุญแจไม่ถูกต้อง",
};

const STATUS_AFTER: Partial<Record<ErrorClass, ConnectionStatus>> = {
  auth: "bad_credentials",
  quota_exhausted: "quota_low",
  unreachable: "unreachable",
};

/** Feed it every event of a call. Errors about the request itself leave the status alone. */
export function recordOutcome(connection: Connection, event: StreamEvent): void {
  if (event.type === "done") connection.status = "ready";
  if (event.type === "error") connection.status = STATUS_AFTER[event.errorClass] ?? connection.status;
}

/** Asks the endpoint once; a refused key is an answer, not something to retry. */
export async function checkReadiness(connection: Connection, client: ProviderClient) {
  const { status } = await testConnection(connection, { client });
  connection.status = status;
  return status;
}

const isUnusable = ({ status }: Connection) => status === "bad_credentials" || status === "unreachable";

export function selectRefusal(connection: Connection): string | null {
  if (!isUnusable(connection)) return null;
  const label = MODEL_STATUS_LABEL[connection.status];
  return `เลือกโมเดลนี้ไม่ได้ตอนนี้: ${label} — ไปที่การเชื่อมต่อเพื่อแก้ หรือเลือกเส้นทางอื่นของโมเดลเดียวกัน`;
}

interface ModelChoice {
  name: string;
  connection: Connection;
}

/** A refused switch hands back the very same conversation (FR-MDL-02). */
export function switchModel<T extends { model: ModelChoice }>(conversation: T, next: ModelChoice) {
  if (!isUnusable(next.connection)) return { conversation: { ...conversation, model: next }, refusal: null };
  const label = MODEL_STATUS_LABEL[next.connection.status];
  const refusal = `สลับไป ${next.name} ไม่ได้ตอนนี้: ${label} — ยังใช้ ${conversation.model.name} ต่อได้ หรือเปิดหน้า “การเชื่อมต่อ (API key)” เพื่อแก้`;
  return { conversation, refusal };
}
