/** Writes a turn's messages in the order they happen; what could not be written waits for a retry. */
import type { ContentBlock } from "../schema/content";
import type { MessageStatus } from "../schema/message";
import type { ToolOrigin } from "../tools/commands";

export type Step =
  | { kind: "answer"; round: number; blocks: ContentBlock[]; status: MessageStatus }
  | { kind: "result"; blocks: ContentBlock[]; origin: ToolOrigin };

export function createTurnLog(write: (step: Step) => Promise<void>, onError: (error: unknown) => void) {
  const queue: Step[] = [];
  let last = Promise.resolve(true);

  async function drain() {
    while (queue.length) {
      const step = queue[0];
      try {
        await write(step);
      } catch (error) {
        onError(error);
        return false;
      }
      // A newer state of the same answer may have taken its place meanwhile.
      if (queue[0] === step) queue.shift();
    }
    return true;
  }

  /** One after another, so an earlier write can never land on top of a later one. */
  const flush = () => (last = last.then(drain));

  return {
    flush,
    push(step: Step) {
      const tail = queue.at(-1);
      const isSameAnswer = tail?.kind === "answer" && step.kind === "answer" && tail.round === step.round;
      if (isSameAnswer) queue[queue.length - 1] = step;
      else queue.push(step);
      return flush();
    },
  };
}
export type TurnLog = ReturnType<typeof createTurnLog>;
