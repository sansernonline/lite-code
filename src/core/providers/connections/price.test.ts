import { describe, expect, it } from "vitest";
import { bundledPresets } from "./bundled";
import { connectionFromInput, connectionFromPreset } from "./connection";
import { discoverModels } from "./discovery";
import realModels from "./fixtures/openrouter-models.json";
import { MAX_PRICE_MICROS, priceMicros, priceOf } from "./price";
import { stubClient } from "./test-helpers";
import type { Connection } from "./types";

const preset = (id: string) => bundledPresets().find((p) => p.id === id)!;
const openRouter = () => connectionFromPreset("OR", preset("openrouter"));

async function read(connection: Connection, models: object[]) {
  const { client } = stubClient(() => ({ status: 200, body: { data: models } }));
  return discoverModels(connection, client);
}
const priced = (id: string, prompt: unknown, completion: unknown) => ({ id, pricing: { prompt, completion } });

describe("FR-MDL-03_a_price_as_text_becomes_whole_micro_dollars_per_million_tokens", () => {
  it.each([
    ["0.0000015", 1_500_000],
    ["0.0000001", 100_000],
    ["0.00000033", 330_000],
    ["0.000000000001", 1],
    ["1.5e-6", 1_500_000],
    ["0", 0],
    ["0.01", MAX_PRICE_MICROS],
  ])("reads %s US dollars per token as %i", (text, micros) => {
    expect(priceMicros(text, 1_000_000)).toBe(micros);
  });

  it.each([
    "-1",
    "-0.0000015",
    "",
    " ",
    "abc",
    "0x10",
    "1,5",
    "NaN",
    "Infinity",
    "1e999",
    "0.0100001",
    0.0000015,
    null,
  ])("takes %s for no price", (text) => {
    expect(priceMicros(text, 1_000_000)).toBeNull();
  });

  it.each(["0.0000000000001", "1e-400"])("does not call %s free, only too small to keep", (text) => {
    expect(priceMicros(text, 1_000_000)).toBeNull();
  });
});

describe("FR-MDL-03_a_price_the_provider_lists", () => {
  it("is read from OpenRouter's list, a free model at 0", async () => {
    const connection = openRouter();

    await read(connection, [priced("a/paid", "0.0000015", "0.0000075"), priced("a/free", "0", "0")]);

    expect(priceOf(connection, "a/paid", "elsewhere")).toEqual({
      source: "provider",
      price: { inMicros: 1_500_000, outMicros: 7_500_000 },
    });
    expect(priceOf(connection, "a/free", "elsewhere")).toEqual({
      source: "provider",
      price: { inMicros: 0, outMicros: 0 },
    });
  });

  it.each([
    ["no fixed price", { prompt: "-1", completion: "-1" }],
    ["one side unknown", { prompt: "0.0000015", completion: "-1" }],
    ["malformed", { prompt: "cheap", completion: {} }],
    ["infinite", { prompt: "Infinity", completion: "1e999" }],
    ["huge", { prompt: "5", completion: "5" }],
    ["not an object", "free"],
    ["missing", undefined],
    ["null", null],
  ])("is unknown when %s, and the model stays listed", async (_, pricing) => {
    const connection = openRouter();

    const ids = await read(connection, [{ id: "odd", pricing }, priced("good", "0.000001", "0.000002")]);

    expect(ids).toEqual(["odd", "good"]);
    expect(priceOf(connection, "odd", "elsewhere")).toEqual({ source: "unknown", price: null });
    expect(priceOf(connection, "good", "elsewhere").price).toEqual({ inMicros: 1_000_000, outMicros: 2_000_000 });
  });

  it.each([
    ["another provider", () => connectionFromPreset("OA", preset("openai"))],
    ["an address of the user's own", () => connectionFromInput("own", "openai_compat", "https://gw.example.com/v1")],
    [
      "OpenRouter's settings pointed at another address",
      () => connectionFromPreset("OR", { ...preset("openrouter"), baseUrl: "https://gw.example.com/v1" }),
    ],
  ])("is not read from the look-alike field of %s", async (_, make) => {
    const connection = make();

    await read(connection, [priced("m", "0.0000015", "0.0000075")]);

    expect(priceOf(connection, "m", "elsewhere")).toEqual({ source: "unknown", price: null });
  });
});

