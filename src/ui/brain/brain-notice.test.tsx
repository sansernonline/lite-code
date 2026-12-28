import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import type { BrainConfig, BrainDecision, BrainReason } from "../../core/brain/brain";
import { BrainNotice } from "./BrainNotice";
import { createBrainStore } from "./brain-store";
import { modelText } from "./brain-text";

describe("NFR-REL-05_notice_and_trace_when_the_runtime_is_down", () => {
  it("shows no notice while the whole system is off, even when a late answer sets one", () => {
    const brain = createBrainStore({ invoke: async () => null } as never);
    const shown = (enabled: boolean) => {
      brain.store.set({ notice: "down", config: { enabled } as BrainConfig });
      return renderToStaticMarkup(<BrainNotice brain={brain} chatId={null} onGo={() => {}} />);
    };

    expect(shown(true)).toContain("สมองเล็กในเครื่องเริ่มไม่ได้");
    expect(shown(false)).toBe("");
  });

  it("says that no model was found only after the lists were read", () => {
    const text = (reason: BrainReason) => modelText({ model: null, reason } as BrainDecision);

    expect(["no_model", "no_connection"].map((r) => text(r as BrainReason))).toEqual(
      Array(2).fill("ไม่พบโมเดลในเครื่อง"),
    );
    expect(["unreachable", "timeout"].map((r) => text(r as BrainReason))).toEqual(
      Array(2).fill("ยังไม่ทราบ — อ่านรายการโมเดลไม่ได้"),
    );
  });
});
