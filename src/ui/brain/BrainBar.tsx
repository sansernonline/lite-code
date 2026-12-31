/** Mini Brain in the options menu, and its error under the message box (mockup round 23, `OPTQUICK` and `BRAIN`). */
import { useEffect } from "react";
import { appConnections } from "../connections/connections-store";
import { formatMoney, type MoneySetting } from "../chat/logic/currency";
import { useStore } from "../store";
import { findModel, type Found } from "./brain-found";
import { FUNCTION_NAMES, intentText, REASONS, SENT_HERE, wasSentHere } from "./brain-text";
import type { BrainChoice, BrainState, createBrainStore } from "./brain-store";

type Props = { brain: ReturnType<typeof createBrainStore>; chatId: string | null };

const CHOICES: { id: BrainChoice; label: string }[] = [
  { id: "on", label: "เปิด" },
  { id: "raw", label: "ส่งดิบครั้งนี้" },
  { id: "off", label: "ปิดแชตนี้" },
  { id: "allOff", label: "ปิดทั้งระบบ" },
];

function chosen({ config, chats, raw }: BrainState, key: string): BrainChoice {
  if (!config?.enabled) return "allOff";
  if (chats[key] === false) return "off";
  return raw[key] ? "raw" : "on";
}

export function BrainQuick({ brain, chatId, money, close }: Props & { money: MoneySetting; close: () => void }) {
  const state = useStore(brain.store);
  const connections = useStore(appConnections().store);
  if (!state.config) return null;
  const key = chatId ?? "new";
  const current = chosen(state, key);
  const isChosen = (id: BrainChoice) => id === current || (id === "off" && state.chats[key] === false);
  const isOn = current === "on" || current === "raw";
  const found = findModel(state.config, connections);
  const last = state.last[key];
  const { intent, rewrite } = state.config.functions;
  const isWorking = isOn && intent && !state.notice && (last ? !last.reason : found === "found");
  return (
    <>
      <h4>ตั้งได้ทันที</h4>
      <div className="oq">
        <span className="oql" id="oq-br">
          Mini Brain
        </span>
        <div className="seg" role="group" aria-labelledby="oq-br">
          {CHOICES.map((c) => (
            <button
              key={c.id}
              type="button"
              aria-pressed={isChosen(c.id)}
              // With Mini Brain off for this message there is nothing to skip.
              disabled={c.id === "raw" && (current === "off" || current === "allOff")}
              onClick={() => {
                void brain.choose(chatId, c.id);
                close();
              }}
            >
              {c.label}
            </button>
          ))}
        </div>
      </div>
      <div className="brainline">
        <span className={isWorking ? "bdot on" : "bdot"} aria-hidden="true" />
        <b>Mini Brain {isOn ? "เปิด" : "ปิด"}</b>
        <span className="bt">{lineText(state, key, found, money)}</span>
      </div>
      {isOn && intent && rewrite && chatId && state.rewriteAuto[chatId] && (
        <div className="brainline">
          <span className="bt">แชตนี้ใช้ข้อความที่ Mini Brain ปรับให้เสมอ โดยไม่ถาม</span>
          <button type="button" className="btn sm" onClick={() => void brain.setRewriteAuto(chatId, false)}>
            กลับไปถามก่อน
          </button>
        </div>
      )}
      <p className="hint">ส่งดิบครั้งนี้: ข้อความถัดไปไม่ผ่าน Mini Brain</p>
      {!state.config.enabled && <p className="hint">ตอนนี้ปิดทั้งระบบ — กด “เปิด” คือเปิดทั้งระบบและเปิดแชตนี้</p>}
    </>
  );
}

const SENT_STRAIGHT = "ข้อความจะถูกส่งตรงถึงโมเดลที่เลือก";

function lineText(state: BrainState, key: string, found: Found, money: MoneySetting) {
  const current = chosen(state, key);
  if (current === "allOff" && state.chats[key] === false)
    return `ปิดทั้งระบบ และตั้งปิดแชตนี้ไว้ด้วย — ${SENT_STRAIGHT}`;
  if (current === "off" || current === "allOff") return `ปิดอยู่ — ${SENT_STRAIGHT}`;
  if (current === "raw") return "ส่งดิบครั้งนี้ — ข้อความถัดไปไม่ผ่าน Mini Brain";
  if (!state.config?.functions.intent) return `ปิด “${FUNCTION_NAMES.intent}” ไว้ — ${SENT_STRAIGHT}`;
  const last = state.last[key];
  if (last?.reason === "cancelled") return REASONS.cancelled;
  if (last?.intent && wasSentHere(last) && !state.notice) {
    return `แยกแยะเจตนาแล้ว: ${intentText(last.intent)} · ${last.durationMs} มิลลิวินาที · ${SENT_HERE} ${formatMoney(0, money)}`;
  }
  if (found === "none") return "ไม่พบโมเดลในเครื่องที่ใช้ได้ — เลือกโมเดลได้ที่ ตัวเลือก › ตั้งค่า Mini Brain";
  if (last?.reason) return "ข้อความล่าสุดไม่ผ่าน Mini Brain — ส่งข้อความเดิมให้แล้ว";
  if (state.notice) return `Mini Brain ใช้ไม่ได้ตอนนี้ — ถ้ายังไม่กลับมา ${SENT_STRAIGHT}`;
  return found === "looking" ? "กำลังหาโมเดลในเครื่อง…" : "แยกแยะเจตนาของข้อความก่อนส่ง";
}

/** Stays in sight with the menu closed. */
export function BrainError({ brain, chatId }: Props) {
  useEffect(() => void brain.load(chatId), [brain, chatId]);
  const error = useStore(brain.store).errors[chatId ?? "new"];
  return error ? (
    <p className="note warm cnote" role="alert">
      {error}
    </p>
  ) : null;
}
