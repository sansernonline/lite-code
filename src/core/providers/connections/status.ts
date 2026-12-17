import type { AuthScheme, Connection, ConnectionStatus, FetchLike } from "./types";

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
  fetch: FetchLike;
  /** Fraction (0..1) of quota left; the quota module owns where it comes from (FR-QUOTA). */
  quotaRemaining?: (connection: Connection) => Promise<number>;
}

export function authHeaders(connection: Connection, secret: string | undefined): Record<string, string> {
  const { scheme, headers } = connection.auth;
  const key = secret ?? "";
  const byScheme: Record<AuthScheme, Record<string, string>> = {
    bearer: { Authorization: `Bearer ${key}` },
    "x-api-key": { "x-api-key": key },
    "x-goog-api-key": { "x-goog-api-key": key },
    none: {},
  };
  return { ...headers, ...(secret === undefined ? {} : byScheme[scheme]) };
}

/** Asks the discovery endpoint: it needs a valid key on every provider, so it doubles as the health check. */
export async function testConnection(
  connection: Connection,
  secret: string | undefined,
  { fetch, quotaRemaining }: TestDeps,
): Promise<{ status: ConnectionStatus; detail: string | null }> {
  const response = await fetch(connection.baseUrl + connection.discoveryPath, {
    headers: authHeaders(connection, secret),
  }).catch(() => null);
  if (!response) return { status: "unreachable", detail: FAILURE_MESSAGE.unreachable };
  if (response.status === 401 || response.status === 403) {
    return { status: "bad_credentials", detail: FAILURE_MESSAGE.bad_credentials };
  }
  if (response.status === 402) return { status: "quota_low", detail: null };
  if (response.status < 200 || response.status >= 300) {
    return { status: "unreachable", detail: FAILURE_MESSAGE.unreachable };
  }
  const left = quotaRemaining ? await quotaRemaining(connection) : 1;
  return { status: left < LOW_QUOTA_FRACTION ? "quota_low" : "ready", detail: null };
}
