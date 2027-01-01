/** The messages waiting above the box (FR-QUEUE-01, 03), as the mockup's `R12_QUEUE`. */
import { useEffect, useRef, useState, type DragEvent, type KeyboardEvent } from "react";
import type { PauseReason, Queue, QueueItem } from "../../../core/chat/queue";
import { ChatIcon } from "../chat-icons";

const WHY: Record<PauseReason, string> = {
  user: "คุณกดหยุดคิวไว้",
  turn_failed: "รอบก่อนหน้าล้มเหลว — ตรวจผลแล้วกด ทำต่อคิว",
  user_stopped: "คุณกดหยุดรอบก่อนหน้า",
  emergency_stop: "คุณกดหยุดทุกงาน",
  route_unavailable:
    "ส่งรายการถัดไปด้วยโมเดลของมันไม่ได้ตอนนี้ (โมเดลหรือการเชื่อมต่อใช้ไม่ได้ หรือแชตนี้ให้ใช้เฉพาะในเครื่อง) — แก้แล้วกด ทำต่อคิว หรือลบแล้วเข้าคิวใหม่ด้วยโมเดลอื่น",
  app_restarted: "แอปเพิ่งเปิดใหม่ จึงยังไม่ส่งเอง",
  send_interrupted: "แอปปิดระหว่างส่งรายการล่าสุด — ข้อความนั้นอยู่ในแชตแล้ว ตรวจก่อน ระบบไม่ส่งซ้ำเอง",
  permission_changed: "เงื่อนไขการขออนุญาตของรายการถัดไปไม่ตรงกับที่ระบบใช้ตอนนี้ จึงยังไม่ส่ง — ลบแล้วเข้าคิวใหม่",
  needs_compaction: "ข้อความเก่ายาวเกินโมเดลของรายการถัดไป — กด ทำต่อคิว แล้วเลือกว่าจะสรุปย่อหรือไม่",
  not_sent: "ส่งรายการถัดไปไม่สำเร็จ — ดูข้อความแจ้งใต้ช่องพิมพ์ แล้วกด ทำต่อคิว",
  imported: "รายการนี้มาจากไฟล์ที่นำเข้า ตรวจก่อนกด ทำต่อคิว",
};
/** Core refuses past this (store/queue.rs); here it is only shown. */
const MAX_QUEUED = 20;
const MODES = { chat: "ถามตอบ", agent: "วางแผนก่อนทำ" };
const LEVELS = { ask_always: "ถามทุกครั้ง", balanced: "สมดุล", allowed_folders: "ปล่อยในโฟลเดอร์" };

export interface QueueActions {
  onEdit: (item: QueueItem, text: string) => Promise<string | null>;
  onRemove: (itemId: string) => Promise<string | null>;
  /** `to` counts among the items that wait. */
  onMove: (itemId: string, to: number) => Promise<string | null>;
  onPause: () => Promise<string | null>;
  onResume: () => void;
}

type Props = QueueActions & {
  queue: Queue | undefined;
  /** What the waiting items are estimated to cost. */
  cost?: { text: string; words: string } | null;
  /** A turn of this chat is running. */
  isAnswering: boolean;
  /** The next item is on its way. */
  isGoing: boolean;
  /** It waits for the user: a request to allow, or a choice of words. */
  waitingFor?: "approval" | "words";
};

const WAITING = {
  approval: "มีคำขออนุญาตรออยู่ในรอบนี้ — คิวไม่หยุด แต่รอจนรอบนี้จบแล้วจึงส่งรายการถัดไป",
  words: "รอบนี้รอคุณเลือกถ้อยคำ — คิวไม่หยุด แต่รอจนรอบนี้จบแล้วจึงส่งรายการถัดไป",
};

