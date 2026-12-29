/** The whole plan, and what the user says about it (mockup round 23, `AG_art`). */
import { useMemo, useRef, useState, type FormEvent, type MouseEvent } from "react";
import type { PlanComment, PlanDoc } from "../../../core/chat/history";
import { readPlan } from "../../../core/plan/plan";
import { Dialog } from "../../connections/Dialog";
import { visible } from "../../tools/request-view";
import { ChatIcon } from "../chat-icons";
import { PlanText } from "./PlanText";

const MAX_QUOTE_CHARS = 200;
// As the core takes (src/core/schema/plan-doc.sql).
const MAX_COMMENT_CHARS = 4000;
const NOT_KEPT = "บันทึกความเห็นไม่สำเร็จ ข้อความที่พิมพ์ยังอยู่ — กดเพิ่มอีกครั้ง";
const NOT_DELETED = "ลบความเห็นไม่สำเร็จ — ลองอีกครั้ง";

type Props = {
  doc: PlanDoc;
  /** Nothing in this chat has changed a file. */
  isUntouched: boolean;
  onClose: () => void;
  /** `false` when it was not kept. */
  onAdd: (quote: string, text: string) => Promise<boolean>;
  onDelete: (commentId: string) => Promise<boolean>;
  /** Why it could not be sent; `null` when it was. */
  onRevise: () => string | null;
  onApprove: () => string | null;
};

type Target = { heading: string; quote: string };

function CommentForm({
  quote,
  onAdd,
  onCancel,
}: {
  quote: string;
  onAdd: (text: string) => void;
  onCancel: () => void;
}) {
  const [text, setText] = useState("");
  const submit = (event: FormEvent) => {
    event.preventDefault();
    if (text.trim()) onAdd(text);
  };
  return (
    <form
      className="plan-say"
      onSubmit={submit}
      onKeyDown={(e) => {
        if (e.key !== "Escape") return;
        // Closes this box only, not the plan.
        e.stopPropagation();
        onCancel();
      }}
    >
      <span className="q">“{visible(quote)}”</span>
      <input
        className="inp"
        aria-label="ความเห็นต่อข้อความที่เลือก"
        placeholder="ความเห็นต่อข้อความนี้"
        autoComplete="off"
        maxLength={MAX_COMMENT_CHARS}
        autoFocus
        value={text}
        onChange={(e) => setText(e.target.value)}
      />
      <button type="submit" className="btn pri sm">
        เพิ่ม
      </button>
      <button type="button" className="btn sm" onClick={onCancel}>
        ยกเลิก
      </button>
    </form>
  );
}

function Comments({ comments, onDelete }: { comments: PlanComment[]; onDelete?: (id: string) => void }) {
  if (!comments.length) return null;
  return (
    <section className="ag-cm" aria-label="ความเห็นของคุณ">
      <b>ความเห็นของคุณ ({comments.length})</b>
      {comments.map(({ id, quote, text, sentAt }) => (
        <div key={id}>
          <span className="q">“{visible(quote)}”</span>
          {text} {sentAt !== null && <span className="chip">กดส่งแล้ว</span>}{" "}
          {onDelete && (
            <button
              type="button"
              className="btn sm ghost"
              aria-label={`ลบความเห็น ${text}`}
              onClick={() => onDelete(id)}
            >
              ลบ
            </button>
          )}
        </div>
      ))}
    </section>
  );
}

/** What the user selected with the mouse, and the part it starts in. */
function selected(event: MouseEvent): Target | null {
  if ((event.target as Element).closest("form, button")) return null;
  const selection = window.getSelection();
  const quote = String(selection ?? "").trim();
  if (quote.length < 2) return null;
  const from = selection!.getRangeAt(0).startContainer;
  const part = (from instanceof Element ? from : from.parentElement)?.closest<HTMLElement>("[data-part]");
  if (!part) return null;
  const chars = [...quote];
  const isLong = chars.length > MAX_QUOTE_CHARS;
  return { heading: part.dataset.part!, quote: isLong ? `${chars.slice(0, MAX_QUOTE_CHARS).join("")}…` : quote };
}

