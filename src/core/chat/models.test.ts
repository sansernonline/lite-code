import { describe, expect, it } from "vitest";
import { storedConnection } from "../providers/connections/stored";
import { runsElsewhere, runsHere } from "../providers/connections/test-helpers";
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

    const [local, cloud] = modelChoices(connections, { a: runsHere("m1"), b: runsElsewhere("m2") });

    expect([local.route.priceInMicros, local.route.priceOutMicros]).toEqual([0, 0]);
    expect([cloud.route.priceInMicros, cloud.route.priceOutMicros]).toEqual([null, null]);
  });

  it.each(["elsewhere", "unknown"] as const)(
    "never prices a local connection's model at 0 when it runs %s",
    (place) => {
      const [choice] = modelChoices([stored("a", "Ollama", "on_device")], { a: [{ id: "gpt-oss:120b-cloud", place }] });

      expect([choice.route.priceInMicros, choice.route.priceOutMicros]).toEqual([null, null]);
      expect(choice.route.dataRoute).toBe("third_party");
    },
  );

  it("counts a model handed to LM Studio on this machine as free, and says only that", () => {
    const [choice] = modelChoices([stored("a", "LM Studio", "on_device")], { a: [{ id: "m", place: "runtime" }] });

    expect(choice).toMatchObject({
      placeLabel: "ส่งให้ตัวรันในเครื่องนี้",
      route: { priceInMicros: 0, place: "runtime" },
    });
  });

  it("says where each model of one connection runs", () => {
    const listed = [...runsHere("llama3"), ...runsElsewhere("big"), { id: "odd", place: "unknown" as const }];

    const choices = modelChoices([stored("a", "Ollama", "on_device")], { a: listed });

    expect(choices.map((c) => c.placeLabel)).toEqual([
      "ในเครื่อง",
      "คลาวด์ (ข้อความออกนอกเครื่อง)",
      "ยืนยันไม่ได้ว่ารันในเครื่อง",
    ]);
  });

  it("names the connection only when there is more than one, and keeps the same id across starts", () => {
    const one = [stored("a", "A", "direct")];

    expect(modelChoices(one, { a: runsElsewhere("m1") })[0].label).toBe("m1");
    const two = modelChoices([...one, stored("b", "B", "direct")], { a: runsElsewhere("m1"), b: runsElsewhere("m1") });
    expect(two.map((c) => c.label)).toEqual(["m1 · A", "m1 · B"]);
    expect(modelChoices(one, { a: runsElsewhere("m1") })[0].id).toBe(two[0].id);
  });

  it("cuts a name longer than a record may hold", () => {
    const [choice] = modelChoices([stored("a", "A", "direct")], { a: runsElsewhere("m".repeat(256)) });

    expect(choice.route.modelLabel).toHaveLength(200);
    expect(choice.route.model).toHaveLength(256);
  });
});
