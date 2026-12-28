import { describe, expect, it } from "vitest";
import { storedConnection } from "./stored";
import { runsElsewhere, runsHere } from "./test-helpers";
import { connectionRow } from "./view";

const connection = (dataRoute: "on_device" | "direct") =>
  storedConnection(
    {
      id: "a",
      name: "A",
      dialect: "openai_compat",
      baseUrl: "http://localhost:11434/v1",
      presetId: null,
      dataRoute,
      status: "ready",
      hasSecret: false,
      secretHint: null,
    },
    [],
  );

describe("FR-CONN-06_15d_the_table_says_where_the_models_of_a_connection_run", () => {
  it.each([
    ["only here", runsHere("a", "b"), "ในเครื่อง"],
    ["handed to LM Studio", [{ id: "a", place: "runtime" as const }], "ส่งให้ตัวรันในเครื่องนี้"],
    ["only on servers", runsElsewhere("a"), "คลาวด์ (ข้อความออกนอกเครื่อง)"],
    ["not confirmed", [{ id: "a", place: "unknown" as const }], "ยืนยันไม่ได้ว่ารันในเครื่อง"],
    [
      "both kinds",
      [...runsHere("a", "b"), ...runsElsewhere("c"), { id: "d", place: "unknown" as const }],
      "ในเครื่อง 2 ตัว · คลาวด์ 1 ตัว · ยืนยันไม่ได้ 1 ตัว",
    ],
  ])("%s", (_name, list, label) => {
    expect(connectionRow(connection("on_device"), list).dataPathLabel).toBe(label);
  });

  it("keeps the route of a connection to a provider", () => {
    expect(connectionRow(connection("direct"), runsElsewhere("a")).dataPathLabel).toBe("ต่อตรง");
  });
});