export function QueuePanel({ queue, cost, isAnswering, isGoing, waitingFor, ...actions }: Props) {
  const [editing, setEditing] = useState<{ itemId: string; text: string }>();
  const [said, setSaid] = useState("");
  /** Why the last change was refused, where it is seen. */
  const [problem, setProblem] = useState("");
  const [drag, setDrag] = useState<{ id: string; over?: string; isAfter?: boolean }>();
  const list = useRef<HTMLOListElement>(null);
  /** The item that keeps the keyboard after the list is read again. */
  const focused = useRef<string>(undefined);
  const items = queue?.items ?? [];

  useEffect(() => {
    const id = focused.current;
    if (!id || editing) return;
    focused.current = undefined;
    list.current?.querySelector<HTMLElement>(`[data-id="${id}"]`)?.focus();
  }, [queue, editing]);
  const isEmpty = !items.length && !editing;
  useEffect(() => {
    if (isEmpty) setProblem("");
  }, [isEmpty]);

  if (!queue || (!items.length && !queue.paused && !editing && !problem)) return null;
  const waiting = items.filter((i) => i.status === "queued");
  // With nothing running and nothing on its way, the waiting items need the user.
  const isIdle = !isAnswering && !isGoing && waiting.length > 0;
  const isHeld = queue.paused || isIdle;
  /** The item being edited went, or is going, before it was saved. */
  const isEditLost = !!editing && !waiting.some((i) => i.itemId === editing.itemId);

  const report = (refused: string | null, done: string) => {
    setProblem(refused ?? "");
    setSaid(refused ? "" : done);
  };
  const told = async (change: Promise<string | null>, done: string) => report(await change, done);
  const stopEditing = () => {
    setEditing(undefined);
    setProblem("");
  };
  /** Not while the words of an edit that came too late are still shown: they are kept nowhere else. */
  const startEditing = ({ itemId, text }: QueueItem) => {
    if (!isEditLost) setEditing({ itemId, text });
  };
  const move = (item: QueueItem, to: number) => {
    const from = waiting.indexOf(item);
    const at = Math.max(0, Math.min(to, waiting.length - 1));
    if (from < 0 || at === from) return;
    focused.current = item.itemId;
    const place = at + 1 + (items.length - waiting.length);
    void told(actions.onMove(item.itemId, at), `ย้ายไปลำดับที่ ${place} จาก ${items.length}`);
  };
  const remove = (item: QueueItem) => {
    focused.current = items.find((i) => i !== item && i.status === "queued")?.itemId;
    void told(actions.onRemove(item.itemId), "ลบออกจากคิวแล้ว");
  };
  const save = async (item: QueueItem) => {
    const text = editing!.text.trim();
    if (!text) return setProblem("ข้อความว่างเข้าคิวไม่ได้");
    const refused = await actions.onEdit(item, text);
    report(refused, "แก้ข้อความในคิวแล้ว");
    // A refused edit keeps the box and its words.
    if (refused) return;
    focused.current = item.itemId;
    setEditing(undefined);
  };
  const onKeyDown = (e: KeyboardEvent, item: QueueItem) => {
    // Keys of the buttons and of the edit box are theirs.
    if (e.target !== e.currentTarget || item.status !== "queued") return;
    if (e.altKey && (e.key === "ArrowUp" || e.key === "ArrowDown")) {
      e.preventDefault();
      move(item, waiting.indexOf(item) + (e.key === "ArrowUp" ? -1 : 1));
    } else if (e.key === "Delete") {
      e.preventDefault();
      remove(item);
    } else if (e.key === "F2" || e.key === "Enter") {
      e.preventDefault();
      startEditing(item);
    }
  };
  const onDragOver = (e: DragEvent, item: QueueItem) => {
    if (!drag || item.status !== "queued") return;
    e.preventDefault();
    const box = e.currentTarget.getBoundingClientRect();
    setDrag({ id: drag.id, over: item.itemId, isAfter: e.clientY > box.top + box.height / 2 });
  };
  const onDrop = (e: DragEvent) => {
    e.preventDefault();
    const moved = waiting.find((i) => i.itemId === drag?.id);
    const others = waiting.filter((i) => i !== moved);
    const at = others.findIndex((i) => i.itemId === drag?.over);
    if (moved && at >= 0) move(moved, at + (drag!.isAfter ? 1 : 0));
    setDrag(undefined);
  };
  const markOf = (id: string) => {
    if (drag?.id === id) return " q-drag";
    if (drag?.over !== id) return "";
    return drag.isAfter ? " q-after" : " q-before";
  };

  return (
    <section className={queue.paused ? "r12q paused" : "r12q"} aria-label="คิวข้อความของแชตนี้">
      <div className="r12q-h">
        <span className="r12q-ti">
          <ChatIcon name="queue" />
          <b>
            คิว {waiting.length}/{MAX_QUEUED}
            {items.length > waiting.length && ` · กำลังส่ง ${items.length - waiting.length}`}
            {items.length >= MAX_QUEUED && " · เต็ม"}
          </b>
        </span>
        {cost && (
          <span className="r12q-cost" title={cost.words}>
            {cost.text}
            <span className="vh"> — {cost.words}</span>
          </span>
        )}
        <span className="spacer" />
        {waiting.length > 0 && !isHeld && (
          <button
            type="button"
            className="btn ghost sm"
            title="หยุดคิวชั่วคราว — รายการค้างไว้ ไม่ส่งต่อจนกว่ากดทำต่อ"
            onClick={() => void told(actions.onPause(), "หยุดคิวแล้ว")}
          >
            หยุดคิว
          </button>
        )}
      </div>
      {isHeld && (
        <div className="r12q-why" role="alert">
          <span>
            <b>{queue.paused ? "คิวหยุด:" : "หยุดไว้:"}</b>{" "}
            {queue.pauseReason ? WHY[queue.pauseReason] : "ยังไม่ได้ส่ง — กด ทำต่อคิว เมื่อพร้อม"}
          </span>
          <button type="button" className="btn sm" onClick={actions.onResume}>
            ทำต่อคิว
          </button>
        </div>
      )}
      {isEditLost && (
        <div className="r12q-why" role="alert">
          <span>
            รายการที่กำลังแก้ถูกส่งไปแล้วหรือไม่อยู่ในคิวแล้ว จึงไม่ได้แก้ — ข้อความที่คุณพิมพ์ยังอยู่ คัดลอกได้
          </span>
          <input className="inp r12q-ed" readOnly value={editing.text} aria-label="ข้อความที่แก้ไว้" />
          <button type="button" className="btn sm" onClick={stopEditing}>
            ปิด
          </button>
        </div>
      )}
      {problem && !isEditLost && (
        <p className="r12q-why" role="alert">
          {problem}
        </p>
      )}
      {waitingFor && items.length > 0 && <p className="hint r12q-ap">{WAITING[waitingFor]}</p>}
      {items.length > 0 && (
        <ol className="r12q-l" ref={list} aria-label="รายการในคิว — ลาก หรือ Alt + ↑/↓ เพื่อเรียงลำดับ">
          {items.map((item, at) => {
            const isLocked = item.status === "sending";
            const isEdited = editing?.itemId === item.itemId && !isLocked;
            const n = at + 1;
            return (
              <li
                key={item.itemId}
                data-id={item.itemId}
                className={`r12q-i${isLocked ? " lock" : ""}${markOf(item.itemId)}`}
                tabIndex={0}
                draggable={!isLocked && !isEdited}
                aria-label={`รายการที่ ${n} จาก ${items.length}: ${item.text} — ${
                  isLocked ? "กำลังส่ง แก้ไม่ได้" : "Alt + ลูกศรขึ้นลงเพื่อย้าย"
                }`}
                onKeyDown={(e) => onKeyDown(e, item)}
                onDragStart={(e) => {
                  e.dataTransfer.effectAllowed = "move";
                  e.dataTransfer.setData("text/plain", "queue");
                  setDrag({ id: item.itemId });
                }}
                onDragOver={(e) => onDragOver(e, item)}
                onDrop={onDrop}
                onDragEnd={() => setDrag(undefined)}
              >
                <span className="r12q-g" aria-hidden="true">
                  ⠿
                </span>
                <span className="r12q-n" aria-hidden="true">
                  {n}
                </span>
                <span className="r12q-m">
                  {isEdited ? (
                    <input
                      className="inp r12q-ed"
                      autoFocus
                      value={editing.text}
                      aria-label={`แก้ข้อความรายการที่ ${n}`}
                      onChange={(e) => setEditing({ itemId: item.itemId, text: e.target.value })}
                      onKeyDown={(e) => {
                        if (e.key === "Enter") void save(item);
                        if (e.key === "Escape") {
                          e.stopPropagation();
                          focused.current = item.itemId;
                          stopEditing();
                        }
                      }}
                    />
                  ) : (
                    <span className="r12q-t">{item.text}</span>
                  )}
                  <span className="r12q-c">
                    <span className="chip k">{item.modelLabel}</span>
                    <span className="chip">{MODES[item.mode]}</span>
                    <span className="chip">ระวัง: {LEVELS[item.cautionLevel]}</span>
                    {item.isRaw && <span className="chip">ส่งดิบ</span>}
                  </span>
                </span>
                <span className="r12q-b">
                  {isEdited ? (
                    <>
                      <button type="button" className="btn sm" onClick={() => void save(item)}>
                        บันทึก
                      </button>
                      <button type="button" className="btn ghost sm" onClick={stopEditing}>
                        ยกเลิก
                      </button>
                    </>
                  ) : (
                    <>
                      {isLocked && <span className="chip">กำลังส่ง · แก้ไม่ได้</span>}
                      <button
                        type="button"
                        className="r12q-ib"
                        title={isLocked ? "กำลังส่ง แก้ไม่ได้" : "แก้"}
                        aria-label={`แก้รายการที่ ${n}`}
                        disabled={isLocked || isEditLost}
                        onClick={() => startEditing(item)}
                      >
                        ✎
                      </button>
                      <button
                        type="button"
                        className="r12q-ib"
                        title={isLocked ? "กำลังส่ง ลบไม่ได้" : "ลบออกจากคิว"}
                        aria-label={`ลบรายการที่ ${n} ออกจากคิว`}
                        disabled={isLocked}
                        onClick={() => remove(item)}
                      >
                        ×
                      </button>
                    </>
                  )}
                </span>
              </li>
            );
          })}
        </ol>
      )}
      {items.length > 0 && (
        <p className="hint r12q-ft">ส่งทีละรายการเมื่อรอบก่อนจบ (เข้าก่อนออกก่อน) · ลาก หรือ Alt + ↑/↓ เพื่อเรียง</p>
      )}
      <span className="vh" role="status">
        {said}
      </span>
    </section>
  );
}
