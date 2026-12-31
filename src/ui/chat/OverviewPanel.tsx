import { useEffect, useState } from "react";
import { appObs } from "../obs/app-obs";
import { ChatDetail } from "../obs/ChatDetail";
import { costSummary } from "../obs/CostTable";
import { USAGE_RECORDED } from "../../core/obs/record";
import { contextUse } from "../../core/context/ledger/ledger";
import { TRACE_SAVED } from "../../core/obs/store";
import { useLoad, useReloadOn } from "../obs/use-load";
import { formatMoney, type MoneySetting } from "./logic/currency";
import { sendEstimate } from "./send-estimate";
import { useStore } from "../store";
import { STATUS_CATALOG } from "../../core/status/catalog";
import type { WorkStatus } from "../../core/status/models";
import { Icon } from "../shell/icons";
import { StatusMark } from "../status/StatusMark";
import { ChatIcon, type ChatIconName } from "./chat-icons";

export type OverviewState = "closed" | "open" | "mini";

const KEY = "ui.overview";

// Stored text is outside input: anything unreadable means closed (the mockup default).
const load = (): OverviewState => {
  const saved = localStorage.getItem(KEY);
  return saved === "open" || saved === "mini" ? saved : "closed";
};

export function useOverviewState(): [OverviewState, (next: (s: OverviewState) => OverviewState) => void] {
  const [state, setState] = useState(load);
  useEffect(() => localStorage.setItem(KEY, state), [state]);
  return [state, setState];
}

// Mock data in the shape of API conversation_overview_get; values from the mockup round 23 (plan not yet approved).
const OVERVIEW = {
  docs: [
    { id: "plan", title: "แผนการแก้", detail: "รุ่น 1 · 5 ขั้น · แก้ 4 ไฟล์", chip: "รอคุณตรวจ" },
    { id: "tasks", title: "รายการงาน", detail: "0 จาก 5 · เริ่มหลังอนุมัติแผน" },
    { id: "summary", title: "สรุปผลงาน", detail: "ยังไม่มี", isDisabled: true },
  ],
  subagents: [
    { id: "W1", label: "W1 · ย้าย domain layer", status: "queued" as WorkStatus },
    { id: "W3", label: "W3 · Stripe webhook", status: "queued" as WorkStatus },
  ],
};
const DOC_ICON: Record<string, ChatIconName> = { plan: "doc", tasks: "queue", summary: "spark" };

type RowProps = {
  icon: ChatIconName;
  title: string;
  detail: string;
  chip?: string;
  isDisabled?: boolean;
  onClick?: () => void;
};

function Row({ icon, title, detail, chip, isDisabled, onClick }: RowProps) {
  return (
    <button type="button" className="ag-li" aria-disabled={isDisabled || undefined} onClick={onClick}>
      <ChatIcon name={icon} />
      <span>
        <b>{title}</b>
        <small>{detail}</small>
      </span>
      {chip && <span className="chip w">{chip}</span>}
    </button>
  );
}

const percentText = (percent: number | null) => {
  if (percent === null) return "—";
  return `${percent < 10 ? Number(percent.toFixed(1)) : Math.round(percent)}%`;
};

function Ring({ percent }: { percent: number }) {
  const circumference = 2 * Math.PI * 9;
  const arc = (circumference * Math.min(Math.max(percent, 2), 100)) / 100;
  return (
    <svg width="24" height="24" viewBox="0 0 24 24" aria-hidden="true">
      <circle cx="12" cy="12" r="9" fill="none" stroke="var(--surface-3)" strokeWidth="3" />
      <circle
        cx="12"
        cy="12"
        r="9"
        fill="none"
        stroke="var(--accent)"
        strokeWidth="3"
        strokeLinecap="round"
        strokeDasharray={`${arc.toFixed(1)} ${circumference.toFixed(1)}`}
        transform="rotate(-90 12 12)"
      />
    </svg>
  );
}

export type PausedTask = { notice?: string; onResume: () => void };

type Props = {
  chatId: string;
  money: MoneySetting;
  state: Exclude<OverviewState, "closed">;
  hasWork: boolean;
  /** In the app: no figure or count that nothing measured. */
  isLive: boolean;
  paused?: PausedTask;
  shortcut: string;
  onState: (next: OverviewState) => void;
  onGo: (page: string) => void;
};

