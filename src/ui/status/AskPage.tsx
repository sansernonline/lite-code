import { useState, type MouseEvent } from "react";
import { batchApprovable, pendingList, waitingSeconds } from "../../core/status/pending";
import type { PendingDecision, PendingOutcome } from "../../core/status/models";
import { Icon } from "../shell/icons";
import { PageHead } from "../shell/PageHead";
import { Loading, PartlyRead, ReadError } from "../shell/PageState";
import type { ApprovalScope } from "../../core/tools/commands";
import { LiveActions } from "../tools/LiveActions";
import { Args } from "../tools/Args";
import { ignoreRepeat, usePressGuard } from "../tools/press-guard";
import { visible } from "../tools/request-view";
import { MORE_BELOW, useMoreBelow } from "../tools/use-more-below";
import { formatWait, RequestDetail, RequestWhy, RISK_LABEL, riskText, useNow } from "../tools/RequestDetail";
import { useFocusNext } from "../tools/use-focus-next";
import type { AskText, Notice } from "./ask-data";
import { BatchDialog } from "./BatchDialog";

type Props = {
  decisions: PendingDecision[];
  load: "loading" | "ready" | "failed";
  onReload: () => void;
  notice: Notice[];
  textOf: (id: string) => AskText;
  onDecide: (id: string, outcome: PendingOutcome, scope?: ApprovalScope) => void;
  onApproveMany: (ids: string[]) => void;
  onDecideMany: (ids: string[], outcome: PendingOutcome) => void;
  onGo: (id: string) => void;
};

const NO_BATCH = "ไม่มีคำขอความเสี่ยงระดับ 1 ที่อนุมัติรวมได้ — ที่เหลือต้องอ่านและตอบทีละรายการ";

const SIGN_CLASS = { "+": "add", "-": "del", " ": "" };
function Diff({ files }: { files: NonNullable<AskText["files"]> }) {
  return (
    <>
      {files.map((f) => (
        <div key={f.path} className="r5-diff">
          <div className="r5-dp">
            <span className="mono">{f.path}</span>
            <span className="hint">
              +{f.lines.filter(([s]) => s === "+").length} −{f.lines.filter(([s]) => s === "-").length}
            </span>
          </div>
          {f.lines.map(([sign, line], n) => (
            <div key={n} className={`dl ${SIGN_CLASS[sign]}`}>
              <span>{sign === "-" ? "−" : sign}</span>
              {line}
            </div>
          ))}
        </div>
      ))}
    </>
  );
}

type RequestProps = { p: PendingDecision; text: AskText; now: number; spot: string; onDecide: Props["onDecide"] };

function Request({ p, text, now, spot, onDecide }: RequestProps) {
  const { boxRef, onScroll, isMore } = useMoreBelow<HTMLPreElement>();
  const isHard = p.risk >= 3;
  return (
    <article className={isHard ? "apv r5-hard" : "apv"} aria-label={text.title} data-request={p.id} tabIndex={-1}>
      <div className="ah">
        <Icon name="ask" />
        <b>{text.title}</b>
        <span className="hint">ขอโดย {text.agent}</span>
        <span className="hint r5-wait">{formatWait(waitingSeconds(p, now))}</span>
        <span className={isHard ? "chip r" : "chip"}>ความเสี่ยง {RISK_LABEL[p.risk]}</span>
      </div>
      <div className="ab">
        {text.say && <p>{text.say}</p>}
        {text.request ? (
          <RequestDetail request={text.request} argsBox={{ boxRef, onScroll }} />
        ) : text.files ? (
          <Diff files={text.files} />
        ) : (
          <pre className="pre">{text.body}</pre>
        )}
        <RequestWhy why={text.why} request={text.request} />
        <p className="hint">มาจากงาน: {text.job}</p>
      </div>
      <div className="af">
        {isMore && <span className="chip w">{MORE_BELOW}</span>}
        {text.request ? (
          <LiveActions request={text.request} job={text.job} spot={spot} onDecide={onDecide} />
        ) : (
          <>
            <button type="button" className="btn sm" onClick={() => onDecide(p.id, "allow")}>
              อนุญาตครั้งนี้
            </button>
            <button type="button" className="btn sm danger" onClick={() => onDecide(p.id, "deny")}>
              ไม่อนุญาต
            </button>
          </>
        )}
      </div>
    </article>
  );
}

