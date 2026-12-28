import { describe, expect, it, vi } from "vitest";
import { fakeCore } from "../../core/chat/fake-core";
import { bundledPresets } from "../../core/providers/connections/bundled";
import { createConnections } from "./connections-store";

const preset = (id: string) => bundledPresets().find((p) => p.id === id)!;

async function listed(presetId: string, change: (fake: ReturnType<typeof fakeCore>) => void = () => {}) {
  const fake = fakeCore();
  Object.assign(fake.provider, { models: ["llama3", "gpt-oss:120b-cloud"], remote: ["gpt-oss:120b-cloud"] });
  const connections = createConnections(fake.core);
  await connections.add({ name: "A", preset: preset(presetId) });
  if (presetId !== "ollama") connections.store.get().items[0].dataRoute = "direct";
  await vi.waitFor(() => expect(connections.store.get().models["conn-1"]?.status).toBe("ready"));
  change(fake);
  fake.calls.length = 0;
  await connections.discover("conn-1");
  return { fake, models: connections.store.get().models["conn-1"] };
}

describe("FR-CONN-06_15d_where_each_listed_model_runs", () => {
  it("asks the core once for the whole list of a local connection", async () => {
    const { fake, models } = await listed("ollama");

    expect(models).toEqual({
      status: "ready",
      list: [
        { id: "llama3", place: "here" },
        { id: "gpt-oss:120b-cloud", place: "elsewhere" },
      ],
    });
    expect(fake.named("model_places")).toEqual([{ connectionId: "conn-1", models: ["llama3", "gpt-oss:120b-cloud"] }]);
  });

  it("calls no model local when the core cannot tell", async () => {
    const { models } = await listed("ollama", (fake) => (fake.fail.model_places = "db_failed"));

    expect(models).toMatchObject({ list: [{ place: "unknown" }, { place: "unknown" }] });
  });

  it("does not ask about a connection to a provider", async () => {
    const { fake, models } = await listed("openai");

    expect(fake.named("model_places")).toEqual([]);
    expect(models).toMatchObject({ list: [{ place: "elsewhere" }, { place: "elsewhere" }] });
  });
});