export function OverviewPanel({ chatId, money, state, hasWork, isLive, paused, shortcut, onState, onGo }: Props) {
  const [isDetail, setIsDetail] = useState(false);
  // Read again on each open of the detail view, so it never shows a figure from before the last message.
  const cost = useLoad(() => appObs().costByModel(chatId), `${chatId} ${isDetail}`);
  const traces = useLoad(() => appObs().traces(chatId), chatId);
  const next = useStore(sendEstimate);
  const lastUse = contextUse(traces.data ?? []);
  const window = next.model?.window;
  // Of the latest question; not known when it is not known how much the model takes.
  const usedPct = next.contextPct ?? (window && lastUse.isSent ? (lastUse.total / window) * 100 : null);
  useReloadOn(USAGE_RECORDED, cost.reload);
  useReloadOn(TRACE_SAVED, cost.reload);
  useReloadOn(TRACE_SAVED, traces.reload);
  if (state === "mini") {
    return (
      <aside className="hins insmini" aria-label="แผงภาพรวม (ย่อ)">
        <button
          type="button"
          className="r6-ib"
          title="ขยายแผงภาพรวม"
          aria-label="ขยายแผงภาพรวม"
          onClick={() => onState("open")}
        >
          <Icon name="panel" />
        </button>
      </aside>
    );
  }
  const total = costSummary(cost.data, money);
  if (isDetail) {
    return (
      <aside className="hins ag-ov" aria-label="ภาพรวม">
        <div className="insh">
          <button type="button" className="btn sm ghost" onClick={() => setIsDetail(false)}>
            ‹ ภาพรวม
          </button>
          <b>รายละเอียด</b>
        </div>
        <ChatDetail chatId={chatId} money={money} models={cost.data} isFailed={cost.isFailed} onGo={onGo} />
      </aside>
    );
  }
  return (
    <aside className="hins ag-ov" aria-label="ภาพรวม">
      <div className="insh">
        <b>ภาพรวม</b>
        <span className="kbd">{shortcut}</span>
        <button
          type="button"
          className="r6-ib"
          title="ย่อแผงภาพรวม"
          aria-label="ย่อแผงภาพรวม"
          onClick={() => onState("mini")}
        >
          <Icon name="panel" />
        </button>
      </div>
      {hasWork ? (
        <>
          <div className="ag-launch">
            <Row icon="eye" title="ตรวจการแก้ไข" detail="ยังไม่มี — รอคุณอนุมัติแผน" isDisabled />
            <Row icon="out" title="ไฟล์ของโปรเจกต์" detail="billing-service" onClick={() => onGo("out")} />
            <Row icon="clip" title="เทอร์มินัล" detail="ยังไม่ได้รันคำสั่ง" isDisabled />
          </div>
          <p className="ag-sec">เอกสารของงาน</p>
          <div className="ag-launch">
            {OVERVIEW.docs.map((d) => (
              <Row
                key={d.id}
                icon={DOC_ICON[d.id]}
                title={d.title}
                detail={d.detail}
                chip={d.chip}
                isDisabled={d.isDisabled}
              />
            ))}
          </div>
          <p className="ag-sec">ผู้ช่วยย่อย</p>
          <div className="ag-launch">
            {OVERVIEW.subagents.map((a) => (
              <Row
                key={a.id}
                icon="work"
                title={a.label}
                detail={STATUS_CATALOG[a.status].label}
                onClick={() => onGo("run")}
              />
            ))}
          </div>
        </>
      ) : paused ? (
        <>
          <p className="ag-sec">งานของแชตนี้</p>
          <div className="ag-task">
            <StatusMark status="paused" />
            <button type="button" className="btn sm" onClick={paused.onResume}>
              ทำต่อ
            </button>
          </div>
          {paused.notice && (
            <p className="note warm" role="status">
              {paused.notice}
            </p>
          )}
        </>
      ) : (
        <>
          <p className="hint ag-empty">
            แชตนี้ยังไม่มีงานที่แตะไฟล์ — เลือกโหมด <b>วางแผนก่อนทำ</b> ที่ช่องพิมพ์ แล้วแผน รายการงาน
            และไฟล์ที่ถูกแก้จะมาอยู่ที่นี่
          </p>
          <div className="ag-launch">
            <Row icon="out" title="ไฟล์ที่ได้" detail="ผลงานจากทุกแชต" onClick={() => onGo("out")} />
            <Row icon="loop" title="งานที่กำลังทำ" detail={isLive ? "ดูรายการ" : "2 งาน"} onClick={() => onGo("run")} />
          </div>
        </>
      )}
      <div className="ag-ctx">
        <Ring percent={usedPct ?? 0} />
        <span>
          บริบท {percentText(usedPct)} · {total.text}
          {total.hint && <small className="ag-unknown">{total.hint}</small>}
          {next.tokens > 0 && (
            <small className="ag-unknown">
              ส่งรอบนี้ {next.costUsdMicros === null ? "ไม่ทราบราคา" : `≈ ${formatMoney(next.costUsdMicros, money)}`} ·{" "}
              <span className="ag-nowrap">ร่างนี้ ≈ {next.tokens} โทเค็น</span>
            </small>
          )}
        </span>
        <button type="button" className="btn sm ghost" onClick={() => setIsDetail(true)}>
          รายละเอียด
        </button>
      </div>
    </aside>
  );
}
