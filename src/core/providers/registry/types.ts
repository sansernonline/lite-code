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
  /** The model's accepted ranges, when the registry knows them; else the dialect's (FR-MDL-13). */
  paramLimits?: ParamLimits;
}

export interface Range {
  min: number;
  max: number;
}
export interface ParamLimits {
  /** "fixed": the model accepts only its default, so the value is refused when set and left out when sent. */
  temperature?: Range | "fixed";
  topP?: Range | "fixed";
  maxOutputTokens?: Range;
  /** Marks a model known to accept a reasoning level; Google refuses the field on those that do not. */
  reasoningEffort?: "adjustable";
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
  /** Where this model runs, when that is not where its connection points. */
  dataRoute?: DataRoute;
}
