import type { DataRoute } from "../connections/types";

export const CAPABILITIES = ["streaming", "toolCalling", "vision", "reasoning", "jsonSchema", "promptCache"] as const;
export type Capability = (typeof CAPABILITIES)[number];
export type CapState = "supported" | "unsupported" | "unknown";

/** Capabilities and prices live on the route, not the model: the same model can differ per route (FR-MDL-04). */
export interface Route {
  id: string;
  connectionId: string;
  logicalModelId: string;
  upstreamModelId: string;
  contextWindow: number | null;
  priceInMicros: number | null;
  priceOutMicros: number | null;
  speedTps: number | null;
  capabilities: Record<Capability, CapState>;
  dataRoute: DataRoute;
  enabled: boolean;
}

export interface ModelEntry {
  id: string;
  displayName: string;
  isUserMerged: boolean;
  routes: Route[];
}

export interface ImportItem {
  upstreamModelId: string;
  contextWindow?: number;
  priceInMicros?: number;
  priceOutMicros?: number;
}
