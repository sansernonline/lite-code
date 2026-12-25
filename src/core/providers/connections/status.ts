import { classifyStatus } from "./classify";
import { callProvider, LOOKUP_TIMEOUT_MS, readText } from "./request";
import type { Connection, ConnectionStatus, ProviderClient } from "./types";

export const LOW_QUOTA_FRACTION = 0.15;

export const STATUS_LABEL: Record<ConnectionStatus, string> = {
  ready: "พร้อมใช้งาน",
  bad_credentials: "ข้อมูลรับรองไม่ถูกต้อง",
  quota_low: "โควตาใกล้หมด",
  unreachable: "เชื่อมต่อไม่ได้",
};

export const FAILURE_MESSAGE = {
  bad_credentials: "เชื่อมต่อไม่สำเร็จ: ปลายทางไม่ยอมรับกุญแจนี้ — ตรวจว่าคัดลอกกุญแจครบ แล้วลองใหม่",
  unreachable: "เชื่อมต่อปลายทางไม่ได้ — ตรวจที่อยู่ปลายทางและอินเทอร์เน็ต หรือเปิดโปรแกรมในเครื่องก่อน",
} as const;

export interface TestDeps {
  client: ProviderClient;
  /** Fraction (0..1) of quota left; the quota module owns where it comes from (FR-QUOTA). */
  quotaRemaining?: (connection: Connection) => Promise<number>;
  timeoutMs?: number;
  /** The user's cancel. */
  signal?: AbortSignal;
}

const MAX_ERROR_BYTES = 16_384;

/** Asks the discovery endpoint: it needs a valid key on every provider, so it doubles as the health check. */
export async function testConnection(
  connection: Connection,
  { client, quotaRemaining, timeoutMs = LOOKUP_TIMEOUT_MS, signal }: TestDeps,
): Promise<{ status: ConnectionStatus; detail: string | null }> {
  const unreachable = { status: "unreachable", detail: FAILURE_MESSAGE.unreachable } as const;
  const timeout = AbortSignal.timeout(timeoutMs);
  const call = { path: connection.discoveryPath, signal: signal ? AbortSignal.any([signal, timeout]) : timeout };
  const response = await callProvider(client, connection, call).catch(() => null);
  if (!response) return unreachable;
  if (response.status < 200 || response.status >= 300) {
    const errorClass = classifyStatus(response.status, await readText(response, MAX_ERROR_BYTES));
    if (errorClass === "auth") return { status: "bad_credentials", detail: FAILURE_MESSAGE.bad_credentials };
    return errorClass === "quota_exhausted" ? { status: "quota_low", detail: null } : unreachable;
  }
  await response.body?.cancel().catch(() => {});
  const left = quotaRemaining ? await quotaRemaining(connection) : 1;
  return { status: left < LOW_QUOTA_FRACTION ? "quota_low" : "ready", detail: null };
}
