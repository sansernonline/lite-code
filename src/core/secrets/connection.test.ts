import { afterEach, describe, expect, it } from "vitest";
import { createLogger } from "../log/logger";
import { setConnectionSecret } from "./connection";
import { ODD_SHAPE_SECRET } from "./fixtures";
import { clearRegisteredSecrets } from "./redact";

afterEach(clearRegisteredSecrets);

describe("NFR-SEC-02_TC-NFR-007_set_connection_secret_registers_the_key", () => {
  it("sends the key to connection_set_secret and returns only the hint", async () => {
    const calls: unknown[] = [];
    const invoke = async (cmd: string, args: Record<string, unknown>) => {
      calls.push([cmd, args]);
      return { hasSecret: true, secretHint: "…4321" };
    };

    const result = await setConnectionSecret(invoke, "c1", ODD_SHAPE_SECRET);

    expect([calls, result]).toEqual([
      [["connection_set_secret", { connectionId: "c1", secret: ODD_SHAPE_SECRET }]],
      { hasSecret: true, secretHint: "…4321" },
    ]);
  });

  it("masks the key in any later log line, even when the call fails", async () => {
    const lines: string[] = [];
    const log = createLogger({ source: "conn", write: (l) => lines.push(l) });
    const invoke = async () => Promise.reject(new Error(`rejected ${ODD_SHAPE_SECRET}`));

    await setConnectionSecret(invoke, "c1", ` ${ODD_SHAPE_SECRET}\n`).catch((e: Error) =>
      log.error("save failed", { e }),
    );

    expect(lines[0]).not.toContain(ODD_SHAPE_SECRET);
  });
});
