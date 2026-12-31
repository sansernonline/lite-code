/** What a model of a connection costs, and who says so (FR-MDL-03). An unknown price is never 0. */
import { modelRoute, type ModelPlace } from "./place";
import type { Connection } from "./types";

/** Micro US dollars per million tokens, both or neither. */
export interface ModelPrice {
  inMicros: number;
  outMicros: number;
}
export interface ListedPrice extends ModelPrice {
  /** A request of this many tokens or more costs more than the price says. */
  dearerFromTokens?: number;
}
export type PriceSource = "on_device" | "user" | "provider" | "varies" | "unknown";

const MICROS = 1_000_000;
/** 10,000 US dollars per million tokens; the core keeps nothing above it either. */
export const MAX_PRICE_MICROS = 10_000 * MICROS;
const DECIMAL = /^(\d+(\.\d*)?|\.\d+)(e[+-]?\d+)?$/i;

export const isAmount = (value: unknown): value is string => typeof value === "string" && DECIMAL.test(value);

/** `usdPerUnit`: US dollars per million tokens that 1 in `text` stands for. `null`: not a price. */
export function priceMicros(text: unknown, usdPerUnit: number): number | null {
  if (!isAmount(text)) return null;
  const micros = Math.round(Number(text) * usdPerUnit * MICROS);
  // By its digits: `Number` makes 0 of 1e-400.
  const isLost = micros === 0 && /[1-9]/.test(text.split(/e/i)[0]);
  return isLost || micros > MAX_PRICE_MICROS ? null : micros;
}

export function priceOf(
  connection: Connection,
  model: string,
  place: ModelPlace,
): { price: ListedPrice | null; source: PriceSource } {
  if (modelRoute(connection, place) === "on_device")
    return { price: { inMicros: 0, outMicros: 0 }, source: "on_device" };
  const own = connection.userPrices?.get(model);
  if (own) return { price: own, source: "user" };
  const listed = connection.listedPrices?.get(model);
  if (listed) return { price: listed, source: "provider" };
  return { price: null, source: connection.variablePrices?.has(model) ? "varies" : "unknown" };
}
