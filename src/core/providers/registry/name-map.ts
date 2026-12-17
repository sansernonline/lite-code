export interface NameMapEntry {
  pattern: string;
  canonicalName: string;
}

const globToRegExp = (glob: string) =>
  new RegExp(`^${glob.replace(/[.+?^${}()|[\]\\]/g, "\\$&").replaceAll("*", ".*")}$`, "i");

/** Validates the system name map (a shipped JSON file) at load time. */
export function parseNameMap(raw: unknown): NameMapEntry[] {
  if (!Array.isArray(raw)) throw new Error("name map must be an array");
  return raw.map((e) => {
    if (typeof e?.pattern !== "string" || typeof e?.canonicalName !== "string" || !e.pattern || !e.canonicalName) {
      throw new Error("name map entry needs pattern and canonicalName");
    }
    return { pattern: e.pattern, canonicalName: e.canonicalName };
  });
}

/** Upstream id → logical name. A user entry beats a system entry (DATA-DICTIONARY model_name_map). */
export function createNameMap(system: NameMapEntry[]) {
  const user: NameMapEntry[] = [];
  const find = (entries: NameMapEntry[], id: string) => entries.find((e) => globToRegExp(e.pattern).test(id));
  return {
    resolve: (upstreamModelId: string) =>
      (find(user, upstreamModelId) ?? find(system, upstreamModelId))?.canonicalName ?? upstreamModelId,
    addUser: (pattern: string, canonicalName: string) => void user.unshift({ pattern, canonicalName }),
  };
}
export type NameMap = ReturnType<typeof createNameMap>;
