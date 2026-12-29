import { useState } from "react";
import { pendingSummary } from "../../core/status/pending";
import { rowStatusText } from "../../core/status/rollup";
import type { PendingDecision, WorkStatus } from "../../core/status/models";
import { RAIL_FOOTER, type Os } from "./logic/nav";
import { shortcutLabel } from "./logic/shortcuts";
import { splitPinned, type ChatRef } from "./logic/sidebar";
import { ConnectionChip } from "./ConnectionChip";
import { BrandMark, Icon } from "./icons";
import { StatusMark } from "../status/StatusMark";
import type { ChatRow } from "./mock-data";
import type { ShellData } from "./shell-data";

type Props = {
  os: Os;
  view: string;
  chatId: string | null;
  decisions: PendingDecision[];
  /** How the last reading of `decisions` went: a count is shown only of what was read. */
  decisionsLoad: "loading" | "ready" | "failed";
  statusOf: (chatId: string) => WorkStatus;
  data: ShellData;
  onGo: (id: string) => void;
  onOpenChat: (id: string) => void;
  onMore: () => void;
  onToggleRail: () => void;
};

const OTHER_LIMIT = 5;
const WAITING: WorkStatus[] = ["awaiting_approval", "awaiting_decision"];
const TONE: Partial<Record<WorkStatus, string>> = {
  awaiting_approval: "w",
  awaiting_decision: "w",
  running: "i",
  brain_processing: "i",
  done_unseen: "g",
  failed: "f",
};

type RowProps = {
  chat: ChatRow & ChatRef;
  status: WorkStatus;
  approvals: number;
  isCurrent: boolean;
  isParent: boolean;
  onOpen: () => void;
  /** Left out where a pin would not be kept. */
  onPin?: () => void;
};

function Row({ chat, status, approvals, isCurrent, isParent, onOpen, onPin }: RowProps) {
  const word = rowStatusText(status);
  return (
    <div className="ag-rw">
      <button
        type="button"
        className="ag-row"
        data-parent={isParent || undefined}
        aria-current={isCurrent}
        title={chat.title}
        onClick={onOpen}
      >
        <StatusMark status={status} showLabel={false} />
        <span className="t">{chat.title}</span>
        {approvals > 0 && (
          <span className="ag-cnt" title={`รออนุมัติ ${approvals} คำขอ`}>
            {approvals}
          </span>
        )}
        {word && <small className={TONE[status]}>{word}</small>}
      </button>
      {onPin && (
        <button
          type="button"
          className={chat.pinned ? "ag-pinb on" : "ag-pinb"}
          aria-pressed={chat.pinned}
          aria-label={`${chat.pinned ? "เลิกปักหมุด" : "ปักหมุด"} ${chat.title}`}
          onClick={onPin}
        >
          <Icon name="pin" />
        </button>
      )}
    </div>
  );
}

