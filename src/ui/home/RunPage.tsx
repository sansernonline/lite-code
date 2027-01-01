/** "งานที่กำลังทำ": one card per chat, saying whose turn it is. It draws only what the stores push. */
import { useState, type ReactNode } from "react";
import type { QueueCount } from "../../core/chat/queue";
import type { WorkStatus } from "../../core/status/models";
import { liveCore } from "../app-source";
import { appChats } from "../chat/live/chat-store";
import type { ChatIntent } from "../chat/ChatPage";
import { QueueChip } from "../chat/queue/QueueChip";
import { Dialog } from "../connections/Dialog";
import { PageHead } from "../shell/PageHead";
import { Empty, Loading, PartlyRead, ReadError } from "../shell/PageState";
import { StatusMark } from "../status/StatusMark";
import { useStore } from "../store";
import { titleOf } from "../tools/RequestDetail";
import { jobsOf, queuedOnly, sampleJobs, type Job } from "./run-view";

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

function JobCard({ job, queued, ...actions }: CardActions & { job: Job; queued?: QueueCount }) {
  const { title, status, round, say, also } = job;
  const tone = TONES[status] ?? "wait";
  return (
    <article className={`job j-${tone}`} aria-label={title}>
      <div className="jh">
        <div>
          <b>{title}</b> <QueueChip count={queued} />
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

type Queued = ReturnType<typeof queuedOnly>;

function QueuedChats({ chats, onOpenChat }: Pick<Props, "onOpenChat"> & { chats: Queued }) {
  return (
    <section className="card r12-cq" aria-label="แชตที่มีคิวรออยู่">
      <b>แชตที่มีคิวรออยู่</b>
      {chats.map(({ chatId, title, count }) => (
        <div className="row" key={chatId}>
          <span>{title}</span>
          <QueueChip count={count} />
          {count.paused && <span className="hint">ถึงตาคุณ — กด “ทำต่อคิว” ในแชต</span>}
          <span className="spacer" />
          <button
            type="button"
            className="btn sm ghost"
            aria-label={`เปิดแชต ${title}`}
            onClick={() => onOpenChat(chatId)}
          >
            เปิดแชต
          </button>
        </div>
      ))}
    </section>
  );
}

const NoJob = ({ onGo }: Pick<Props, "onGo">) => (
  <Empty
    title="ยังไม่มีงานที่ทำอยู่"
    text="งานที่สั่งไว้จะมาโผล่ที่นี่ พร้อมบอกว่าถึงตาใคร"
    action={{ label: "ไปที่แชต", onAct: () => onGo("home") }}
  />
);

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
  const { counts, countsLoad } = useStore(chats.queue.store);
  const [stopping, setStopping] = useState<Job | null>(null);
  const requests = pending.map((p) => ({ conversationId: p.conversationId, title: titleOf(p) }));
  const jobs = jobsOf(list.items, rounds, requests);
  const queued = queuedOnly(list.items, jobs, counts);
  const isEmpty = !jobs.length && !queued.length;
  const isListFailed = list.load === "failed";
  const isFailed = isListFailed || countsLoad === "failed";
  const reread = () => {
    void chats.loadList();
    void chats.queue.loadCounts();
  };
  const stop = () => {
    chats.stop(stopping!.chatId);
    setStopping(null);
  };

  const body = () => {
    if (isEmpty && isFailed)
      return (
        <ReadError
          title="อ่านสถานะงานไม่ได้"
          text="งานที่กำลังทำไม่ได้หยุดไปด้วย — แค่หน้านี้อ่านสถานะล่าสุดไม่ได้ ลองอีกครั้ง หรือดูจากหน้า “ประวัติงาน”"
          onRetry={reread}
          onGo={onGo}
        />
      );
    if (isEmpty && (list.load === "loading" || countsLoad === "loading")) return <Loading />;
    if (isEmpty) return <NoJob onGo={onGo} />;
    return (
      <>
        {queued.length > 0 && <QueuedChats chats={queued} onOpenChat={onOpenChat} />}
        {jobs.map((job) => (
          <JobCard
            key={job.chatId}
            job={job}
            queued={counts[job.chatId]}
            onGo={onGo}
            onOpenChat={onOpenChat}
            onStop={setStopping}
          />
        ))}
      </>
    );
  };

  return (
    <Frame onGo={onGo}>
      {!isEmpty && isFailed && <PartlyRead what={isListFailed ? "รายชื่อแชต" : "คิวที่รออยู่"} onRetry={reread} />}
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
      {!jobs.length && <NoJob onGo={onGo} />}
    </Frame>
  );
}

export const RunPage = liveCore() ? LiveRun : PreviewRun;
