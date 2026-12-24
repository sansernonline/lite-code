import { describe, expect, it } from "vitest";
import { discoverModels } from "../../../src/core/providers/connections/discovery";
import { testConnection } from "../../../src/core/providers/connections/status";
import { DIALECTS } from "../../../src/core/providers/connections/types";
import type { ProviderRequest } from "../../../src/core/providers/connections/types";
import { streamChat } from "../../../src/core/providers/stream/chat";
import { answerFrames, ask, collect, targetFor } from "./fixtures";
import { startMock } from "./mock-server";
import { KEY, nodeClient, records, remember } from "./node-client";

describe.each(DIALECTS)("key contract: %s", (dialect) => {
  it("NFR-SEC-01_adapters_name_the_connection_and_never_a_url_or_a_key", async () => {
    const mock = await startMock(() => ({ frames: answerFrames(dialect, ["ok"]) }));
    const seen: ProviderRequest[] = [];
    const target = targetFor(dialect, mock.url);
    const client = nodeClient();

    await collect(streamChat(target, ask("hi"), { client: (r) => (seen.push(r), client(r)) }));
    await mock.close();

    expect(seen[0].connectionId).toBe(target.connection.id);
    expect(Object.keys(seen[0]).sort()).toEqual(["body", "connectionId", "headers", "method", "path", "signal"]);
    expect(JSON.stringify([target, seen])).not.toContain(KEY);
  });

  it("NFR-SEC-01_a_redirect_never_delivers_the_key_for_chat_discovery_or_test", async () => {
    const elsewhere = await startMock(() => ({ json: { data: [] } }));
    const mock = await startMock(() => ({ status: 302, json: {}, headers: { location: `${elsewhere.url}/x` } }));
    const target = targetFor(dialect, mock.url);
    const client = nodeClient();

    const events = await collect(streamChat(target, ask("hi"), { client }));
    const tested = await testConnection(target.connection, { client });
    await expect(discoverModels(target.connection, client)).rejects.toThrow();
    await mock.close();
    await elsewhere.close();

    expect(events.at(-1)).toMatchObject({ type: "error", errorClass: "unreachable" });
    expect(tested.status).toBe("unreachable");
    expect(mock.requests).toHaveLength(3);
    expect(elsewhere.requests).toEqual([]);
  });
});

describe("key contract: duties of the client", () => {
  const request = { connectionId: "duty", method: "GET", headers: {} } as const;
  const serve = async () => {
    const mock = await startMock(() => ({ json: {} }));
    remember({ id: "duty", baseUrl: mock.url, auth: { scheme: "bearer", headers: { "x-fixed": "1" } } });
    return mock;
  };

  it.each([".evil.example/x", "@evil.example/x", "//evil.example/x"])(
    "NFR-SEC-01_path_%s_is_refused_before_anything_is_sent",
    async (path) => {
      const mock = await serve();

      await expect(nodeClient()({ ...request, path })).rejects.toThrow("path must start with one /");
      await mock.close();

      expect(mock.requests).toEqual([]);
    },
  );

  it("NFR-SEC-01_a_callers_auth_and_host_headers_are_dropped", async () => {
    const mock = await serve();
    const headers = { Authorization: "Bearer mine", "X-Api-Key": "mine", "x-goog-api-key": "mine", Host: "evil" };

    await nodeClient()({ ...request, path: "/x", headers });
    await mock.close();

    const sent = mock.requests[0].headers;
    expect(sent).toMatchObject({ authorization: `Bearer ${KEY}`, "x-fixed": "1" });
    expect([sent["x-api-key"], sent["x-goog-api-key"]]).toEqual([undefined, undefined]);
    expect(sent.host).toContain("127.0.0.1");
  });

  it("NFR-SEC-01_an_unknown_connection_is_refused", async () => {
    records.delete("nobody");

    await expect(nodeClient()({ ...request, connectionId: "nobody", path: "/x" })).rejects.toThrow(
      "unknown connection",
    );
  });
});

describe("FR-CONN-02 a body that never ends", () => {
  it.each([200, 500])("FR-CONN-02_status_%i_with_an_endless_body_hits_the_time_limit", async (status) => {
    const mock = await startMock(() => ({ status, frames: ["{"], isOpen: true }));
    const { connection } = targetFor("openai_compat", mock.url);
    const client = nodeClient();

    const tested = await testConnection(connection, { client, timeoutMs: 100 });
    await expect(discoverModels(connection, client, { timeoutMs: 100 })).rejects.toThrow();
    await mock.close();

    expect(tested.status).toBe(status === 200 ? "ready" : "unreachable");
  });
});
