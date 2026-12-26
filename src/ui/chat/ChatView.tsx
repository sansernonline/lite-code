/** The chat page as drawn: the thread or the starters, and the composer. Where the messages come from is not its job. */
import { useCallback, useEffect, useRef, type ComponentProps, type ReactNode, type RefObject } from "react";
import { ApprovalCard } from "../status/ApprovalCard";
import { Composer } from "./Composer";
import { Message, type ChatMessage } from "./Message";
import { ChatIcon } from "./chat-icons";
import type { Mode } from "./logic/composer";
import type { MoneySetting } from "./logic/currency";
import { sendEstimate, type SendEstimate } from "./send-estimate";
import type { Notice } from "../status/ask-data";

const STARTERS: { title: string; hint: string; prompt: string; mode: Mode }[] = [
  {
    title: "ถามอะไรก็ได้",
    hint: "ถามเหมือนคุยกับคน เช่น อธิบายเรื่องที่ไม่เข้าใจ",
    prompt: "อธิบายความต่างของ PostgreSQL กับ MySQL ให้คนที่ไม่ใช่โปรแกรมเมอร์เข้าใจ",
    mode: "chat",
  },
  {
    title: "แก้บั๊กจากข้อความ error",
    hint: "วาง error แล้วให้ไล่หาสาเหตุ ขออนุญาตก่อนแก้ไฟล์",
    prompt: "ระบบขึ้น error ตอนกดบันทึกใบเสนอราคา ไล่หาสาเหตุในโค้ดแล้วเสนอวิธีแก้",
    mode: "agent",
  },
  {
    title: "สรุปเอกสารในโฟลเดอร์",
    hint: "อ่านไฟล์ทั้งโฟลเดอร์ สรุปเป็นรายงานหนึ่งหน้า",
    prompt: "อ่านไฟล์ทุกไฟล์ใน @docs/ แล้วสรุปเป็นรายงานหนึ่งหน้า พร้อมอ้างอิงว่ามาจากไฟล์ไหน",
    mode: "agent",
  },
];
// Scrolling up to read stops the thread from following an arriving answer.
const FOLLOW_PX = 120;

type Props = {
  messages: ChatMessage[];
  requests: ComponentProps<typeof ApprovalCard>["requests"];
  textOf: ComponentProps<typeof ApprovalCard>["textOf"];
  askNotice: Notice[];
  onDecide: ComponentProps<typeof ApprovalCard>["onDecide"];
  onGo: (page: string) => void;
  onRetry: (id: string) => void;
  onStarter: (prompt: string, mode: Mode) => void;
  /** What stands between the user and sending, above the composer. */
  banner?: ReactNode;
  composer: ComponentProps<typeof Composer>;
  money: MoneySetting;
  meter: SendEstimate;
  inputRef: RefObject<HTMLTextAreaElement | null>;
};

export function ChatView({
  messages,
  requests,
  textOf,
  askNotice,
  onDecide,
  onGo,
  onRetry,
  onStarter,
  banner,
  composer,
  money,
  meter,
}: Props) {
  const threadRef = useRef<HTMLDivElement>(null);
  // One function for the life of the page, so a redraw does not redraw every bubble.
  const latestGo = useRef(onGo);
  latestGo.current = onGo;
  const goFromMessage = useCallback((page: string) => latestGo.current(page), []);
  // The app can only chat so far; the preview shows the other modes too.
  const starters = composer.isPreview === false ? STARTERS.filter((s) => s.mode === "chat") : STARTERS;
  const scrollDown = () => threadRef.current?.scrollTo({ top: threadRef.current.scrollHeight });
  const last = messages.at(-1);
  const arriving = last?.kind === "ai" && last.status === "streaming" ? last.text.length : 0;

  const { tokens, contextPct, costUsdMicros } = meter;

  useEffect(() => sendEstimate.set({ tokens, contextPct, costUsdMicros }), [tokens, contextPct, costUsdMicros]);
  useEffect(() => {
    scrollDown();
  }, [messages.length, requests.length]);
  useEffect(() => {
    const thread = threadRef.current;
    if (thread && thread.scrollHeight - thread.scrollTop - thread.clientHeight < FOLLOW_PX) scrollDown();
  }, [arriving]);

  return (
    <section className="chat" aria-label="แชต">
      {messages.length === 0 && requests.length === 0 ? (
        <div className="hbody">
          <div className="hempty">
            <span className="ic">
              <ChatIcon name="spark" />
            </span>
            <h2>
              วันนี้<span className="wow-g">อยากให้ช่วยอะไร</span>
            </h2>
            <p>พิมพ์ที่ช่องด้านล่างได้เลย หรือเริ่มจากตัวอย่าง{starters.length === 3 ? "สามข้อ" : ""}นี้</p>
            <div className="hstart">
              {starters.map((s) => (
                <button key={s.title} type="button" onClick={() => onStarter(s.prompt, s.mode)}>
                  <b>{s.title}</b>
                  <small>{s.hint}</small>
                </button>
              ))}
            </div>
          </div>
        </div>
      ) : (
        <div className="thread" tabIndex={0} aria-label="ข้อความในแชต" ref={threadRef}>
          {messages.map((m) => (
            <Message key={m.id} message={m} money={money} onRetry={onRetry} onGo={goFromMessage} />
          ))}
          <ApprovalCard requests={requests} textOf={textOf} onDecide={onDecide} onGo={onGo} />
          {askNotice.map(({ text, isQuiet }) => (
            <p key={text} className={isQuiet ? "note" : "note warm"} role="status">
              {text}
            </p>
          ))}
        </div>
      )}
      {banner}
      <Composer {...composer} />
    </section>
  );
}
