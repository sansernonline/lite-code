import { describe, expect, it, vi } from "vitest";
import { storedConnection } from "../../providers/connections/stored";
import type { ConnectionStatus } from "../../providers/connections/types";
import { switchRefusal } from "./refusal";

const side = (name: string, status: ConnectionStatus) => ({
  name,
  connection: storedConnection(
    {
      id: name,
      name: `บัญชี ${name}`,
      dialect: "openai_compat",
      baseUrl: "https://api.example.com/v1",
      presetId: null,
      dataRoute: "third_party",
      status,
      hasSecret: true,
      secretHint: null,
    },
    [],
  ),
});

describe("FR-MDL-06_FR-CTX-01_17a_a_switch_to_a_model_that_is_not_ready", () => {
  it.each([
    ["TC-CTX-029", "bad_credentials", "ข้อมูลรับรองไม่ถูกต้อง"],
    ["TC-MDL-025", "quota_low", "โควตาใกล้หมด"],
    ["TC-MDL-025", "unreachable", "เชื่อมต่อไม่ได้"],
  ] as const)("%s says why for %s and that A still works", async (_tc, status, label) => {
    const refusal = await switchRefusal(side("A", "ready"), side("B", status), async () => {});

    expect(refusal).toBe(
      `สลับไป B ไม่ได้ตอนนี้: ${label} — ยังใช้ A ต่อได้ หรือเปิดหน้า “การเชื่อมต่อ (API key)” เพื่อแก้`,
    );
  });

  it("asks a ready model nothing", async () => {
    const recheck = vi.fn();

    expect(await switchRefusal(side("A", "ready"), side("B", "ready"), recheck)).toBeNull();
    expect(recheck).not.toHaveBeenCalled();
  });

  it("asks again first, so a problem that is over does not lock the model out", async () => {
    const b = side("B", "bad_credentials");

    const refusal = await switchRefusal(side("A", "ready"), b, async (connection) => {
      connection.status = "ready";
    });

    expect(refusal).toBeNull();
  });

  it("TC-MDL-025 does not take a list of models for a quota that is back", async () => {
    const refusal = await switchRefusal(side("A", "ready"), side("B", "quota_low"), async (connection) => {
      connection.status = "ready";
    });

    expect(refusal).toContain("โควตาใกล้หมด");
  });

  it("does not hold the user on a model that is no better off", async () => {
    expect(await switchRefusal(undefined, side("B", "quota_low"), async () => {})).toBeNull();
    expect(await switchRefusal(side("A", "unreachable"), side("B", "quota_low"), async () => {})).toBeNull();
  });
});
