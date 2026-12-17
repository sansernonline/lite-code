import { redact, registerSecret, setConnectionSecret } from "../../secrets";
import type { Invoke } from "../../secrets";
import type { createLogger } from "../../log";
import { dataRouteFor, isAllowedBaseUrl } from "./preset";
import { testConnection } from "./status";
import type { TestDeps } from "./status";
import type { Connection, ConnectionStatus, Dialect, Preset } from "./types";

export function connectionFromPreset(name: string, preset: Preset): Connection {
  return newConnection({
    name,
    dialect: preset.dialect,
    baseUrl: preset.baseUrl,
    presetId: preset.id,
    auth: preset.auth,
    discoveryPath: preset.discovery.path,
    dataRoute: dataRouteFor(preset.baseUrl, preset.defaultDataRoute),
  });
}

/** No preset: a plain OpenAI-style endpoint. Third party is the cautious default until the user sets the flag. */
export function connectionFromInput(name: string, dialect: Dialect, baseUrl: string): Connection {
  return newConnection({
    name,
    dialect,
    baseUrl,
    presetId: null,
    auth: { scheme: "bearer" },
    discoveryPath: "/models",
    dataRoute: "third_party",
  });
}

function newConnection(
  fields: Pick<Connection, "name" | "dialect" | "baseUrl" | "presetId" | "auth" | "discoveryPath" | "dataRoute">,
): Connection {
  const id = crypto.randomUUID();
  return {
    ...fields,
    id,
    credentialRef: fields.auth.scheme === "none" ? null : `conn/${id}/api-key`,
    status: "unreachable",
    statusDetail: null,
    secretHint: null,
    discoveredModelCount: 0,
  };
}

export function createConnectionStore() {
  const items: Connection[] = [];
  return {
    list: (): readonly Connection[] => items,
    get: (id: string) => items.find((c) => c.id === id),
    add: (connection: Connection) => void items.push(connection),
  };
}
export type ConnectionStore = ReturnType<typeof createConnectionStore>;

export interface AddInput {
  name: string;
  preset?: Preset;
  dialect?: Dialect;
  baseUrl?: string;
  secret?: string;
}
export interface AddDeps extends TestDeps {
  invoke: Invoke;
  log?: ReturnType<typeof createLogger>;
}
export type AddResult =
  { ok: true; connection: Connection } | { ok: false; status: ConnectionStatus | "invalid"; message: string };

const invalid = (message: string): AddResult => ({ ok: false, status: "invalid", message });

/** Test first, add after: a connection the endpoint refuses never reaches the list or the keychain. */
export async function addConnection(store: ConnectionStore, input: AddInput, deps: AddDeps): Promise<AddResult> {
  const name = input.name.trim();
  if (!name) return invalid("ใส่ชื่อการเชื่อมต่อก่อน");
  if (store.list().some((c) => c.name === name)) return invalid("ชื่อนี้ถูกใช้แล้ว — ตั้งชื่ออื่น");
  const connection = buildConnection(name, input);
  if (!connection)
    return invalid("ที่อยู่ปลายทางต้องขึ้นต้นด้วย https:// (หรือ http://localhost สำหรับโปรแกรมในเครื่อง)");

  const secret = input.secret?.trim();
  if (secret) registerSecret(secret);
  const { status, detail } = await testConnection(connection, secret, deps);
  connection.status = status;
  connection.statusDetail = detail && redact(detail);
  if (status === "bad_credentials" || status === "unreachable") {
    deps.log?.warn("connection test failed", { name, status, detail: connection.statusDetail });
    return { ok: false, status, message: detail ?? "" };
  }
  if (secret) connection.secretHint = (await setConnectionSecret(deps.invoke, connection.id, secret)).secretHint;
  store.add(connection);
  return { ok: true, connection };
}

/** The URL is checked here on every add or edit, preset or not: a preset was valid only for its own URL. */
function buildConnection(name: string, { preset, dialect, baseUrl }: AddInput): Connection | null {
  if (preset) return checked(connectionFromPreset(name, { ...preset, baseUrl: baseUrl ?? preset.baseUrl }));
  if (!dialect || !baseUrl) return null;
  return checked(connectionFromInput(name, dialect, baseUrl));
}

const checked = (connection: Connection) =>
  isAllowedBaseUrl(connection.baseUrl, connection.dataRoute) ? connection : null;