function WriteContent({ content }: { content: unknown }) {
  const { boxRef, onScroll, isMore } = useMoreBelow<HTMLPreElement>();
  return (
    <>
      <Args args={{ content }} boxRef={boxRef} onScroll={onScroll} />
      {isMore && <span className="chip w">{MORE_BELOW}</span>}
    </>
  );
}

type Dialog = { kind: "batch" | "allow-writes" | "deny-writes"; ids: string[]; leftOut?: string };

const NO_WRITE_BATCH = "ไม่มีคำขอเขียนที่อนุมัติรวมได้ — ต้องอ่านและตอบทีละรายการ";

/** D161: what "อนุมัติทั้งชุด" may take, and why the rest stays. */
function safeWrites(writes: PendingDecision[]) {
  const outside = writes.filter((p) => p.touchesOutsideFolder).length;
  const safe = writes.filter((p) => !p.touchesOutsideFolder && p.risk <= 2);
  const hard = writes.length - outside - safe.length;
  const why = [outside && `หลังอ่านเนื้อหาภายนอก ${outside}`, hard && `ความเสี่ยงสูง ${hard}`].filter(Boolean);
  const leftOut = why.length ? `ไม่รวม ${outside + hard} รายการ (${why.join(" · ")}) — ตอบทีละรายการ` : "";
  return { ids: safe.map((p) => p.id), leftOut };
}