export function Rail({
  os,
  view,
  chatId,
  decisions,
  decisionsLoad,
  statusOf,
  data,
  onGo,
  onOpenChat,
  onMore,
  onToggleRail,
}: Props) {
  const [pinnedIds, setPinnedIds] = useState(() => new Set(data.others.filter((c) => c.pinned).map((c) => c.id)));
  const [openProjects, setOpenProjects] = useState<Record<string, boolean>>({ billing: true, mig: true, docs: false });
  const [isShowingAll, setIsShowingAll] = useState(false);
  const [, settings] = RAIL_FOOTER;

  const withPin = (c: ChatRow): ChatRow => ({ ...c, pinned: pinnedIds.has(c.id) });
  const togglePin = (id: string) =>
    setPinnedIds((s) => {
      const next = new Set(s);
      if (!next.delete(id)) next.add(id);
      return next;
    });
  const projectChats = data.projects.flatMap((p) => p.chats);
  const { pinned, rest: unpinned } = splitPinned([...projectChats, ...data.others].map(withPin));
  const otherIds = new Set(data.others.map((c) => c.id));
  const others = unpinned.filter((c) => otherIds.has(c.id)) as ChatRow[];
  const shownOthers = isShowingAll ? others : others.slice(0, OTHER_LIMIT);
  const renderRow = (c: ChatRow) => (
    <Row
      key={c.id}
      chat={withPin(c)}
      status={statusOf(c.id)}
      approvals={pendingSummary(decisions, [c.id]).count}
      isCurrent={view === "home" && chatId === c.id}
      isParent={data.parentIds.has(c.id)}
      onOpen={() => onOpenChat(c.id)}
      onPin={data.isLive ? undefined : () => togglePin(c.id)}
    />
  );

  return (
    <nav className="rail" aria-label="เมนูหลัก">
      <div className="brand">
        <span className="mark">
          <BrandMark />
        </span>
        <h1 className="brandtxt">Lite Code</h1>
        <button
          type="button"
          className="r6-ib r6-railbtn"
          title={`ย่อ/ขยายเมนู (${shortcutLabel("rail", os)})`}
          aria-label="ย่อ/ขยายเมนู"
          onClick={onToggleRail}
        >
          <Icon name="listp" />
        </button>
      </div>
      <div className="ag-top">
        <button type="button" className="btn ag-new" onClick={() => onOpenChat("")}>
          <Icon name="plus" />
          แชตใหม่
        </button>
        <button
          type="button"
          className="r6-ib"
          title={`ค้นหาแชต หน้า หรือคำสั่ง (${shortcutLabel("palette", os)})`}
          aria-label="ค้นหาแชต หน้า หรือคำสั่ง"
          onClick={onMore}
        >
          <Icon name="srch" />
        </button>
      </div>
      <button type="button" className="ag-inbox" title="คำขอที่รออนุมัติจากทุกงาน" onClick={() => onGo("ask")}>
        <Icon name="safe" />
        รออนุมัติ
        {decisionsLoad === "ready" && <span className="n">{pendingSummary(decisions).count}</span>}
        {decisionsLoad === "failed" && <span className="n">อ่านไม่ได้</span>}
      </button>
      <div className="ag-scroll">
        {pinned.length > 0 && (
          <section aria-label="ปักหมุด">
            <p className="ag-sec">ปักหมุด</p>
            {pinned.map((c) => renderRow(c as ChatRow))}
          </section>
        )}
        {data.projects.length > 0 && (
          <section aria-label="โปรเจกต์">
            <p className="ag-sec">
              โปรเจกต์
              <button type="button" aria-label="สร้างโปรเจกต์ใหม่" title="สร้างโปรเจกต์ใหม่">
                <Icon name="plus" />
              </button>
            </p>
            {data.projects.map((p) => {
              const chats = p.chats.filter((c) => !pinnedIds.has(c.id));
              const waiting = chats.filter((c) => WAITING.includes(statusOf(c.id))).length;
              const isOpen = openProjects[p.id];
              return (
                <div key={p.id}>
                  <button
                    type="button"
                    className="ag-proj"
                    aria-expanded={isOpen}
                    onClick={() => setOpenProjects((o) => ({ ...o, [p.id]: !isOpen }))}
                  >
                    <span className="chev" aria-hidden="true" />
                    <span className="ag-pj" style={{ ["--pj" as string]: `var(${p.tone})` }}>
                      {p.initial}
                    </span>
                    <span>{p.name}</span>
                    <small>{waiting ? `รออนุมัติ ${waiting}` : chats.length}</small>
                  </button>
                  <div className="ag-kids">{chats.map(renderRow)}</div>
                </div>
              );
            })}
          </section>
        )}
        <section aria-label="แชตอื่น">
          <p className="ag-sec">แชตอื่น</p>
          {data.chatList?.load === "loading" && <p className="hint">กำลังอ่านรายการแชต…</p>}
          {data.chatList?.load === "failed" && (
            <div className="hint" role="alert">
              อ่านรายการแชตไม่ได้ — ข้อมูลยังอยู่ในเครื่อง{" "}
              <button type="button" className="btn sm" onClick={data.chatList.retry}>
                ลองอีกครั้ง
              </button>
            </div>
          )}
          {shownOthers.length === 0 && (data.chatList?.load ?? "ready") === "ready" && (
            <p className="hint">ยังไม่มีแชต</p>
          )}
          {shownOthers.map(renderRow)}
          {others.length > OTHER_LIMIT && (
            <button
              type="button"
              className="ag-row"
              aria-expanded={isShowingAll}
              onClick={() => setIsShowingAll((v) => !v)}
            >
              <span className="t more">
                {isShowingAll ? `ย่อเหลือ ${OTHER_LIMIT} รายการ` : `ดูทั้งหมด (${others.length})`}
              </span>
            </button>
          )}
        </section>
      </div>
      <div className="railfoot">
        <ConnectionChip {...data.chip} onOpen={() => onGo("conn")} />
        <button
          type="button"
          id="more-btn"
          className="nav"
          aria-haspopup="dialog"
          title="เพิ่มเติม — ทุกหน้าของแอป"
          aria-label="เพิ่มเติม"
          onClick={onMore}
        >
          <Icon name="dots" />
        </button>
        <button
          type="button"
          className="nav"
          aria-current={view === settings.id}
          title={settings.label}
          aria-label={settings.label}
          onClick={() => onGo(settings.id)}
        >
          <Icon name="gear" />
        </button>
      </div>
    </nav>
  );
}
