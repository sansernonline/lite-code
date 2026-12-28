/** Under and beside the message box (mockup round 23, `OPTQUICK` and `BRAIN`). */
import { useEffect } from "react";
import { appConnections } from "../connections/connections-store";
import { formatMoney, type MoneySetting } from "../chat/logic/currency";
import { usePopup } from "../chat/Picker";
import { useStore } from "../store";
import { findModel, type Found } from "./brain-found";
import { intentText, REASONS, SENT_HERE, wasSentHere } from "./brain-text";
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

export function BrainOptions({ brain, chatId, onGo }: Props & { onGo: (page: string) => void }) {
  const state = useStore(brain.store);
  const { isOpen, setIsOpen, close, box, trigger, onKeyDown } = usePopup();
  useEffect(() => void brain.load(chatId), [brain, chatId]);
  if (!state.config) return null;
  const key = chatId ?? "new";
  const current = chosen(state, key);
  const isChosen = (id: BrainChoice) => id === current || (id === "off" && state.chats[key] === false);
  return (
    <div className="cwrap brainwrap" ref={box} onKeyDown={onKeyDown}>
      <button
        ref={trigger}
        type="button"
        className="btn ghost ag-pill"
        aria-haspopup="dialog"
        aria-expanded={isOpen}
        aria-label="ตัวเลือกเพิ่มเติม"
        title="ตัวเลือกเพิ่มเติม"
        onClick={() => setIsOpen((o) => !o)}
      >
        ⋯ ตัวเลือก
      </button>
      {isOpen && (
        <div className="cpop brainpop" role="dialog" aria-label="ตัวเลือกเพิ่มเติม">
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
          <p className="hint">ส่งดิบครั้งนี้: ข้อความถัดไปไม่ผ่าน Mini Brain</p>
          {!state.config.enabled && <p className="hint">ตอนนี้ปิดทั้งระบบ — กด “เปิด” คือเปิดทั้งระบบและเปิดแชตนี้</p>}
          <button type="button" className="ag-mi" onClick={() => onGo("brain")}>
            <span>
              <b>ตั้งค่า Mini Brain</b>
              <small>โมเดล เวลารอ และหน้าที่ของ Mini Brain</small>
            </span>
          </button>
        </div>
      )}
    </div>
  );
}

const SENT_STRAIGHT = "ข้อความจะถูกส่งตรงถึงโมเดลที่เลือก";

function lineText(state: BrainState, key: string, found: Found, money: MoneySetting) {
  const current = chosen(state, key);
  if (current === "allOff" && state.chats[key] === false)
    return `ปิดทั้งระบบ และตั้งปิดแชตนี้ไว้ด้วย — ${SENT_STRAIGHT}`;
  if (current === "off" || current === "allOff") return `ปิดอยู่ — ${SENT_STRAIGHT}`;
  if (current === "raw") return "ส่งดิบครั้งนี้ — ข้อความถัดไปไม่ผ่าน Mini Brain";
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

export function BrainLine({ brain, chatId, money }: Props & { money: MoneySetting }) {
  const state = useStore(brain.store);
  const connections = useStore(appConnections().store);
  if (!state.config) return null;
  const key = chatId ?? "new";
  const current = chosen(state, key);
  const isOn = current === "on" || current === "raw";
  const found = findModel(state.config, connections);
  const last = state.last[key];
  const isWorking = isOn && !state.notice && (last ? !last.reason : found === "found");
  return (
    <>
      <div className="brainline">
        <span className={isWorking ? "bdot on" : "bdot"} aria-hidden="true" />
        <b>Mini Brain {isOn ? "เปิด" : "ปิด"}</b>
        <span className="bt">{lineText(state, key, found, money)}</span>
        <span className="hint">ปิด/ส่งดิบ: ตัวเลือก</span>
      </div>
      {state.errors[key] && (
        <p className="note warm cnote" role="alert">
          {state.errors[key]}
        </p>
      )}
    </>
  );
}
