import { describe, expect, it } from "vitest";
import { IDLE_MIN, parseWhole, TIMEOUT_MS } from "./brain-times";

describe("FR-BRAIN-08_TC-BRAIN-030_a_time_is_a_whole_number_in_range", () => {
  it.each(["-1", "abc", "", "99", "5001", "1.5", "1e3"])("refuses %j", (text) => {
    expect(parseWhole(text, TIMEOUT_MS)).toBeNull();
  });

  it("takes both ends", () => {
    expect([parseWhole("100", TIMEOUT_MS), parseWhole(" 240 ", IDLE_MIN)]).toEqual([100, 240]);
  });
});
