import { describe, expect, it } from "vitest";
import { ProviderCallError } from "./request";
import { tauriClient } from "./tauri-client";
import type { TauriCore } from "./tauri-client";

const REQUEST = { connectionId: "c", path: "/x", method: "POST" as const, headers: {}, body: "{}" };
const bytes = (text: string) => new TextEncoder().encode(text).buffer;

function fakeCore() {
  const calls: [string, Record<string, unknown>][] = [];
  let channel: { onmessage: (message: unknown) => void };
  const core: TauriCore = {
    invoke: async (command, args) => void calls.push([command, args]),
    Channel: class {
      onmessage = () => {};
      constructor() {
        channel = this;
      }
    },
  };
  const names = () => calls.map(([command]) => command);
  return { core, calls, names, send: (message: unknown) => channel.onmessage(message) };
}

describe("FR-CONN-02 the app's provider client", () => {
  it("FR-CONN-02_streams_the_status_then_the_body_and_reports_what_was_read", async () => {
    const fake = fakeCore();
    const answering = tauriClient(fake.core)(REQUEST);
    fake.send({ type: "status", status: 200 });
    const response = await answering;
    fake.send(bytes("ab"));
    fake.send(bytes("c"));
    expect(fake.names()).toEqual(["provider_request"]);

    fake.send({ type: "end" });
    const text = await new Response(response.body).text();

    expect([response.status, text]).toEqual([200, "abc"]);
    const { requestId, ...sent } = fake.calls[0][1].request as Record<string, unknown>;
    expect(sent).toEqual(REQUEST);
    expect(fake.calls.slice(1)).toEqual([
      ["provider_ack", { requestId, bytes: 2 }],
      ["provider_ack", { requestId, bytes: 1 }],
    ]);
  });

  it.each(["timeout", "unreachable", "refused", "cancelled"])(
    "FR-CONN-02_a_%s_before_the_response_rejects_with_that_kind",
    async (kind) => {
      const fake = fakeCore();
      const answering = tauriClient(fake.core)(REQUEST);

      fake.send({ type: "error", kind });

      await expect(answering).rejects.toMatchObject({ kind });
      await expect(answering).rejects.toBeInstanceOf(ProviderCallError);
    },
  );

  it("FR-CONN-02_an_error_during_the_body_errors_the_stream", async () => {
    const fake = fakeCore();
    const answering = tauriClient(fake.core)(REQUEST);
    fake.send(JSON.stringify({ type: "status", status: 200 }));
    const reader = (await answering).body!.getReader();
    const reading = reader.read();

    fake.send({ type: "error", kind: "timeout" });

    await expect(reading).rejects.toMatchObject({ kind: "timeout" });
  });

  it("NFR-REL-06_an_already_aborted_signal_sends_nothing", async () => {
    const fake = fakeCore();

    const answering = tauriClient(fake.core)({ ...REQUEST, signal: AbortSignal.abort() });

    await expect(answering).rejects.toMatchObject({ name: "AbortError" });
    expect(fake.names()).toEqual([]);
  });

  it("NFR-REL-06_abort_before_the_response_cancels_the_call", async () => {
    const fake = fakeCore();
    const stop = new AbortController();
    const answering = tauriClient(fake.core)({ ...REQUEST, signal: stop.signal });

    stop.abort();

    await expect(answering).rejects.toMatchObject({ name: "AbortError" });
    expect(fake.names()).toEqual(["provider_request", "provider_cancel"]);
  });

  it("NFR-REL-06_abort_during_the_response_cancels_the_call_and_errors_the_body", async () => {
    const fake = fakeCore();
    const stop = new AbortController();
    const answering = tauriClient(fake.core)({ ...REQUEST, signal: stop.signal });
    fake.send({ type: "status", status: 200 });
    const reader = (await answering).body!.getReader();
    fake.send(bytes("never read"));

    stop.abort();

    await expect(reader.read()).rejects.toMatchObject({ name: "AbortError" });
    expect(fake.names()).toContain("provider_cancel");
  });

  it("NFR-REL-06_a_reader_that_cancels_ends_the_call", async () => {
    const fake = fakeCore();
    const answering = tauriClient(fake.core)(REQUEST);
    fake.send({ type: "status", status: 200 });

    await (await answering).body!.cancel();

    expect(fake.names()).toEqual(["provider_request", "provider_cancel"]);
  });

  it("NFR-SEC-01_a_command_the_core_rejects_reads_as_refused", async () => {
    const fake = fakeCore();
    fake.core.invoke = async () => Promise.reject("unknown command");

    await expect(tauriClient(fake.core)(REQUEST)).rejects.toMatchObject({ kind: "refused" });
  });
});
