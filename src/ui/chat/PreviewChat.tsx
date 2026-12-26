/** The browser preview: the mockup's sample conversation and made-up replies, nothing stored or sent. */
import { useCallback, useRef, useState } from "react";
import type { ChatPageProps } from "./ChatPage";
import { ChatView } from "./ChatView";
import type { ModelOption } from "./Composer";
import type { ChatMessage } from "./Message";
import { newComposer, startLoop, type Mode } from "./logic/composer";
import { sendMeter } from "./logic/send-meter";
import { mockMessages, mockOptions, useMockStream } from "./mock-stream";

// Mock data copied from the mockup round 23 (HSTART, chat c1); model prices and windows are made up for the meter.
const MODELS: (ModelOption & { contextTokens: number; inputUsdMicrosPerM: number })[] = [
  { id: "sonnet5", name: "Claude Sonnet 5", contextTokens: 200_000, inputUsdMicrosPerM: 3_000_000 },
  { id: "gpt52", name: "GPT-5.2", contextTokens: 400_000, inputUsdMicrosPerM: 1_750_000 },
  { id: "qwen", name: "Qwen (ในเครื่อง)", contextTokens: 128_000, inputUsdMicrosPerM: 0 },
];
const usage = (tokensIn: number, tokensOut: number, totalMs: number, costUsdMicros: number) => ({
  tokensIn,
  tokensOut,
  estimated: false,
  ttftMs: 410,
  totalMs,
  costUsdMicros,
});
const MOCK_CONVERSATION: ChatMessage[] = [
  { id: "m1", kind: "me", time: "14:02", text: "อ่าน ./services/billing แล้วบอกว่าถ้าจะย้ายไป Rust ต้องทำอะไรบ้าง" },
  {
    id: "m2",
    kind: "ai",
    time: "14:03",
    modelLabel: "Claude Sonnet 5",
    status: "complete",
    usage: usage(1000, 1140, 10_000, 30_500),
    text: "อ่านไฟล์ 3 ไฟล์ที่คุณอนุญาตแล้ว สรุปส่วนที่ต้องย้าย: Domain layer ย้ายตรง ๆ ได้ ความเสี่ยงต่ำ · Postgres access ใช้ sqlx แทนได้ แต่ส่วน batch insert ต้องเขียนใหม่ · Stripe webhook เสี่ยงสุด เพราะตารางกันซ้ำพึ่งพฤติกรรมการยกเลิกของ Go คาดว่า 3–4 สัปดาห์ของวิศวกร 1 คน",
  },
  { id: "m3", kind: "switch", text: "สลับโมเดล Sonnet 5 → GPT-5.2 · ส่งบริบทต่อครบ 24.1k โทเค็น ไม่ตกหล่น" },
  { id: "m4", kind: "me", time: "14:05", text: "ขอความเห็นที่สอง — เห็นด้วยกับ 3–4 สัปดาห์ไหม" },
  {
    id: "m5",
    kind: "ai",
    time: "14:05",
    modelLabel: "GPT-5.2",
    status: "stream_dropped",
    usage: { ...usage(0, 50, 3000, 800), estimated: true },
    text: "เห็นด้วยโดยรวม แต่ส่วน webhook น่าจะใช้เวลามากกว่าที่ประเมิน เพราะ",
  },
];
const USED_TOKENS_IN_CONVERSATION = 24_100;
export const CONVERSATION_CHAT_ID = "c1";

const clock = () => new Date().toLocaleTimeString("th-TH", { hour: "2-digit", minute: "2-digit", hour12: false });
const REPLY: Record<Mode, string> = {
  chat: "นี่คือคำตอบตัวอย่างของต้นแบบ (ข้อความจริงมาจากโมเดลที่เลือก)",
  agent: "รับงานแล้ว จะอ่านไฟล์ก่อน แล้วขออนุญาตก่อนแก้ — ดูที่ “งานที่กำลังทำ”",
  loop: "ตั้งเป็นงานวนซ้ำแล้ว — วนจนเงื่อนไขเป็นจริง ดูผลที่ “งานที่กำลังทำ”",
};

const MOCK = mockOptions(globalThis.location?.search ?? "");

export function PreviewChat({ chatId, money, requests, textOf, askNotice, onDecide, onGo }: ChatPageProps) {
  const [messages, setMessages] = useState<ChatMessage[]>(
    MOCK ? mockMessages(MOCK) : chatId === CONVERSATION_CHAT_ID ? MOCK_CONVERSATION : [],
  );
  useMockStream(MOCK, setMessages);
  const [composer, setComposer] = useState(newComposer);
  const [draft, setDraft] = useState("");
  const [modelId, setModelId] = useState(MODELS[0].id);
  const [permId, setPermId] = useState("ask");
  const [notice, setNotice] = useState("");
  const inputRef = useRef<HTMLTextAreaElement>(null);
  const model = MODELS.find((m) => m.id === modelId) ?? MODELS[0];
  const meter = sendMeter({ draft, usedTokens: messages.length ? USED_TOKENS_IN_CONVERSATION : 0, model });

  const refuse = (message: string) => {
    setNotice(message);
    inputRef.current?.focus();
  };

  const send = () => {
    const start = startLoop(composer, draft);
    if (!start.started) return refuse(start.message);
    if (draft.trim() === "") return refuse("พิมพ์ข้อความก่อนส่ง");
    const id = String(Date.now());
    const reply: ChatMessage = {
      id: id + "r",
      kind: "ai",
      time: clock(),
      modelLabel: model.name,
      status: "complete",
      text: REPLY[composer.mode],
      usage: { ...usage(meter.tokens, 120, 3000, meter.costUsdMicros), estimated: true },
    };
    setMessages((m) => [...m, { id, kind: "me", time: clock(), text: draft.trim() }, reply]);
    setDraft("");
    setNotice("");
  };

  const retry = useCallback(
    (id: string) =>
      setMessages((all) =>
        all.map((m) =>
          m.id === id && m.kind === "ai"
            ? { ...m, status: "complete", usage: { ...usage(1000, 160, 5000, 4_000), estimated: false } }
            : m,
        ),
      ),
    [],
  );

  const useStarter = (prompt: string, mode: Mode) => {
    setDraft(prompt);
    setComposer({ ...composer, mode });
    setNotice("");
    inputRef.current?.focus();
  };

  return (
    <ChatView
      messages={messages}
      requests={requests}
      textOf={textOf}
      askNotice={askNotice}
      onDecide={onDecide}
      onGo={onGo}
      onRetry={retry}
      onStarter={useStarter}
      inputRef={inputRef}
      money={money}
      meter={meter}
      composer={{
        composer,
        onComposer: setComposer,
        draft,
        onDraft: (text) => {
          setDraft(text);
          setNotice("");
        },
        models: MODELS,
        modelId,
        onModel: setModelId,
        permId,
        onPerm: setPermId,
        notice,
        onSend: send,
        inputRef,
      }}
    />
  );
}
