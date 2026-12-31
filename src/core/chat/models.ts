/** The models the chat can pick: what each connection listed, through the registry. */
import { bundledPresets } from "../providers/connections/bundled";
import { modelRoute, type ListedModel } from "../providers/connections/place";
import { priceOf } from "../providers/connections/price";
import type { Connection } from "../providers/connections/types";
import { placeLabel } from "../providers/connections/view";
import { bundledNameMap } from "../providers/registry/bundled";
import { createRegistry } from "../providers/registry/registry";
import type { ChatRoute } from "./turn";

export interface ModelChoice {
  /** The same across restarts, so the choice can be remembered. */
  id: string;
  label: string;
  /** Where the model runs, in the user's words. */
  placeLabel: string;
  route: ChatRoute;
}

// What a usage record and a stored answer take.
const MAX_LABEL_CHARS = 200;

export function modelChoices(connections: readonly Connection[], listed: Record<string, ListedModel[]>): ModelChoice[] {
  const registry = createRegistry(bundledNameMap());
  const presets = bundledPresets();
  return connections.flatMap((connection) => {
    const quirks = presets.find((p) => p.id === connection.presetId)?.quirks ?? {};
    const places = new Map((listed[connection.id] ?? []).map(({ id, place }) => [id, place]));
    const items = [...places].map(([upstreamModelId, place]) => {
      const { price } = priceOf(connection, upstreamModelId, place);
      return {
        upstreamModelId,
        dataRoute: modelRoute(connection, place),
        priceInMicros: price?.inMicros,
        priceOutMicros: price?.outMicros,
      };
    });
    return registry.importModels(connection, items).map((route) => {
      const place = places.get(route.upstreamModelId)!;
      const { displayName } = registry.models().find((m) => m.id === route.logicalModelId)!;
      const modelLabel = [...displayName].slice(0, MAX_LABEL_CHARS).join("");
      return {
        id: `${connection.id}\n${route.upstreamModelId}`,
        // The account is always named, so the user sees whose route it is (FR-EASE-03).
        label: `${modelLabel} · ${connection.name}`,
        placeLabel: placeLabel(connection, place),
        route: {
          connection,
          model: route.upstreamModelId,
          modelLabel,
          routeId: route.id,
          dataRoute: route.dataRoute,
          canSeeImages: route.capabilities.vision !== "unsupported",
          place,
          quirks,
          contextWindow: connection.modelWindows?.get(route.upstreamModelId) ?? null,
          priceInMicros: route.priceInMicros,
          priceOutMicros: route.priceOutMicros,
        },
      };
    });
  });
}
