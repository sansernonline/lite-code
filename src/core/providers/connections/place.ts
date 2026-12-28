/** Where a listed model runs: a local connection can also offer models that its runtime sends to a server (D174). */
import type { createLogger } from "../../log";
import type { Invoke } from "../../secrets";
import type { Connection, DataRoute } from "./types";

/**
 * `runtime`: handed to LM Studio on this machine, which may pass it to another machine of the user's (D173).
 * `unknown`: the core could not confirm that it runs here, so it is treated as `elsewhere`.
 */
export type ModelPlace = "here" | "runtime" | "elsewhere" | "unknown";

export interface ListedModel {
  id: string;
  place: ModelPlace;
}

export const isLocalPlace = (place: ModelPlace) => place === "here" || place === "runtime";

export function modelRoute({ dataRoute }: Pick<Connection, "dataRoute">, place: ModelPlace): DataRoute {
  return dataRoute === "on_device" && !isLocalPlace(place) ? "third_party" : dataRoute;
}

/** In the order of `models`. Only the runtime of a local connection can tell, and only the core asks it. */
export async function askPlaces(
  invoke: Invoke,
  connection: Connection,
  models: string[],
  log: Pick<ReturnType<typeof createLogger>, "warn">,
): Promise<ModelPlace[]> {
  if (connection.dataRoute !== "on_device") return models.map(() => "elsewhere");
  try {
    return (await invoke("model_places", { connectionId: connection.id, models })) as ModelPlace[];
  } catch (error) {
    log.warn("model places not read", { name: connection.name, code: String(error) });
    return models.map(() => "unknown");
  }
}
