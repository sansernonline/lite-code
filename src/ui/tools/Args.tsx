/** A call's arguments, in full and scrollable. */
import type { Ref } from "react";
import { argEntries } from "./request-view";

type Props = { args: unknown; boxRef?: Ref<HTMLPreElement>; onScroll?: () => void };

export const Args = ({ args, boxRef, onScroll }: Props) => (
  <pre className="pre r14-scroll" tabIndex={0} aria-label="อาร์กิวเมนต์ทั้งหมด" ref={boxRef} onScroll={onScroll}>
    {argEntries(args).map(([name, value]) => (
      <div key={name} className="r14-arg">
        <b>{name}</b>
        <div>{value}</div>
      </div>
    ))}
  </pre>
);
