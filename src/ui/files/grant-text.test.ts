import { describe, expect, it } from "vitest";
import type { GrantView } from "../../core/tools/commands";
import { expiryOf, statusText } from "./grant-text";

const grant = (patch: Partial<GrantView>) => ({ status: "active", expiryKind: "one_hour", ...patch }) as GrantView;

describe("FR-FS-11 a grant that no longer holds says why", () => {
  it("tells expired, revoked and moved apart", () => {
    const texts = (["active", "expired", "revoked", "moved"] as const).map((status) => statusText(grant({ status })));

    expect(texts).toEqual(["", "หมดอายุ", "ถูกเพิกถอน", "โฟลเดอร์ถูกย้าย หรือไม่อนุญาตให้ใช้แล้ว"]);
  });

  it("reads the stored expiry as the choice that set it", () => {
    const kinds = ["conversation", "one_hour", "twenty_four_hours", "until_revoked"] as const;

    expect(kinds.map((expiryKind) => expiryOf(grant({ expiryKind })))).toEqual([
      "conversation",
      "1h",
      "24h",
      "until_revoked",
    ]);
  });
});