export function PlanDrawer({ doc, isUntouched, onClose, onAdd, onDelete, onRevise, onApprove }: Props) {
  const plan = useMemo(() => readPlan(doc.bodyMd), [doc.bodyMd]);
  const [target, setTarget] = useState<Target | null>(null);
  const [error, setError] = useState("");
  const text = useRef<HTMLDivElement>(null);
  /** A second Enter before the first is kept would add the comment twice. */
  const isAdding = useRef(false);
  if (!plan) return null;

  const isOpen = doc.isLatest && doc.status === "draft";
  // What was focused is gone after each of these; the focus stays in the drawer.
  const settle = () => {
    setTarget(null);
    setError("");
    text.current?.focus();
  };
  const add = async (words: string) => {
    if (isAdding.current) return;
    isAdding.current = true;
    const isKept = await onAdd(target!.quote, words);
    isAdding.current = false;
    if (isKept) settle();
    else setError(NOT_KEPT);
  };
  const remove = async (id: string) => ((await onDelete(id)) ? settle() : setError(NOT_DELETED));
  const go = (step: () => string | null) => setError(step() ?? "");

  let state = `รุ่น ${doc.rev} เป็นรุ่นเก่า — แผนที่ใช้ได้คือรุ่นล่าสุดในแชต`;
  if (doc.status === "approved") state = `อนุมัติแล้ว · รุ่น ${doc.rev}`;
  else if (isOpen) {
    const waiting = doc.comments.length ? ` · มีความเห็น ${doc.comments.length} ข้อที่แผนนี้ยังไม่ได้ปรับตาม` : "";
    state = `รุ่น ${doc.rev}${isUntouched ? " · ยังไม่ได้แก้ไฟล์ใด" : ""}${waiting}`;
  }

  return (
    <Dialog title={visible(plan.title)} onClose={onClose} isDrawer className="ag-wide">
      {isOpen && (
        <div className="ag-dochint">
          <ChatIcon name="doc" />
          <span>ลากคลุมข้อความที่อยากให้แก้ หรือกด “แสดงความเห็น” ที่หัวข้อ — โมเดลจะปรับแผนก่อนลงมือ</span>
        </div>
      )}
      <div
        className="ag-doc"
        ref={text}
        tabIndex={-1}
        onMouseUp={isOpen ? (e) => setTarget((current) => selected(e) ?? current) : undefined}
      >
        <PlanText blocks={plan.intro} />
        {plan.sections.map(({ heading, blocks }) => (
          <section key={heading} data-part={heading} aria-label={heading}>
            <div className="plan-h">
              <h4>{heading}</h4>
              {isOpen && (
                <button
                  type="button"
                  className="btn sm ghost"
                  aria-label={`แสดงความเห็นต่อ${heading}`}
                  onClick={() => setTarget({ heading, quote: heading })}
                >
                  แสดงความเห็น
                </button>
              )}
            </div>
            <PlanText blocks={blocks} />
            {isOpen && target?.heading === heading && (
              <CommentForm quote={target.quote} onAdd={(words) => void add(words)} onCancel={settle} />
            )}
          </section>
        ))}
      </div>
      <Comments comments={doc.comments} onDelete={isOpen ? (id) => void remove(id) : undefined} />
      <div className="ag-foot">
        {error && (
          <p className="note warm" role="alert">
            {error}
          </p>
        )}
        <span className="hint">{state}</span>
        {isOpen ? (
          <>
            <button type="button" className="btn" onClick={() => go(onRevise)}>
              ส่งความเห็นให้ปรับแผน
            </button>
            <button type="button" className="btn pri" onClick={() => go(onApprove)}>
              ดำเนินการต่อ
            </button>
          </>
        ) : (
          <button type="button" className="btn" onClick={onClose}>
            ปิด
          </button>
        )}
      </div>
    </Dialog>
  );
}
