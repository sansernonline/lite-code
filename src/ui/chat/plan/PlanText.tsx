/** The words of a plan. They come from a model: drawn as text, never as markup. */
import type { PlanBlock } from "../../../core/plan/plan";
import { visible } from "../../tools/request-view";

const Inline = ({ text }: { text: string }) =>
  visible(text)
    .split(/(`[^`\n]+`|\*\*[^*\n]+\*\*)/)
    .map((part, i) => {
      // Every second piece is one the pattern caught.
      if (i % 2 === 0) return part;
      if (part.startsWith("`")) return <code key={i}>{part.slice(1, -1)}</code>;
      return <b key={i}>{part.slice(2, -2)}</b>;
    });

function Block({ block }: { block: PlanBlock }) {
  if (block.kind === "code") return <pre className="pre">{visible(block.text)}</pre>;
  if (block.kind === "text") {
    return (
      <p>
        <Inline text={block.text} />
      </p>
    );
  }
  const items = block.items.map((item, i) => (
    <li key={i}>
      <Inline text={item} />
    </li>
  ));
  return block.start === null ? <ul>{items}</ul> : <ol start={block.start}>{items}</ol>;
}

export const PlanText = ({ blocks }: { blocks: PlanBlock[] }) =>
  blocks.map((block, i) => <Block key={i} block={block} />);
