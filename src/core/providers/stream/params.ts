/** Inference params per conversation, checked against the model's range before they are kept (FR-MDL-13). */
import type { InferenceParams } from "../../schema/content";
import type { Dialect } from "../connections/types";
import type { ParamLimits, Route } from "../registry/types";

export type Limits = ParamLimits & Required<Pick<ParamLimits, "temperature" | "topP" | "maxOutputTokens">>;

const TOP_P = { min: 0, max: 1 };
const MAX_OUTPUT = { min: 1, max: 1_000_000 };
// Used when the registry has no range for the model; not checked against current provider documents.
const DIALECT_LIMITS: Record<Dialect, Limits> = {
  openai_compat: { temperature: { min: 0, max: 2 }, topP: TOP_P, maxOutputTokens: MAX_OUTPUT },
  anthropic: { temperature: { min: 0, max: 1 }, topP: TOP_P, maxOutputTokens: MAX_OUTPUT },
  google: { temperature: { min: 0, max: 2 }, topP: TOP_P, maxOutputTokens: MAX_OUTPUT },
};

export const limitsFor = (dialect: Dialect, route?: Pick<Route, "paramLimits">): Limits => ({
  ...DIALECT_LIMITS[dialect],
  ...route?.paramLimits,
});

/** To be backed by `conversations.params_json`. */
export interface ParamsStore {
  load(conversationId: string): string | undefined;
  save(conversationId: string, paramsJson: string): void;
}

export function createMemoryParamsStore(): ParamsStore {
  const saved = new Map<string, string>();
  return { load: (id) => saved.get(id), save: (id, json) => void saved.set(id, json) };
}

function rangeError(patch: InferenceParams, limits: Limits): string | null {
  for (const name of ["temperature", "topP", "maxOutputTokens"] as const) {
    const value = patch[name];
    if (value === undefined) continue;
    const range = limits[name];
    if (range === "fixed") return `โมเดลนี้ปรับ ${name} ไม่ได้ (ใช้ได้เฉพาะค่าตั้งต้น) — ใช้ค่าล่าสุดที่ถูกต้องให้แล้ว`;
    const { min, max } = range;
    const isWhole = name !== "maxOutputTokens" || Number.isInteger(value);
    if (!(value >= min && value <= max && isWhole))
      return `ค่านี้อยู่นอกช่วงที่โมเดลรับได้ (${min}–${max}) — ใช้ค่าล่าสุดที่ถูกต้องให้แล้ว`;
  }
  return null;
}

export function createThreadParams(store: ParamsStore) {
  const get = (conversationId: string): InferenceParams => JSON.parse(store.load(conversationId) ?? "{}");
  return {
    get,
    set(conversationId: string, patch: InferenceParams, limits: Limits) {
      const message = rangeError(patch, limits);
      if (message) return { isSaved: false, params: get(conversationId), message };
      const params = { ...get(conversationId), ...patch };
      store.save(conversationId, JSON.stringify(params));
      return { isSaved: true, params };
    },
  };
}
