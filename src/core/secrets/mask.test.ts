import { describe, expect, it } from "vitest";
import { maskSecret } from "./mask";
import { OPENAI_KEY } from "./fixtures";

describe("NFR-SEC-02_TC-NFR-060_mask_secret", () => {
  it("shows an ellipsis and the last 4 characters", () => {
    expect(maskSecret(OPENAI_KEY)).toBe("…7890");
  });

  it("hides everything when the secret is too short to show any part safely", () => {
    expect(maskSecret("short")).toBe("[redacted]");
  });
});

describe("NFR-SEC-02_TC-NFR-060_mask_counts_code_points_like_rust", () => {
  it("never splits an emoji and matches secret_hint in connection.rs", () => {
    expect(maskSecret("abcdefghijk😀😀")).toBe("…jk😀😀");
  });
});
