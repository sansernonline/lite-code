import { describe, expect, it } from "vitest";
import { storedConnection } from "../providers/connections/stored";
import { modelChoices } from "./models";

const stored = (id: string, name: string, dataRoute: "on_device" | "direct") =>
  storedConnection(
    {
      id,
      name,
      dialect: "openai_compat",
      baseUrl: dataRoute === "on_device" ? "http://localhost:1/v1" : "https://api.example.com/v1",
      presetId: null,
      dataRoute,
      status: "ready",
      hasSecret: false,
      secretHint: null,
    },
    [],
  );

describe("FR-CONN-03_13b_models_offered_in_the_chat", () => {
  it("prices a model on this machine at 0 and one with no known price as unknown", () => {
    const connections = [stored("a", "เครื่องนี้", "on_device"), stored("b", "คลาวด์", "direct")];

    const [local, cloud] = modelChoices(connections, { a: ["m1"], b: ["m2"] });

    expect([local.route.priceInMicros, local.route.priceOutMicros]).toEqual([0, 0]);
    expect([cloud.route.priceInMicros, cloud.route.priceOutMicros]).toEqual([null, null]);
  });

  it("names the connection only when there is more than one, and keeps the same id across starts", () => {
    const one = [stored("a", "A", "direct")];

    expect(modelChoices(one, { a: ["m1"] })[0].label).toBe("m1");
    const two = modelChoices([...one, stored("b", "B", "direct")], { a: ["m1"], b: ["m1"] });
    expect(two.map((c) => c.label)).toEqual(["m1 · A", "m1 · B"]);
    expect(modelChoices(one, { a: ["m1"] })[0].id).toBe(two[0].id);
  });

  it("cuts a name longer than a record may hold", () => {
    const [choice] = modelChoices([stored("a", "A", "direct")], { a: ["m".repeat(256)] });

    expect(choice.route.modelLabel).toHaveLength(200);
    expect(choice.route.model).toHaveLength(256);
  });
});