export function AskPage(props: Props) {
  const { decisions, load, onReload, notice, textOf, onDecide, onApproveMany, onDecideMany, onGo } = props;
  const now = useNow();
  const [dialog, setDialog] = useState<Dialog | null>(null);
  const [batchMessage, setBatchMessage] = useState("");
  const list = pendingList(decisions);
  const writes = list.filter((p) => p.kind === "write_approval");
  // One request core holds writes one file.
  const writeFiles = writes.reduce((n, p) => n + (textOf(p.id).files?.length ?? 1), 0);
  const focusNext = useFocusNext(list.map((p) => p.id));
  const decideAndMoveOn: Props["onDecide"] = (id, outcome, scope) => {
    focusNext(id);
    onDecide(id, outcome, scope);
  };

  const openBatch = () => {
    const ids = batchApprovable(decisions).map((p) => p.id);
    setBatchMessage(ids.length ? "" : NO_BATCH);
    if (ids.length) setDialog({ kind: "batch", ids });
  };
  const openWrites = () => {
    const { ids, leftOut } = safeWrites(writes);
    setBatchMessage(ids.length ? "" : NO_WRITE_BATCH);
    if (ids.length) setDialog({ kind: "allow-writes", ids, leftOut });
  };
  // Only what was listed when the box opened, and is still waiting.
  const boxIds = dialog?.ids.filter((id) => list.some((p) => p.id === id)) ?? [];
  const confirm = () => {
    if (!dialog) return;
    if (dialog.kind === "batch") onApproveMany(boxIds);
    else onDecideMany(boxIds, dialog.kind === "allow-writes" ? "allow" : "deny");
    setDialog(null);
  };
  const writeItem = (id: string) => {
    const { title, job, request } = textOf(id);
    if (!request) return { id, title, sub: job };
    const sub = `แชต “${job}” · ${riskText(request)}`;
    const { content } = request.args as { content?: unknown };
    return { id, title: visible(request.target), sub, detail: <WriteContent content={content} /> };
  };
  const dialogProps = (d: Dialog) => {
    if (d.kind === "batch")
      return {
        title: `อนุมัติครั้งเดียว ${boxIds.length} รายการ ความเสี่ยงระดับ 1?`,
        intro: (
          <>
            รายการที่จะอนุมัติ (ทำงานทันทีหลังกดยืนยัน) · <b>ไม่รวม</b>
            คำขอที่แตะไฟล์นอกโฟลเดอร์ที่อนุญาตหรือใช้เครือข่าย
          </>
        ),
        items: boxIds.map((id) => {
          const { title, job, request } = textOf(id);
          return { id, title: request ? visible(request.title) : title, sub: job };
        }),
        confirmLabel: `อนุมัติ ${boxIds.length} รายการ`,
      };
    const isAllow = d.kind === "allow-writes";
    const files = boxIds.reduce((n, id) => n + (textOf(id).files?.length ?? 1), 0);
    const listed = `${boxIds.length} คำขอ · ${files} ไฟล์ · เฉพาะคำขอเขียนไฟล์ ไม่รวมคำสั่งเชลล์`;
    return {
      title: isAllow ? "อนุมัติคิวการเขียนทั้งชุด" : "ปฏิเสธคิวการเขียนทั้งชุด",
      intro: d.leftOut ? `${listed} · ${d.leftOut}` : listed,
      items: boxIds.map(writeItem),
      confirmLabel: isAllow ? "อนุมัติทั้งชุด" : "ปฏิเสธทั้งชุด",
      isDanger: !isAllow,
    };
  };

  const [first] = list;
  const { accepts, notReady } = usePressGuard(first?.id ?? "");
  // A hard request is read where it is, never approved from the top of the page.
  const isFirstHard = !!first && !!textOf(first.id).request && first.risk >= 3;
  const onFirst = (event: MouseEvent) => {
    if (isFirstHard) return document.querySelector<HTMLElement>(`[data-request="${first.id}"]`)?.focus();
    if (textOf(first.id).request && !accepts(event)) return;
    decideAndMoveOn(first.id, "allow");
  };

  return (
    <>
      <PageHead page="ask" sub="งานหยุดรอคำตอบ — อ่านแล้วกดอนุญาตหรือไม่อนุญาต" onGo={onGo}>
        {list.length > 0 ? (
          <button
            type="button"
            className="btn pri"
            aria-disabled={!isFirstHard && textOf(first.id).request ? notReady : undefined}
            onClick={onFirst}
            onKeyDown={ignoreRepeat}
          >
            {isFirstHard ? "ดูคำขอแรก" : "อนุญาตคำขอแรก"}
          </button>
        ) : (
          <button type="button" className="btn pri" onClick={() => onGo("run")}>
            ดูงานที่ทำอยู่
          </button>
        )}
      </PageHead>
      <div className="col">
        <div className="askstack" role="status">
          {[...notice, ...(batchMessage ? [{ text: batchMessage, isQuiet: false }] : [])].map(({ text, isQuiet }) => (
            <p key={text} className={isQuiet ? "note" : "note warm"}>
              {text}
            </p>
          ))}
        </div>
        {list.length > 0 && load === "failed" && <PartlyRead what="คำขอล่าสุด" onRetry={onReload} />}
        {list.length === 0 && load === "loading" ? (
          <Loading />
        ) : list.length === 0 && load === "failed" ? (
          <ReadError
            title="อ่านคำขอไม่ได้"
            text="งานที่รอคำตอบยังหยุดรออยู่ ไม่มีอะไรถูกอนุญาตเอง ลองอีกครั้ง"
            onRetry={onReload}
            onGo={onGo}
          />
        ) : list.length === 0 ? (
          <div className="note">
            <b>ไม่มีอะไรรอคุณอยู่</b> — ตอบครบแล้ว งานที่เหลือเดินต่อได้เอง จะมาเรียกอีกครั้งเมื่อต้องขออนุญาต
          </div>
        ) : (
          <>
            <p className="note warm">
              มี {list.length} คำขอที่งานหยุดรออยู่ — ตอบแล้วงานเดินต่อทันที ไม่ตอบก็ไม่มีอะไรเกิดขึ้น
            </p>
            {writes.length > 0 && (
              <div className="r5-wq">
                <div>
                  <b>คิวการเขียนที่รออนุมัติ</b>
                  <small>
                    {writes.length} คำขอ · {writeFiles} ไฟล์ · จาก{" "}
                    {[...new Set(writes.map((p) => textOf(p.id).agent.split(" · ")[0]))].join(", ")}
                  </small>
                </div>
                <span className="spacer" />
                <button type="button" className="btn sm ghost" onClick={openWrites}>
                  อนุมัติทั้งชุด
                </button>
                <button
                  type="button"
                  className="btn sm danger"
                  onClick={() => setDialog({ kind: "deny-writes", ids: writes.map((p) => p.id) })}
                >
                  ปฏิเสธทั้งชุด
                </button>
              </div>
            )}
            {list.map((p, i) => (
              <Request
                key={p.id}
                p={p}
                text={textOf(p.id)}
                now={now}
                spot={`${p.id} ${i} ${notice.length}`}
                onDecide={decideAndMoveOn}
              />
            ))}
            <div className="askbatch">
              <button type="button" className="btn" onClick={openBatch}>
                อนุมัติทั้งหมดที่ความเสี่ยงระดับ 1
              </button>
              <span className="hint">เฉพาะระดับ 1 · จะแสดงรายการให้ดูก่อนกดยืนยัน</span>
            </div>
          </>
        )}
        {dialog && boxIds.length > 0 && (
          <BatchDialog {...dialogProps(dialog)} onCancel={() => setDialog(null)} onConfirm={confirm} />
        )}
      </div>
    </>
  );
}
