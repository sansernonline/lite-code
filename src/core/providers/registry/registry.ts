import type { Connection } from "../connections/types";
import type { NameMap } from "./name-map";
import { CAPABILITIES } from "./types";
import type { CapState, Capability, ImportItem, ModelEntry, Route } from "./types";

const unknownCapabilities = () =>
  Object.fromEntries(CAPABILITIES.map((c) => [c, "unknown"])) as Record<Capability, CapState>;

interface LogicalModel {
  id: string;
  displayName: string;
  isUserMerged: boolean;
}

export function createRegistry(nameMap: NameMap) {
  const models: LogicalModel[] = [];
  const routes: Route[] = [];

  const modelNamed = (displayName: string, isUserMerged = false) => {
    let model = models.find((m) => m.displayName === displayName);
    if (!model) models.push((model = { id: crypto.randomUUID(), displayName, isUserMerged }));
    return model;
  };
  const routeById = (id: string) => {
    const route = routes.find((r) => r.id === id);
    if (!route) throw new Error(`unknown route ${id}`);
    return route;
  };

  return {
    /** Adds only the chosen models; ones already imported for this connection are skipped. */
    importModels(connection: Connection, items: ImportItem[]): Route[] {
      const added: Route[] = [];
      for (const item of items) {
        if (routes.some((r) => r.connectionId === connection.id && r.upstreamModelId === item.upstreamModelId))
          continue;
        const model = modelNamed(nameMap.resolve(item.upstreamModelId));
        const route: Route = {
          id: crypto.randomUUID(),
          connectionId: connection.id,
          logicalModelId: model.id,
          upstreamModelId: item.upstreamModelId,
          contextWindow: item.contextWindow ?? null,
          priceInMicros: item.priceInMicros ?? null,
          priceOutMicros: item.priceOutMicros ?? null,
          speedTps: null,
          capabilities: unknownCapabilities(),
          dataRoute: item.dataRoute ?? connection.dataRoute,
          enabled: true,
        };
        routes.push(route);
        added.push(route);
      }
      return added;
    },
    models(): ModelEntry[] {
      return models
        .map((m) => ({ ...m, routes: routes.filter((r) => r.logicalModelId === m.id) }))
        .filter((m) => m.routes.length > 0);
    },
    routes: (): readonly Route[] => routes,
    route: (id: string) => routes.find((r) => r.id === id),
    setCapabilities(routeId: string, patch: Partial<Record<Capability, CapState>>) {
      Object.assign(routeById(routeId).capabilities, patch);
    },
    /** FR-CONN-05: the user pulls a wrongly merged route out into its own model; the route itself is unchanged. */
    splitRoute(routeId: string, newName: string): ModelEntry {
      const route = routeById(routeId);
      const model = modelNamed(newName, true);
      route.logicalModelId = model.id;
      nameMap.addUser(route.upstreamModelId, newName);
      return { ...model, routes: [route] };
    },
    mergeRoute(routeId: string, targetModelId: string) {
      const target = models.find((m) => m.id === targetModelId);
      if (!target) throw new Error(`unknown model ${targetModelId}`);
      const route = routeById(routeId);
      route.logicalModelId = target.id;
      nameMap.addUser(route.upstreamModelId, target.displayName);
      target.isUserMerged = true;
    },
  };
}
export type Registry = ReturnType<typeof createRegistry>;
