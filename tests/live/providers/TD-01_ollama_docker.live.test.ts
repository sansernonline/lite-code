// Live provider check against a real Ollama in Docker (TD-01, D124): free, no account, no key.
// Runs only when LITE_CODE_OLLAMA_URL is set; `npm run test:live` starts the container and sets it.
import { describe, expect, it } from "vitest";
import { bundledPresets } from "../../../src/core/providers/connections/bundled";
import { connectionFromPreset } from "../../../src/core/providers/connections/connection";
import { discoverModels } from "../../../src/core/providers/connections/discovery";
import { FAILURE_MESSAGE, testConnection } from "../../../src/core/providers/connections/status";

const BASE = process.env.LITE_CODE_OLLAMA_URL; // e.g. http://localhost:11434
const MODEL = process.env.LITE_CODE_OLLAMA_MODEL ?? "qwen2.5:0.5b";

const preset = (id: string) => {
  const found = bundledPresets().find((p) => p.id === id);
  if (!found) throw new Error(`preset ${id} missing`);
  return found;
};

describe.skipIf(!BASE)("TD-01 live: Ollama in Docker", () => {
  it("bundled Ollama preset (openai_compat) is ready and lists the pulled model", async () => {
    const conn = connectionFromPreset("ollama-qa", { ...preset("ollama"), baseUrl: `${BASE}/v1` });
    expect(conn.dataRoute).toBe("on_device");
    expect(await testConnection(conn, undefined, { fetch })).toEqual({ status: "ready", detail: null });
    expect(await discoverModels(conn, undefined, fetch)).toContain(MODEL);
  });

  it("anthropic dialect with its key header reaches Ollama's Anthropic-compatible models list", async () => {
    const conn = connectionFromPreset("anthropic-qa", { ...preset("anthropic"), baseUrl: BASE! });
    expect(await testConnection(conn, "ollama", { fetch })).toEqual({ status: "ready", detail: null });
    expect(await discoverModels(conn, "ollama", fetch)).toContain(MODEL);
  });

  it("a closed port reports unreachable with the Thai fix-it message", async () => {
    const conn = connectionFromPreset("closed", { ...preset("ollama"), baseUrl: "http://localhost:1/v1" });
    expect(await testConnection(conn, undefined, { fetch })).toEqual({
      status: "unreachable",
      detail: FAILURE_MESSAGE.unreachable,
    });
  });
});
