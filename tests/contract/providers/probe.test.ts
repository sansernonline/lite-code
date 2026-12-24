import { afterEach, describe, expect, it } from "vitest";
import { DIALECTS } from "../../../src/core/providers/connections/types";
import { probeRoute, routeCapabilityCheck } from "../../../src/core/providers/registry/capability";
import { createNameMap } from "../../../src/core/providers/registry/name-map";
import { createRegistry } from "../../../src/core/providers/registry/registry";
import { probeRunners } from "../../../src/core/providers/stream/probe";
import { targetFor, WIRE } from "./fixtures";
import { startMock } from "./mock-server";
import type { Mock, SeenRequest } from "./mock-server";
import { nodeClient } from "./node-client";

const client = nodeClient();
const mocks: Mock[] = [];
afterEach(() => Promise.all(mocks.splice(0).map((m) => m.close())));

/** An endpoint that does everything asked, or, when `isBasic`, streams prose and nothing else. */
function endpoint(dialect: (typeof DIALECTS)[number], isBasic: boolean) {
  const wire = WIRE[dialect];
  return ({ body }: SeenRequest) => {
    const sent = JSON.stringify(body);
    const say = (...chunks: string[]) => ({ frames: [...wire.text(chunks), ...wire.end()] });
    if (isBasic) return say("Sure, ", "here you go");
    if (sent.includes('"echo"')) return { frames: [...wire.toolCall("echo", { text: "ping" }), ...wire.end()] };
    if (/json_schema|responseJsonSchema/.test(sent)) return say('{"ok":', "true}");
    if (sent.includes("iVBOR")) return say("The colour is ", "red");
    return say("1 2 ", "3 4 5");
  };
}

async function probed(dialect: (typeof DIALECTS)[number], isBasic: boolean) {
  const mock = await startMock(endpoint(dialect, isBasic));
  mocks.push(mock);
  const registry = createRegistry(createNameMap([]));
  const target = targetFor(dialect, mock.url);
  const [route] = registry.importModels(target.connection, [{ upstreamModelId: "m-1" }]);
  return { mock, registry, route, target };
}

const PROBED = ["streaming", "toolCalling", "jsonSchema", "vision"] as const;

describe.each(DIALECTS)("probe: %s", (dialect) => {
  it("FR-CONN-04_TC-CONN-005_sends_four_test_requests_and_records_the_real_result", async () => {
    const { mock, registry, route, target } = await probed(dialect, false);

    const message = await probeRoute(registry, route.id, probeRunners(target, { client }));

    expect(message).toBeNull();
    expect(mock.requests).toHaveLength(4);
    for (const name of PROBED) expect(route.capabilities[name]).toBe("supported");
  });

  it("FR-CONN-04_TC-CONN-006_a_failed_probe_overrides_what_was_declared", async () => {
    const { registry, route, target } = await probed(dialect, true);
    registry.setCapabilities(route.id, { jsonSchema: "supported" });

    await probeRoute(registry, route.id, probeRunners(target, { client }));

    expect(route.capabilities.jsonSchema).toBe("unsupported");
    expect(route.capabilities.streaming).toBe("supported");
    expect(routeCapabilityCheck(route, ["jsonSchema"]).ok).toBe(false);
  });
});

describe("FR-CONN-04 unclear probe", () => {
  it("FR-CONN-04_TC-CONN-005_the_same_model_can_differ_per_route", async () => {
    const full = await probed("openai_compat", false);
    const basic = await probed("openai_compat", true);

    await probeRoute(full.registry, full.route.id, probeRunners(full.target, { client }));
    await probeRoute(basic.registry, basic.route.id, probeRunners(basic.target, { client }));

    expect(full.route.capabilities.toolCalling).toBe("supported");
    expect(basic.route.capabilities.toolCalling).not.toBe("supported");
  });

  it("FR-CONN-04_TC-CONN-006_an_outage_leaves_the_flag_as_it_was", async () => {
    const { registry, route, target } = await probed("openai_compat", false);
    registry.setCapabilities(route.id, { vision: "supported" });
    await mocks[0].close();

    await probeRoute(registry, route.id, probeRunners(target, { client }));

    expect(route.capabilities.vision).toBe("supported");
    expect(route.capabilities.streaming).toBe("unknown");
  });
});
