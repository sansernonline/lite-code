/** The models the chat can pick: what each connection listed, through the registry. */
import { bundledPresets } from "../providers/connections/bundled";
import type { Connection } from "../providers/connections/types";
import { bundledNameMap } from "../providers/registry/bundled";
import { createRegistry } from "../providers/registry/registry";
import type { ChatRoute } from "./turn";

export interface ModelChoice {
  /** The same across restarts, so the choice can be remembered. */
  id: string;
  label: string;
  route: ChatRoute;
}

// What a usage record and a stored answer take.
const MAX_LABEL_CHARS = 200;

export function modelChoices(connections: readonly Connection[], modelIds: Record<string, string[]>): ModelChoice[] {
  const registry = createRegistry(bundledNameMap());
  const presets = bundledPresets();
  return connections.flatMap((connection) => {
    const quirks = presets.find((p) => p.id === connection.presetId)?.quirks ?? {};
    const items = (modelIds[connection.id] ?? []).map((upstreamModelId) => ({ upstreamModelId }));
    // A model on this machine costs nothing, whatever a price list would say.
    const price = (known: number | null) => (connection.dataRoute === "on_device" ? 0 : known);
    return registry.importModels(connection, items).map((route) => {
      const { displayName } = registry.models().find((m) => m.id === route.logicalModelId)!;
      const modelLabel = [...displayName].slice(0, MAX_LABEL_CHARS).join("");
      return {
        id: `${connection.id}\n${route.upstreamModelId}`,
        label: connections.length > 1 ? `${modelLabel} · ${connection.name}` : modelLabel,
        route: {
          connection,
          model: route.upstreamModelId,
          modelLabel,
          routeId: route.id,
          quirks,
          priceInMicros: price(route.priceInMicros),
          priceOutMicros: price(route.priceOutMicros),
        },
      };
    });
  });
}
