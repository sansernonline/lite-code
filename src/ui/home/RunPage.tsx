/** "งานที่กำลังทำ": one card per chat, saying whose turn it is. It draws only what the stores push. */
import { useState, type ReactNode } from "react";
import type { WorkStatus } from "../../core/status/models";
import { liveCore } from "../app-source";
import { appChats } from "../chat/live/chat-store";
import type { ChatIntent } from "../chat/ChatPage";
import { Dialog } from "../connections/Dialog";
import { Icon } from "../shell/icons";
import { PageHead } from "../shell/PageHead";
import { StatusMark } from "../status/StatusMark";
import { useStore } from "../store";
import { titleOf } from "../tools/RequestDetail";
import { jobsOf, sampleJobs, type Job } from "./run-view";

type Props = {
  /** The sample chats and their status; the app reads its own stores. */
  chats: readonly { id: string; title: string }[];
  statusOf: (chatId: string) => WorkStatus;
  onGo: (page: string) => void;
  onOpenChat: (id: string, intent?: ChatIntent) => void;
};

type CardActions = Pick<Props, "onGo" | "onOpenChat"> & { onStop: (job: Job) => void };

const clock = (ms: number) => new Date(ms).toLocaleTimeString("th-TH", { hour: "2-digit", minute: "2-digit" });

const TONES: Partial<Record<WorkStatus, "live" | "done">> = {
  running: "live",
  brain_processing: "live",
  queued: "live",
  done_unseen: "done",
  done_with_notes: "done",
  idle: "done",
};
// Moving: the machine is at work. Still: it is the user's turn.
const DOTS = { live: "pulse", done: "done", wait: "still" };

function JobButtons({ job, onGo, onOpenChat, onStop }: CardActions & { job: Job }) {
  const { chatId, status, round } = job;
  const isWaiting = status === "awaiting_approval";
  const open = (intent?: ChatIntent) => () => onOpenChat(chatId, intent);
  return (
    <div className="row">
      {isWaiting && (
        <button type="button" className="btn sm" onClick={() => onGo("ask")}>
          ไปตอบคำขอ
        </button>
      )}
      {!isWaiting && round?.retryLabel && (
        <button type="button" className="btn sm" onClick={open("retry")}>
          {round.retryLabel}
        </button>
      )}
      {!isWaiting && (round?.state === "failed" || round?.retryLabel) && (
        <button type="button" className="btn sm ghost" onClick={open("model")}>
          เลือกโมเดลอื่น
        </button>
      )}
      <button type="button" className="btn sm ghost" onClick={open()}>
        เปิดแชต
      </button>
      {round?.state === "running" && (
        <button type="button" className="btn sm danger" onClick={() => onStop(job)}>
          หยุดงานนี้
        </button>
      )}
    </div>
  );
}

function JobCard({ job, ...actions }: CardActions & { job: Job }) {
  const { title, status, round, say, also } = job;
  const tone = TONES[status] ?? "wait";
  return (
    <article className={`job j-${tone}`} aria-label={title}>
      <div className="jh">
        <div>
          <b>{title}</b>
          <div className="narr">
            <span className={DOTS[tone]} aria-hidden="true" />
            <span>{say}</span>
          </div>
          {also && <p className="jalso">{also}</p>}
        </div>
        <div className="spacer" />
        {status !== "idle" && <StatusMark status={status} />}
      </div>
      {round && (
        <div className="jmeta">
          <span>{round.modelLabel}</span>
          <span>บัญชี {round.account}</span>
          <span>เริ่ม {clock(round.startedAt)}</span>
          {round.endedAt && <span>จบ {clock(round.endedAt)}</span>}
        </div>
      )}
      <JobButtons job={job} {...actions} />
    </article>
  );
}

function Empty({ onGo }: Pick<Props, "onGo">) {
  return (
    <div className="r14-empty">
      <span className="ic">
        <Icon name="spark" />
      </span>
      <b>ยังไม่มีงานที่ทำอยู่</b>
      <p>งานที่สั่งไว้จะมาโผล่ที่นี่ พร้อมบอกว่าถึงตาใคร</p>
      <button type="button" className="btn sm" onClick={() => onGo("home")}>
        ไปที่แชต
      </button>
    </div>
  );
}

const Loading = () => (
  <div aria-busy="true">
    {[1, 2, 3].map((n) => (
      <div key={n} className="job">
        <div className="skel" style={{ width: "46%" }} />
        <div className="skel" style={{ width: "70%", marginTop: 12 }} />
      </div>
    ))}
    <p className="hint">กำลังอ่านข้อมูล…</p>
  </div>
);

