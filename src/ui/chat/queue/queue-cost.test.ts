import { describe, expect, it } from "vitest";
import type { QueueItem } from "../../../core/chat/queue";
import type { ChatRoute } from "../../../core/chat/turn";
import type { CanonicalMessage } from "../../../core/schema/content";
import { queueCost } from "./queue-cost";

// 1 token is about 4 characters: 400 characters are 100 tokens.
const words = (n: number) => "a".repeat(n);
const route = (priceInMicros: number | null, dataRoute = "direct") =>
  ({ modelLabel: "m", priceInMicros, dataRoute }) as ChatRoute;
const ROUTES: Record<string, ChatRoute> = {
  cheap: route(1_000_000),
  dear: route(10_000_000),
  unpriced: route(null),
  here: route(0, "on_device"),
};
const item = (modelChoiceId: string, patch: Partial<QueueItem> = {}) =>
  ({ modelChoiceId, text: words(400), status: "queued", isLocal: false, ...patch }) as QueueItem;
const history: CanonicalMessage[] = [
  { id: "a", role: "user", blocks: [{ type: "text", text: words(400) }] } as CanonicalMessage,
];
const THB = { currency: "THB", fxRate: 36 } as const;
const cost = (items: QueueItem[], money: { currency: "THB" | "USD"; fxRate: number } = THB) =>
  queueCost(
    items,
    (id) => ROUTES[id],
    () => history,
    money,
  );

describe("FR-QUEUE-06 the estimate of a queue", () => {
  it("TC-QUEUE-016 each price, with the history and the items ahead", () => {
    // (400 + 400) / 4 = 200 tokens at 1, then (400 + 400 + 400) / 4 = 300 tokens at 10.
    const shown = cost([item("cheap"), item("dear")], { currency: "USD", fxRate: 36 });

    expect(shown?.text).toBe("≈ $0.003 รวม");
    expect(shown?.words).toContain("ประมาณ");
    expect(shown?.words).toContain("ไม่รวมคำตอบ");
  });

  it("TC-QUEUE-016 follows a removal, an edit and the currency", () => {
    const both = cost([item("dear"), item("dear")]);
    const one = cost([item("dear")]);
    const longer = cost([item("dear", { text: words(40_000) })]);

    expect(both?.text).toBe("≈ ฿0.18 รวม");
    expect(one?.text).toBe("≈ ฿0.07 รวม");
    expect(longer?.text).toBe("≈ ฿3.64 รวม");
  });

  it("TC-QUEUE-016 counts only what waits, and nothing waiting shows nothing", () => {
    const sending = item("dear", { status: "sending" });

    expect(cost([sending, item("dear")])?.text).toBe("≈ ฿0.07 รวม");
    expect(cost([sending])).toBeNull();
    expect(cost([])).toBeNull();
  });

  it("TC-QUEUE-016 on device is free", () => {
    expect(cost([item("here", { isLocal: true })])?.text).toBe("≈ ฿0.00 รวม");
  });

  it("TC-QUEUE-016 an unknown price, a model gone or moved is said, never counted as 0", () => {
    const moved = item("cheap", { isLocal: true });

    const some = cost([item("dear"), item("unpriced"), item("gone"), moved]);
    const none = cost([item("unpriced"), item("gone")]);

    expect(some?.text).toBe("≈ ฿0.07 รวม · ไม่ทราบราคา 3 รายการ");
    expect(none?.text).toBe("ไม่ทราบราคา 2 รายการ");
  });
});
