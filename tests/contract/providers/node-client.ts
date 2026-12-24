// Stands in for the Rust core in tests: it owns the connection records and the keys, so the code under test never does.
import { bundledPresets } from "../../../src/core/providers/connections/bundled";
import { connectionFromInput } from "../../../src/core/providers/connections/connection";
import type {
  Auth,
  AuthScheme,
  Connection,
  Dialect,
  ProviderClient,
} from "../../../src/core/providers/connections/types";
import type { Invoke } from "../../../src/core/secrets";

export const KEY = "test-key-0123456789";

interface ConnectionRecord {
  baseUrl: string;
  auth: Auth;
  key?: string;
}
export const records = new Map<string, ConnectionRecord>();

export function remember<T extends Pick<Connection, "id" | "baseUrl" | "auth">>(connection: T, key?: string): T {
  records.set(connection.id, { baseUrl: connection.baseUrl, auth: connection.auth, key: key ?? KEY });
  return connection;
}

const keyHeader: Record<AuthScheme, (key: string) => Record<string, string>> = {
  bearer: (key) => ({ authorization: `Bearer ${key}` }),
  "x-api-key": (key) => ({ "x-api-key": key }),
  "x-goog-api-key": (key) => ({ "x-goog-api-key": key }),
  none: () => ({}),
};
const FORBIDDEN_HEADERS = ["authorization", "x-api-key", "x-goog-api-key", "host"];

export function nodeClient(): ProviderClient {
  return async ({ connectionId, path, method, headers, body, signal }) => {
    const record = records.get(connectionId);
    if (!record) throw new Error("unknown connection");
    if (!path.startsWith("/") || path.startsWith("//")) throw new Error("path must start with one /");
    const url = new URL(record.baseUrl + path);
    if (url.origin !== new URL(record.baseUrl).origin) throw new Error("path leaves the connection's origin");
    const own = Object.entries(headers).filter(([name]) => !FORBIDDEN_HEADERS.includes(name.toLowerCase()));
    const auth = record.key ? keyHeader[record.auth.scheme](record.key) : {};
    const response = await fetch(url, {
      method,
      headers: { ...Object.fromEntries(own), ...record.auth.headers, ...auth },
      body,
      signal,
      // A redirect would carry the key to another host.
      redirect: "error",
    });
    return { status: response.status, body: response.body };
  };
}

/** The connection commands of API-SPEC 4.2.5. `reach` points a stored https address at a mock. */
export function fakeCore(reach: (baseUrl: string) => string = (baseUrl) => baseUrl): Invoke {
  return async (command, args) => {
    const { connectionId, name, dialect, baseUrl, presetId, secret } = args as Record<string, string>;
    if (command === "connection_add") {
      const preset = bundledPresets().find((p) => p.id === presetId);
      const { auth } = preset ?? connectionFromInput(name, dialect as Dialect, baseUrl);
      const id = crypto.randomUUID();
      records.set(id, { baseUrl: reach(baseUrl), auth });
      return { connection: { id } };
    }
    if (command === "connection_remove") return void records.delete(connectionId);
    if (command === "connection_confirm") return;
    records.get(connectionId)!.key = secret;
    return { hasSecret: true, secretHint: "6789" };
  };
}
