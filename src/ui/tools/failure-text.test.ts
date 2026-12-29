import { describe, expect, it } from "vitest";
import { failureText } from "./failure-text";

describe("FR-EASE-09 TC-EASE-026 words of a failure", () => {
  it("keeps what core says and hides a bare code", () => {
    expect(failureText("โฟลเดอร์นี้ให้สิทธิ์ไม่ได้")).toBe("โฟลเดอร์นี้ให้สิทธิ์ไม่ได้");
    for (const code of ["db_failed", "tool_failed"]) expect(failureText(code)).toBe("ทำไม่สำเร็จ — ลองอีกครั้ง");
  });
});
