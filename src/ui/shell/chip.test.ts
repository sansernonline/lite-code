import { describe, expect, it } from "vitest";
import { storedConnection } from "../../core/providers/connections/stored";
import { chipOf } from "./chip";

const connection = (id: string, name: string) =>
  storedConnection(
    {
      id,
      name,
      dialect: "openai_compat",
      baseUrl: "http://localhost:11434/v1",
      presetId: null,
      dataRoute: "on_device",
      status: "ready",
      hasSecret: false,
      secretHint: null,
    },
    [],
  );
const items = [connection("a", "First"), connection("b", "Second")];

describe("FR-CONN-03_13b_the_connection_chip_tells_the_state", () => {
  it("is grey and says so when there is no connection", () => {
    expect(chipOf({ load: "ready", items: [], models: {} })).toEqual({
      name: "การเชื่อมต่อ",
      status: "ยังไม่มี",
      tone: "none",
    });
  });

  it("shows the connection of the chosen model", () => {
    expect(chipOf({ load: "ready", items, models: {} }, "b")).toEqual({
      name: "Second",
      status: "พร้อมใช้งาน",
      tone: "ok",
    });
  });

  it("counts a failed model discovery as unreachable", () => {
    const chip = chipOf({ load: "ready", items, models: { a: { status: "failed" } } });

    expect(chip).toEqual({ name: "First", status: "เชื่อมต่อไม่ได้", tone: "warn" });
  });
});
