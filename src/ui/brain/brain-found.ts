/** Whether Mini Brain has a model, from the lists the connections gave. The core looks again at each turn. */
import type { BrainConfig } from "../../core/brain/brain";
import { isLocalPlace, type ListedModel } from "../../core/providers/connections/place";
import type { ConnectionsState } from "../connections/connections-store";

export type Found = "found" | "none" | "looking";

// The same ids as DEFAULT_MODELS in src-tauri/src/brain/pick.rs.
const DEFAULT_MODELS = ["ministral-3:3b", "mistralai/ministral-3-3b"];
export const isDefaultModel = (id: string) => DEFAULT_MODELS.includes(id.toLowerCase());

export function findModel(config: BrainConfig, { load, items, models }: ConnectionsState): Found {
  const { connectionId, model, unconfirmedConnections } = config;
  const isAsked = (id: string) => (connectionId ? id === connectionId : !unconfirmedConnections.includes(id));
  const asked = items.filter((c) => c.dataRoute === "on_device" && isAsked(c.id));
  const lists = asked.map((c) => models[c.id]);
  const isUsable = ({ id, place }: ListedModel) => isLocalPlace(place) && (model ? id === model : isDefaultModel(id));
  if (lists.some((list) => list?.status === "ready" && list.list.some(isUsable))) return "found";
  const isLooking = load === "loading" || lists.some((list) => !list || list.status === "loading");
  return isLooking ? "looking" : "none";
}