function ReadError({ onRetry, onGo }: Pick<Props, "onGo"> & { onRetry: () => void }) {
  return (
    <div className="err" role="alert">
      <b>อ่านสถานะงานไม่ได้</b>
      <p>งานที่กำลังทำไม่ได้หยุดไปด้วย — แค่หน้านี้อ่านสถานะล่าสุดไม่ได้ ลองอีกครั้ง หรือดูจากหน้า “ประวัติงาน”</p>
      <div className="row">
        <button type="button" className="btn sm" onClick={onRetry}>
          ลองอีกครั้ง
        </button>
        <button type="button" className="btn sm ghost" onClick={() => onGo("home")}>
          กลับไปหน้าแรก
        </button>
      </div>
    </div>
  );
}

const Frame = ({ onGo, children }: Pick<Props, "onGo"> & { children: ReactNode }) => (
  <>
    <PageHead page="run" sub="ขยับ = เครื่องกำลังทำ · นิ่ง = ถึงตาคุณ" onGo={onGo} />
    <div className="col">{children}</div>
  </>
);

function LiveRun({ onGo, onOpenChat }: Props) {
  const chats = appChats();
  const { list, rounds } = useStore(chats.store);
  const { pending } = useStore(chats.tools.store);
  const [stopping, setStopping] = useState<Job | null>(null);
  const requests = pending.map((p) => ({ conversationId: p.conversationId, title: titleOf(p) }));
  const jobs = jobsOf(list.items, rounds, requests);
  const stop = () => {
    chats.stop(stopping!.chatId);
    setStopping(null);
  };

  const body = () => {
    if (!jobs.length && list.load === "loading") return <Loading />;
    if (!jobs.length && list.load === "failed") return <ReadError onRetry={() => void chats.loadList()} onGo={onGo} />;
    if (!jobs.length) return <Empty onGo={onGo} />;
    return jobs.map((job) => (
      <JobCard key={job.chatId} job={job} onGo={onGo} onOpenChat={onOpenChat} onStop={setStopping} />
    ));
  };

  return (
    <Frame onGo={onGo}>
      {jobs.length > 0 && list.load === "failed" && (
        <div className="note warm" role="alert">
          ส่วนหนึ่งของหน้านี้อ่านไม่ได้ตอนนี้ (รายชื่อแชต) — ส่วนที่เหลือใช้ได้ตามปกติ{" "}
          <button type="button" className="btn sm" onClick={() => void chats.loadList()}>
            ลองอ่านอีกครั้ง
          </button>
        </div>
      )}
      {body()}
      {stopping && (
        <Dialog title="หยุดงานนี้?" onClose={() => setStopping(null)}>
          <p>
            งาน “{stopping.title}” จะหยุดที่ขั้นปัจจุบัน <b>สิ่งที่ทำไปแล้วยังอยู่ครบ</b>{" "}
            ไฟล์ที่เขียนไปแล้วไม่ถูกย้อนคืน
          </p>
          <div className="batch-actions">
            <button type="button" className="btn ghost" autoFocus onClick={() => setStopping(null)}>
              ยกเลิก
            </button>
            <button type="button" className="btn danger" onClick={stop}>
              หยุดงานนี้
            </button>
          </div>
        </Dialog>
      )}
    </Frame>
  );
}

/** Stands in for an account that cannot be reached until spend is read for real (D187, TC-EASE-023). */
const isSpendUnread = () => new URLSearchParams(window.location.search).get("mock") === "spend";

function PreviewRun({ chats, statusOf, onGo, onOpenChat }: Props) {
  const jobs = sampleJobs(chats, statusOf);
  return (
    <Frame onGo={onGo}>
      {isSpendUnread() && (
        <div className="note warm" role="alert">
          <p>
            อ่านยอดค่าใช้จ่ายไม่ได้ เพราะต่อบัญชี yolo1 ไม่ติด — งานที่กำลังทำไม่กระทบ แค่ตัวเลขค่าใช้จ่ายยังไม่อัปเดต
            ลองเชื่อมอีกครั้ง หรือดูจากหน้า “ประวัติงาน” แทน
          </p>
          <button type="button" className="btn sm ghost" onClick={() => onGo("hist")}>
            ดูจากหน้า “ประวัติงาน”
          </button>
        </div>
      )}
      {jobs.map((job) => (
        <JobCard key={job.chatId} job={job} onGo={onGo} onOpenChat={onOpenChat} onStop={() => {}} />
      ))}
      {!jobs.length && <Empty onGo={onGo} />}
    </Frame>
  );
}

export const RunPage = liveCore() ? LiveRun : PreviewRun;
