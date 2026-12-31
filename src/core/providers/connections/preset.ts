import { AUTH_SCHEMES, DATA_ROUTES, DIALECTS, PRICE_FORMATS } from "./types";
import type { DataRoute, Preset } from "./types";

export interface PresetFile {
  name: string;
  content: string;
}
export interface LoadedPresets {
  presets: Preset[];
  rejected: { name: string; reason: string }[];
}

const isRecord = (v: unknown): v is Record<string, unknown> => typeof v === "object" && v !== null && !Array.isArray(v);
const isOneOf = <T extends string>(list: readonly T[], v: unknown): v is T => list.includes(v as T);
const isText = (v: unknown): v is string => typeof v === "string" && v.trim() !== "";

/** Throws with the reason when a preset file is malformed; files are outside data, so every field is checked. */
export function parsePreset(raw: unknown): Preset {
  if (!isRecord(raw)) throw new Error("not an object");
  if (raw.schemaVersion !== 1) throw new Error("unsupported schemaVersion");
  if (!isText(raw.id) || !/^[a-z0-9_-]+$/.test(raw.id)) throw new Error("id must be lowercase letters, digits, - or _");
  if (!isText(raw.displayName)) throw new Error("displayName missing");
  if (!isOneOf(DIALECTS, raw.dialect)) throw new Error("unknown dialect");
  if (!isOneOf(DATA_ROUTES, raw.defaultDataRoute)) throw new Error("unknown defaultDataRoute");
  if (!isText(raw.baseUrl)) throw new Error("baseUrl missing");
  const defaultDataRoute = dataRouteFor(raw.baseUrl, raw.defaultDataRoute);
  if (!isAllowedBaseUrl(raw.baseUrl, defaultDataRoute)) throw new Error("baseUrl must be https:// or local http");
  const auth = raw.auth;
  if (!isRecord(auth) || !isOneOf(AUTH_SCHEMES, auth.scheme)) throw new Error("unknown auth.scheme");
  const discovery = raw.discovery;
  if (!isRecord(discovery) || !isText(discovery.path) || !discovery.path.startsWith("/"))
    throw new Error("discovery.path must start with /");
  const { path, priceFormat } = discovery;
  if (priceFormat !== undefined && !isOneOf(PRICE_FORMATS, priceFormat))
    throw new Error("unknown discovery.priceFormat");
  return {
    schemaVersion: 1,
    id: raw.id,
    displayName: raw.displayName,
    dialect: raw.dialect,
    baseUrl: raw.baseUrl,
    auth: { scheme: auth.scheme, headers: parseHeaders(auth.headers) },
    defaultDataRoute,
    discovery: { path, priceFormat },
    quirks: isRecord(raw.quirks) ? raw.quirks : {},
    privacyParams: raw.privacyParams ?? null,
    credit: raw.credit ?? null,
  };
}

// Credentials come only from the keychain via auth.scheme; a file must not smuggle one in as a fixed header.
const CREDENTIAL_HEADER = /authorization|api[-_]?key/i;

function parseHeaders(raw: unknown): Record<string, string> | undefined {
  if (raw === undefined) return undefined;
  if (!isRecord(raw) || !Object.values(raw).every((v) => typeof v === "string"))
    throw new Error("auth.headers must be strings");
  if (Object.keys(raw).some((name) => CREDENTIAL_HEADER.test(name)))
    throw new Error("auth.headers must not carry credentials");
  return raw as Record<string, string>;
}

const LOCAL_HOSTS = ["localhost", "127.0.0.1", "[::1]"];

function parseUrl(text: string): URL | null {
  try {
    return new URL(text);
  } catch {
    return null;
  }
}

/** on_device is a promise that data stays on this machine, so it holds only for a local host. */
export function dataRouteFor(baseUrl: string, wanted: DataRoute): DataRoute {
  const host = parseUrl(baseUrl)?.hostname ?? "";
  return wanted === "on_device" && !LOCAL_HOSTS.includes(host) ? "third_party" : wanted;
}

/** https with no user:pass@, or plain http only to this machine for an on_device route (DATA-DICTIONARY connections.base_url). */
export function isAllowedBaseUrl(text: string, dataRoute: DataRoute): boolean {
  const url = parseUrl(text);
  if (!url || url.username || url.password) return false;
  if (url.protocol === "https:") return true;
  return url.protocol === "http:" && dataRoute === "on_device" && LOCAL_HOSTS.includes(url.hostname);
}

/** A bad file is reported and skipped; it never stops the other files. Later files win on the same id, except `reservedIds`. */
export function loadPresets(files: PresetFile[], reservedIds: readonly string[] = []): LoadedPresets {
  const byId = new Map<string, Preset>();
  const rejected: LoadedPresets["rejected"] = [];
  for (const { name, content } of files) {
    try {
      const preset = parsePreset(JSON.parse(content));
      if (reservedIds.includes(preset.id)) throw new Error(`id "${preset.id}" belongs to a bundled preset`);
      byId.set(preset.id, preset);
    } catch (error) {
      rejected.push({ name, reason: (error as Error).message });
    }
  }
  return { presets: [...byId.values()], rejected };
}
