/** The choices of one request in the app (TC-TOOL-007, 019). Nothing here switches all questions off. */
import { useState } from "react";
import type { PendingOutcome } from "../../core/status/models";
import type { ApprovalScope, PendingRequest } from "../../core/tools/commands";
import { Dialog } from "../connections/Dialog";
import { usePressGuard, ignoreRepeat } from "./press-guard";
import { ALWAYS_REFUSED, scopesOf, nameOf, toolLabel } from "./request-view";
import { RuleDrawer } from "./RuleDrawer";

type Props = {
  request: PendingRequest;
  /** The chat the request came from. */
  job: string;
  /** Where on the page these buttons are now; see `usePressGuard`. */
  spot: string;
  onDecide: (id: string, outcome: PendingOutcome, scope?: ApprovalScope) => void;
};

export function LiveActions({ request, job, spot, onDecide }: Props) {
  const [open, setOpen] = useState<"this_run" | "always" | "rules" | null>(null);
  const { isHard, isOnceOnly, canAlways } = scopesOf(request);
  const tool = nameOf(request.toolKey);
  const { accepts, notReady } = usePressGuard(spot);
  const close = () => setOpen(null);
  const allow = (scope: ApprovalScope) => {
    close();
    onDecide(request.pendingId, "allow", scope);
  };
  // A path or command rule never covers a program the model wrote (core `gate`).
  // The fetch is itself outside content, so "this run" would cover nothing after it.
  const isWeb = tool === "web";
  const scopes = isWeb ? "ครั้งเดียว · เสมอสำหรับเครื่องมือนี้" : "ครั้งเดียว · ตลอดรอบนี้ · เสมอสำหรับเครื่องมือนี้";
  const takesRule = tool === "fs_write" || tool === "shell";

  const onPress = (act: () => void) => (event: React.MouseEvent) => accepts(event) && act();
  const once = request.outside
    ? "คำขอนี้ตามหลังเนื้อหาภายนอก จึงอนุญาตได้ทีละครั้ง"
    : isHard
      ? "ระดับนี้อนุญาตได้ทีละครั้ง — ปิดการถามไม่ได้"
      : "Mini Brain ยับยั้งแชตหรือคำสั่งนี้ไว้ จึงอนุญาตได้ทีละครั้ง";

  return (
    <span className="r14-acts" onKeyDown={ignoreRepeat}>
      <button type="button" className="btn sm" aria-disabled={notReady} onClick={onPress(() => allow("this_call"))}>
        อนุญาตครั้งเดียว
      </button>
      {!isOnceOnly && (
        <>
          {!isWeb && (
            <button
              type="button"
              className="btn sm"
              aria-disabled={notReady}
              onClick={onPress(() => setOpen("this_run"))}
            >
              อนุญาตตลอดรอบนี้
            </button>
          )}
          <button type="button" className="btn sm" aria-disabled={notReady} onClick={onPress(() => setOpen("always"))}>
            อนุญาตเสมอสำหรับเครื่องมือนี้
          </button>
        </>
      )}
      <button
        type="button"
        className="btn sm danger"
        aria-disabled={notReady}
        onClick={onPress(() => onDecide(request.pendingId, "deny"))}
      >
        ไม่อนุญาต
      </button>
      {!isOnceOnly && takesRule && (
        <button type="button" className="btn sm" aria-disabled={notReady} onClick={onPress(() => setOpen("rules"))}>
          ไม่ต้องถามเส้นทางนี้อีก
        </button>
      )}
      <span className="hint r14-scope">{isOnceOnly ? once : scopes}</span>
      {open === "this_run" && (
        <Confirm title="อนุญาตตลอดรอบนี้" onCancel={close} onOk={() => allow("this_run")}>
          จะไม่ถามซ้ำสำหรับเครื่องมือ <b>{toolLabel(tool)}</b> ในงาน “{job}” จนกว่ารอบนี้จะจบ — งานอื่นยังถามเหมือนเดิม
          · ถ้าแชตอ่านเนื้อหาภายนอกหลังจากนี้ จะถามใหม่
        </Confirm>
      )}
      {open === "always" && canAlways && (
        <Confirm title="อนุญาตเสมอสำหรับเครื่องมือนี้" onCancel={close} onOk={() => allow("always_for_tool")}>
          จะไม่ถามอีกสำหรับเครื่องมือ <b>{toolLabel(tool)}</b>
          {isWeb ? "" : " ทุกแชต"} — ยกเลิกได้ที่ “กฎอนุญาตคำสั่ง”
          {isWeb && " · ใช้ได้เฉพาะแชตที่ยังไม่ได้อ่านเนื้อหาภายนอก เมื่อแชตอ่านแล้ว รวมถึงหน้าที่เปิดนี้ จะถามใหม่"}
        </Confirm>
      )}
      {open === "always" && !canAlways && (
        <Confirm
          title="อนุญาตเสมอไม่ได้"
          okLabel="ไม่ต้องถามเส้นทางนี้อีก"
          onCancel={close}
          onOk={() => setOpen("rules")}
        >
          {ALWAYS_REFUSED}
        </Confirm>
      )}
      {open === "rules" && <RuleDrawer onClose={close} />}
    </span>
  );
}

type ConfirmProps = {
  title: string;
  okLabel?: string;
  isDanger?: boolean;
  onCancel: () => void;
  onOk: () => void;
  children: React.ReactNode;
};

export function Confirm({ title, okLabel = "ตกลง", isDanger, onCancel, onOk, children }: ConfirmProps) {
  return (
    <Dialog title={title} onClose={onCancel}>
      <p>{children}</p>
      <div className="batch-actions">
        <button type="button" className="btn ghost" autoFocus onClick={onCancel}>
          ยกเลิก
        </button>
        <button
          type="button"
          className={isDanger ? "btn pri danger-solid" : "btn pri"}
          onClick={(e) => e.detail <= 1 && onOk()}
        >
          {okLabel}
        </button>
      </div>
    </Dialog>
  );
}
