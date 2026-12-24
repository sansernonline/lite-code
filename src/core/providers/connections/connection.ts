import { redact, setConnectionSecret } from "../../secrets";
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

const DIALECT_DEFAULTS: Record<Dialect, Pick<Connection, "auth" | "discoveryPath">> = {
  openai_compat: { auth: { scheme: "bearer" }, discoveryPath: "/models" },
  anthropic: {
    auth: { scheme: "x-api-key", headers: { "anthropic-version": "2023-06-01" } },
    discoveryPath: "/v1/models",
  },
  google: { auth: { scheme: "x-goog-api-key" }, discoveryPath: "/v1beta/models" },
};

/** No preset: the dialect's usual auth and model list. Third party is the cautious default until the user sets the flag. */
export function connectionFromInput(name: string, dialect: Dialect, baseUrl: string): Connection {
  return newConnection({
    name,
    dialect,
    baseUrl,
    presetId: null,
    ...DIALECT_DEFAULTS[dialect],
    dataRoute: "third_party",
  });
}

const credentialRefOf = (id: string) => `conn/${id}/api-key`;

function newConnection(
  fields: Pick<Connection, "name" | "dialect" | "baseUrl" | "presetId" | "auth" | "discoveryPath" | "dataRoute">,
): Connection {
  const id = crypto.randomUUID();
  return {
    ...fields,
    id,
    credentialRef: fields.auth.scheme === "none" ? null : credentialRefOf(id),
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

/**
 * API-SPEC 4.3.3: the core creates the record, then takes the key, then the test runs through it. A refused test removes
 * the record (which deletes the key) and the connection never reaches the list.
 */
export async function addConnection(store: ConnectionStore, input: AddInput, deps: AddDeps): Promise<AddResult> {
  const name = input.name.trim();
  if (!name) return invalid("ใส่ชื่อการเชื่อมต่อก่อน");
  if (store.list().some((c) => c.name === name)) return invalid("ชื่อนี้ถูกใช้แล้ว — ตั้งชื่ออื่น");
  const draft = buildConnection(name, input);
  if (!draft) return invalid("ที่อยู่ปลายทางต้องขึ้นต้นด้วย https:// (หรือ http://localhost สำหรับโปรแกรมในเครื่อง)");

  const connection = await createRecord(draft, deps.invoke);
  const remove = () =>
    deps
      .invoke("connection_remove", { connectionId: connection.id })
      // Must not hide why the connection was being removed.
      .catch(() => deps.log?.warn("could not remove the refused connection", { name }));
  const { status, detail } = await storeKeyAndTest(connection, input.secret?.trim(), deps).catch(async (error) => {
    await remove();
    throw error;
  });
  connection.status = status;
  connection.statusDetail = detail && redact(detail);
  if (status === "bad_credentials" || status === "unreachable") {
    deps.log?.warn("connection test failed", { name, status, detail: connection.statusDetail });
    await remove();
    return { ok: false, status, message: detail ?? "" };
  }
  store.add(connection);
  return { ok: true, connection };
}

/** The core issues the id; everything keyed by it follows. */
async function createRecord(draft: Connection, invoke: Invoke): Promise<Connection> {
  const { name, dialect, baseUrl, presetId } = draft;
  const added = await invoke("connection_add", { name, dialect, baseUrl, presetId });
  const { id } = (added as { connection: { id: string } }).connection;
  return { ...draft, id, credentialRef: draft.credentialRef && credentialRefOf(id) };
}

async function storeKeyAndTest(connection: Connection, secret: string | undefined, deps: AddDeps) {
  if (secret) connection.secretHint = (await setConnectionSecret(deps.invoke, connection.id, secret)).secretHint;
  return testConnection(connection, deps);
}

/** The URL is checked here on every add or edit, preset or not: a preset was valid only for its own URL. */
function buildConnection(name: string, { preset, dialect, baseUrl }: AddInput): Connection | null {
  if (preset) return checked(connectionFromPreset(name, { ...preset, baseUrl: baseUrl ?? preset.baseUrl }));
  if (!dialect || !baseUrl) return null;
  return checked(connectionFromInput(name, dialect, baseUrl));
}

const checked = (connection: Connection) =>
  isAllowedBaseUrl(connection.baseUrl, connection.dataRoute) ? connection : null;
