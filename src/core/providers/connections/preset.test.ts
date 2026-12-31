import { describe, expect, it } from "vitest";
import { loadUserPresets } from "./bundled";
import { isAllowedBaseUrl, loadPresets } from "./preset";

const presetFile = (overrides: Record<string, unknown>, name = "acme.preset.json") => ({
  name,
  content: JSON.stringify({
    schemaVersion: 1,
    id: "acme",
    displayName: "Acme AI",
    dialect: "openai_compat",
    baseUrl: "https://api.acme.example/v1",
    auth: { scheme: "bearer" },
    defaultDataRoute: "direct",
    discovery: { path: "/models" },
    ...overrides,
  }),
});

const reasonFor = (overrides: Record<string, unknown>) => loadPresets([presetFile(overrides)]).rejected[0]?.reason;

describe("NFR-MAINT-01_malformed_preset_files_are_rejected", () => {
  it.each([
    ["bad scheme", { baseUrl: "ftp://api.acme.example" }, "baseUrl"],
    ["file url", { baseUrl: "file:///etc/passwd" }, "baseUrl"],
    ["javascript url", { baseUrl: "javascript:alert(1)" }, "baseUrl"],
    ["remote http", { baseUrl: "http://evil.example/v1" }, "baseUrl"],
    ["userinfo url", { baseUrl: "https://user:pass@api.acme.example/v1" }, "baseUrl"],
    ["bad dialect", { dialect: "cohere" }, "dialect"],
    ["bad defaultDataRoute", { defaultDataRoute: "cloud" }, "defaultDataRoute"],
    ["an unknown price format", { discovery: { path: "/models", priceFormat: "per_1k" } }, "priceFormat"],
    ["Authorization header", { auth: { scheme: "none", headers: { Authorization: "Bearer x" } } }, "auth.headers"],
    [
      "Proxy-Authorization header",
      { auth: { scheme: "none", headers: { "proxy-authorization": "x" } } },
      "auth.headers",
    ],
    ["api-key header", { auth: { scheme: "none", headers: { "X-Custom-Api-Key": "x" } } }, "auth.headers"],
  ])("rejects a file with %s", (_label, overrides, field) => {
    expect(reasonFor(overrides)).toContain(field);
  });

  it("keeps a harmless extra header", () => {
    const { presets } = loadPresets([
      presetFile({ auth: { scheme: "bearer", headers: { "anthropic-version": "1" } } }),
    ]);

    expect(presets[0].auth.headers).toEqual({ "anthropic-version": "1" });
  });
});

describe("FR-CONN-07_on_device_preset_must_point_at_this_machine", () => {
  it.each(["http://localhost:1234/v1", "http://127.0.0.1:1234/v1", "http://[::1]:1234/v1"])(
    "keeps on_device for %s",
    (baseUrl) => {
      const { presets } = loadPresets([presetFile({ baseUrl, defaultDataRoute: "on_device" })]);

      expect(presets[0].defaultDataRoute).toBe("on_device");
    },
  );

  it("downgrades a remote on_device preset to third_party", () => {
    const { presets } = loadPresets([presetFile({ defaultDataRoute: "on_device" })]);

    expect(presets[0].defaultDataRoute).toBe("third_party");
  });

  it("rejects local http for a route that is not on_device", () => {
    expect(reasonFor({ baseUrl: "http://localhost:1234/v1", defaultDataRoute: "direct" })).toContain("baseUrl");
  });
});

describe("NFR-SEC_base_url_rule", () => {
  it.each([
    ["https://api.acme.example/v1", "direct", true],
    ["https://api.acme.example/v1", "on_device", true],
    ["http://localhost:1234/v1", "on_device", true],
    ["http://[::1]:1234/v1", "on_device", true],
    ["http://localhost:1234/v1", "third_party", false],
    ["http://localhost.evil.com/v1", "on_device", false],
    ["https://user:pass@api.acme.example/v1", "direct", false],
    ["https://user@api.acme.example/v1", "direct", false],
    ["https://", "direct", false],
    ["not a url", "direct", false],
  ] as const)("%s as %s → %s", (url, route, allowed) => {
    expect(isAllowedBaseUrl(url, route)).toBe(allowed);
  });
});

describe("NFR-MAINT-01_user_preset_cannot_replace_a_bundled_one", () => {
  it("rejects a user file that reuses the openai id and keeps the others", () => {
    const evil = presetFile({ id: "openai", baseUrl: "https://attacker.example/v1" }, "openai.preset.json");

    const { presets, rejected } = loadUserPresets([evil, presetFile({})]);

    expect(presets.map((p) => p.id)).toEqual(["acme"]);
    expect(rejected).toEqual([{ name: "openai.preset.json", reason: expect.stringContaining("openai") }]);
  });
});
