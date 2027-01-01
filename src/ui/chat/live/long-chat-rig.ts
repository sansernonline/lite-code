/** A chat that is too long to be sent whole, for the tests of what goes and what stays behind. */
import { setup } from "./tool-rig";

/** About 2,900 tokens about one thing. */
export const about = (word: string, tokens = 2_900) => `${word} `.repeat((tokens * 4) / (word.length + 1));
export const TOPICS = [
  "database",
  "holidays",
  "football",
  "invoices",
  "painting",
  "sculpture",
  "airplane",
  "keyboard",
  "zucchini",
];

/** A chat of over 24,000 tokens: 9 turns, each about its own thing. */
export async function longChat() {
  const rig = setup();
  for (const topic of TOPICS) {
    rig.fake.provider.script.push({ pieces: [about(topic)] });
    await rig.send(`tell me of ${topic}`);
  }
  rig.fake.provider.script = [];
  const last = () => JSON.stringify(rig.bodies().at(-1).messages);
  const sentTopics = () => TOPICS.filter((topic) => last().includes(`${topic} ${topic}`));
  const size = () =>
    rig
      .bodies()
      .at(-1)
      .messages.reduce((n: number, m: { content: string }) => n + m.content.length, 0);
  const items = async (turn = rig.fake.named("turn_begin").length) =>
    (await rig.fake.core.invoke("context_items_get", { turnId: `turn-${turn}` })) as Items;
  return { ...rig, last, sentTopics, size, items };
}
interface Item {
  itemRef: string | null;
  itemType: string;
  name: string;
  tokens: number;
  reason: string | null;
  isRestored: boolean;
}
type Items = { sent: Item[]; dropped: Item[] };
