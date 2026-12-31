import { describe, expect, it, vi } from "vitest";
import { fakeCore } from "../../core/chat/fake-core";
import { modelChoices } from "../../core/chat/models";
import type { UsageRow } from "../../core/obs/store";
import { bundledPresets } from "../../core/providers/connections/bundled";
import { createChats } from "../chat/live/chat-store";
import { liveMeter } from "../chat/live/live-meter";
import { estimate } from "../home/estimate";
import { createConnections } from "./connections-store";

const MODEL = "vendor/large";
const LISTED = { inMicros: 1_500_000, outMicros: 7_500_000 };
const OWN = { inMicros: 2_000_000, outMicros: 0 };

/** OpenRouter with one model whose price is in its list. */
async function setup() {
  const fake = fakeCore();
  fake.provider.models = [MODEL];
  fake.provider.prices = { [MODEL]: { prompt: "0.0000015", completion: "0.0000075" } };
  const connections = createConnections(fake.core);
  await connections.add({ name: "OR", preset: bundledPresets().find((p) => p.id === "openrouter")! });
  await vi.waitFor(() => expect(connections.store.get().models["conn-1"]?.status).toBe("ready"));
  // The fake core calls every connection local.
  fake.connections[0].dataRoute = "third_party";
  return { fake, connections };
}
function routeOf(connections: ReturnType<typeof createConnections>) {
  const { items, models } = connections.store.get();
  const listed = models["conn-1"];
  return modelChoices(items, { "conn-1": listed.status === "ready" ? listed.list : [] })[0].route;
}
const pricesOf = ({ priceInMicros, priceOutMicros }: { priceInMicros?: unknown; priceOutMicros?: unknown }) => ({
  inMicros: priceInMicros,
  outMicros: priceOutMicros,
});

describe("FR-MDL-03_TC-BRAIN-019_a_listed_price_reaches_every_money_figure", () => {
  it("is on the record of a turn, and an older record keeps its own when the price changes", async () => {
    const { fake, connections } = await setup();
    const chats = createChats(fake.core);
    const send = () => chats.send({ chatId: null, text: "สวัสดี", route: routeOf(connections) }, () => {});

    await send();
    await connections.setPrice("conn-1", MODEL, OWN);
    await send();

    const records = fake.named("usage_record_add").map(({ record }) => pricesOf(record));
    expect(records).toEqual([LISTED, OWN]);
  });

  it("gives the cost before sending and the estimate before a job", async () => {
    const { connections } = await setup();
    const route = routeOf(connections);
    const past = {
      ...{ id: "u", conversationId: "c", turnId: "t", routeId: "r", routeLabel: "OR", modelLabel: route.modelLabel },
      ...{ tokensIn: 1000, tokensOut: 100, estimated: false, costUsdMicros: 0, ttftMs: 1, totalMs: 1000 },
      ...{ status: "ok", createdAt: 0 },
    } satisfies UsageRow;

    // 4000 characters, 4 to a token.
    expect(liveMeter({ draft: "a".repeat(4000), historyChars: null, route }).costUsdMicros).toBe(1500);
    expect(estimate([past], route, "balanced").costUsdMicros).toBe(2250);
  });

  it("is what Mini Brain's own answer is said to have saved", async () => {
    const { fake, connections } = await setup();
    const decision = { reason: null, intent: "question" };
    fake.brain.outcome = { state: "ran", isNoticeDue: false, isKeyUnreadable: false, decision };
    fake.brain.answer = { text: "PostgreSQL 16", confidence: 0.97, min: 0.95 };

    await createChats(fake.core).send({ chatId: null, text: "ใช้อะไร", route: routeOf(connections) }, () => {});

    expect(pricesOf(fake.named("brain_answer_here")[0].large)).toEqual(LISTED);
  });
});

describe("FR-MDL-03_a_price_set_by_the_user", () => {
  it("wins over the listed one, also after a restart, until it is cleared", async () => {
    const { fake, connections } = await setup();

    await connections.setPrice("conn-1", MODEL, OWN);
    expect(pricesOf(routeOf(connections))).toEqual(OWN);

    const reopened = createConnections(fake.core);
    await reopened.load();
    expect(pricesOf(routeOf(reopened))).toEqual(OWN);

    await reopened.setPrice("conn-1", MODEL, null);
    expect(pricesOf(routeOf(reopened))).toEqual(LISTED);
    expect(fake.named("model_price_set").at(-1)).toEqual({ connectionId: "conn-1", model: MODEL, price: null });
  });

  it("changes nothing when it could not be stored", async () => {
    const { fake, connections } = await setup();
    fake.fail.model_price_set = "db_failed";

    await expect(connections.setPrice("conn-1", MODEL, OWN)).rejects.toBe("db_failed");

    expect(pricesOf(routeOf(connections))).toEqual(LISTED);
  });
});
