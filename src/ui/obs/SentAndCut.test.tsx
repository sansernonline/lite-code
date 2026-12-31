import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import type { SentItem } from "../../core/obs/store";
import { newerMessages } from "../chat/RoomDialog";
import { Lists } from "./SentAndCut";

const item = (name: string, itemType: SentItem["itemType"] = "message"): SentItem => ({
  itemRef: name || null,
  itemType,
  name,
  tokens: 100,
  reason: null,
  isRestored: false,
});
const shown = (sent: SentItem[], dropped: SentItem[] = []) =>
  renderToStaticMarkup(<Lists items={{ sent, dropped }} canRestore onRestore={() => {}} />);
const ALL = "ส่งประวัติแชตครบ";
const AS_SUMMARY = "ข้อความเก่าส่งเป็นบทสรุป";

describe("FR-CTX-17_18_the_fold_says_what_really_went", () => {
  it("says all went only when it did", () => {
    expect(shown([item("a"), item("b")])).toContain(ALL);
  });

  it("says the older messages went as a summary", () => {
    const html = shown([item("", "turn_summary"), item("b")]);

    expect(html).toContain(AS_SUMMARY);
    expect(html).not.toContain(ALL);
  });

  it("says so also when others were left out", () => {
    const html = shown([item("", "turn_summary"), item("b")], [item("c")]);

    expect(html).toContain(AS_SUMMARY);
    expect(html).toContain("ระบบตัดออก");
  });
});

describe("FR-CTX-03_18_the_room_dialog_says_what_goes_beside_the_summary", () => {
  it("says the newer ones go whole only when none is left out", () => {
    expect(newerMessages(0)).toContain("ส่งต่อครบ");
    expect(newerMessages(2)).not.toContain("ครบ");
    expect(newerMessages(2)).toContain("รายการที่ส่ง / ที่ตัดออก");
  });

  it("says how many items are neither sent nor in the summary", () => {
    expect(newerMessages(6)).toContain("6 รายการ");
    expect(newerMessages(6)).toContain("ไม่อยู่ในบทสรุป");
    expect(newerMessages(6)).not.toContain("เกี่ยวกับคำถาม");
  });
});
