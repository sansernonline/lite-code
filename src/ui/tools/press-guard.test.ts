import { describe, expect, it } from "vitest";
import { acceptsPress, SETTLE_MS } from "./press-guard";

const press = (patch: Partial<Parameters<typeof acceptsPress>[0]> = {}) =>
  acceptsPress({ drawnAt: 1000, now: 1000 + SETTLE_MS, detail: 1, ...patch });

describe("FR-TOOL-10_a_press_meant_for_another_request_decides_nothing", () => {
  it("takes a single press once the request has been on screen long enough", () => {
    expect(press()).toBe(true);
    expect(press({ detail: 0 })).toBe(true);
  });

  it("ignores a press right after the request under the button changed", () => {
    expect(press({ now: 1000 + SETTLE_MS - 1 })).toBe(false);
  });

  it("ignores a press before the new request was drawn", () => {
    expect(press({ drawnAt: null })).toBe(false);
  });

  it("ignores the second press of a double click", () => {
    expect(press({ detail: 2 })).toBe(false);
  });
});
