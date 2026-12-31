import type { ModelPlace } from "./place";
import type { ListedPrice, ModelPrice } from "./price";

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

/** How a provider's model list writes prices; only forms its own docs describe. */
export const PRICE_FORMATS = ["openrouter"] as const;
export type PriceFormat = (typeof PRICE_FORMATS)[number];

/** One provider config file (API-SPEC 5.5). A new OpenAI-style provider is a new file, not new code. */
export interface Preset {
  schemaVersion: 1;
  id: string;
  displayName: string;
  dialect: Dialect;
  baseUrl: string;
  auth: Auth;
  defaultDataRoute: DataRoute;
  discovery: { path: string; priceFormat?: PriceFormat };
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
  /** Tokens each listed model takes, where the list says it. */
  modelWindows?: Map<string, number>;
  /** Of each listed model, where the list says it in a form that is known. */
  listedPrices?: Map<string, ListedPrice>;
  /** Listed models whose price depends on more than tokens, such as the hour or a fee per request. */
  variablePrices?: Set<string>;
  /** Set by the user, by model; they win over the listed ones. */
  userPrices?: Map<string, ModelPrice>;
}

/** One outbound call. It names the connection and never carries a URL or a key. */
export interface ProviderRequest {
  connectionId: string;
  /** The running turn whose words it carries: the core finds the chat, and its local-only rule, by it. */
  turnId?: string;
  /** The chat whose words it carries when no turn runs. */
  conversationId?: string;
  /** Where the user was told that the model runs; the core refuses when that has changed. */
  place?: ModelPlace;
  /** Starts with a single "/", added to the stored base URL. */
  path: string;
  method: "GET" | "POST";
  /** Non-secret headers only. */
  headers: Record<string, string>;
  body?: string;
  signal?: AbortSignal;
}
export interface ProviderResponse {
  status: number;
  body: ReadableStream<Uint8Array> | null;
}
/**
 * Implemented by the Rust core, which owns the connection record. It must:
 *  - take the base URL, auth scheme, fixed headers (such as `anthropic-version`) and key from its own record
 *  - require `path` to start with a single "/" and check the final URL's origin equals the stored one
 *    and its normalised path stays under the stored base path ("/../admin" and "/%2e%2e/admin" leave it)
 *  - drop a caller's `Authorization`, `x-api-key`, `x-goog-api-key` and `Host` headers
 *  - refuse redirects (they would carry the key elsewhere) and enforce the local-only rules
 *  - put a total time limit on connection tests and model discovery
 */
export type ProviderClient = (request: ProviderRequest) => Promise<ProviderResponse>;
