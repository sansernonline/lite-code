export const DIALECTS = ["anthropic", "google", "openai_compat"] as const;
export type Dialect = (typeof DIALECTS)[number];

export const DATA_ROUTES = ["direct", "third_party", "on_device"] as const;
export type DataRoute = (typeof DATA_ROUTES)[number];

export const CONNECTION_STATUSES = ["ready", "bad_credentials", "quota_low", "unreachable"] as const;
export type ConnectionStatus = (typeof CONNECTION_STATUSES)[number];

export const AUTH_SCHEMES = ["bearer", "x-api-key", "x-goog-api-key", "none"] as const;
export type AuthScheme = (typeof AUTH_SCHEMES)[number];

export interface Auth {
  scheme: AuthScheme;
  headers?: Record<string, string>;
}

/** One provider config file (API-SPEC 5.5). A new OpenAI-style provider is a new file, not new code. */
export interface Preset {
  schemaVersion: 1;
  id: string;
  displayName: string;
  dialect: Dialect;
  baseUrl: string;
  auth: Auth;
  defaultDataRoute: DataRoute;
  discovery: { path: string };
  quirks: Record<string, unknown>;
  privacyParams: unknown;
  credit: unknown;
}

/** No secret in here: the key lives in the keychain, only its reference is kept (NFR-SEC-01). */
export interface Connection {
  id: string;
  name: string;
  dialect: Dialect;
  baseUrl: string;
  presetId: string | null;
  auth: Auth;
  discoveryPath: string;
  dataRoute: DataRoute;
  credentialRef: string | null;
  status: ConnectionStatus;
  statusDetail: string | null;
  /** Last 4 characters only, as `connection_set_secret` returns it (API-SPEC secretHint). */
  secretHint: string | null;
  discoveredModelCount: number;
}

export type FetchLike = (url: string, init?: { headers?: Record<string, string> }) => Promise<FetchResponse>;
export interface FetchResponse {
  status: number;
  json(): Promise<unknown>;
}