describe("FR-MDL-03_what_the_real_list_of_2026-12-31_charges_beside_the_token_price", () => {
  it.each([
    ["mistralai/mistral-5-flash", { inMicros: 84_000, outMicros: 240_000 }],
    ["prime-intellect/intellect-4:free", { inMicros: 0, outMicros: 0 }],
    ["openai/gpt-6.2-cyber", { inMicros: 40_000_000, outMicros: 200_000_000, dearerFromTokens: 272_000 }],
    ["qwen/qwen3.7-flash", { inMicros: 30_000, outMicros: 130_000, dearerFromTokens: 32_000 }],
    // A fee per request.
    ["google/lyria-4", null],
    // Another price at some hours.
    ["deepseek/deepseek-v4.1-flash-1214", null],
    ["minimax/minimax-m3.1-flash", null],
    // No fixed price.
    ["openrouter/auto", null],
  ])("%s", async (id, price) => {
    const connection = openRouter();

    await read(connection, realModels);

    expect(priceOf(connection, id, "elsewhere").price).toEqual(price);
  });

  const base = { prompt: "0.000001", completion: "0.000002" };
  const dearer = { prompt: "0.000002", completion: "0.000004" };
  const known = { inMicros: 1_000_000, outMicros: 2_000_000 };
  it.each([
    ["the same price at some hours", { overrides: [{ utc_start: 0, utc_end: 100, ...base }] }, known],
    ["only another fee changed when long", { overrides: [{ min_prompt_tokens: 9, audio: "0.1" }] }, known],
    ["no fee and no override", { request: "0", overrides: [] }, known],
    ["a kind that is not known", { overrides: [{ region: "eu", ...dearer }] }, null],
    ["a length with something else", { overrides: [{ min_prompt_tokens: 9, utc_start: 0, ...dearer }] }, null],
    ["cheaper when long", { overrides: [{ min_prompt_tokens: 9, prompt: "0.0000001" }] }, null],
    ["a length that is no number", { overrides: [{ min_prompt_tokens: "9", ...dearer }] }, null],
    ["overrides of another shape", { overrides: { prompt: "0.000002" } }, null],
    ["a malformed fee", { request: "some" }, null],
  ])("%s", async (_, more, price) => {
    const connection = openRouter();

    await read(connection, [{ id: "m", pricing: { ...base, ...more } }]);

    expect(priceOf(connection, "m", "elsewhere").price).toEqual(price);
  });
});

describe("FR-MDL-03_a_price_that_is_not_fixed_is_told_apart_from_an_unknown_one", () => {
  const base = { prompt: "0.000001", completion: "0.000002" };
  const dearer = { prompt: "0.000002", completion: "0.000004" };
  it.each([
    ["a fee per request", { request: "0.01" }, "varies"],
    ["another price at some hours", { overrides: [{ utc_start: 0, utc_end: 100, ...dearer }] }, "varies"],
    ["cheaper when long", { overrides: [{ min_prompt_tokens: 9, prompt: "0.0000001" }] }, "varies"],
    ["a malformed fee", { request: "some" }, "unknown"],
    ["overrides of another shape", { overrides: { prompt: "0.000002" } }, "unknown"],
  ])("%s", async (_, more, source) => {
    const connection = openRouter();

    await read(connection, [{ id: "m", pricing: { ...base, ...more } }]);

    expect(priceOf(connection, "m", "elsewhere")).toEqual({ source, price: null });
  });

  it("gives way to the user's own price", async () => {
    const connection = openRouter();
    await read(connection, [{ id: "m", pricing: { ...base, request: "0.01" } }]);
    connection.userPrices = new Map([["m", { inMicros: 1, outMicros: 0 }]]);

    expect(priceOf(connection, "m", "elsewhere").source).toBe("user");
  });
});

describe("FR-MDL-03_which_price_counts", () => {
  it("puts the user's price before the provider's", async () => {
    const connection = openRouter();
    await read(connection, [priced("m", "0.0000015", "0.0000075")]);
    connection.userPrices = new Map([["m", { inMicros: 1, outMicros: 0 }]]);

    expect(priceOf(connection, "m", "elsewhere")).toEqual({ source: "user", price: { inMicros: 1, outMicros: 0 } });
  });

  it("keeps a model on this machine free, whatever was set", () => {
    const connection = connectionFromPreset("Ollama", preset("ollama"));
    connection.userPrices = new Map([["m", { inMicros: 5, outMicros: 5 }]]);

    expect(priceOf(connection, "m", "here")).toEqual({ source: "on_device", price: { inMicros: 0, outMicros: 0 } });
    expect(priceOf(connection, "m", "unknown").source).toBe("user");
  });
});
