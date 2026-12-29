import { useState } from "react";
import { DataCard } from "../obs/DataCard";
import { PageHead } from "../shell/PageHead";
import { fxNote, parseFxRate, type Currency, type MoneySetting } from "../chat/logic/currency";
import type { Theme } from "../theme/theme";
import { useStore } from "../store";
import { setUiMode, uiMode, type UiMode } from "./ui-mode";

export const THEME_CHOICES: { id: Theme; label: string }[] = [
  { id: "light", label: "สว่าง" },
  { id: "dark", label: "มืด" },
  { id: "system", label: "ตามระบบ" },
];
const CURRENCY_CHOICES: { id: Currency; label: string }[] = [
  { id: "THB", label: "บาท (THB)" },
  { id: "USD", label: "ดอลลาร์ (USD)" },
];
const BAD_RATE = "ใส่อัตราแปลงเป็นตัวเลขที่มากกว่า 0";

type SegProps<T extends string> = {
  label: string;
  choices: { id: T; label: string }[];
  value: T;
  onPick: (id: T) => void;
};

function Seg<T extends string>({ label, choices, value, onPick }: SegProps<T>) {
  return (
    <div className="seg" role="group" aria-label={label}>
      {choices.map((c) => (
        <button key={c.id} type="button" aria-pressed={c.id === value} onClick={() => onPick(c.id)}>
          {c.label}
        </button>
      ))}
    </div>
  );
}

type Props = {
  theme: Theme;
  money: MoneySetting;
  onTheme: (theme: Theme) => void;
  onMoney: (money: MoneySetting) => void;
  onGo: (page: string) => void;
};

export function SettingsPage({ theme, money, onTheme, onMoney, onGo }: Props) {
  const [draft, setDraft] = useState(String(money.fxRate));
  const [error, setError] = useState("");
  const { mode } = useStore(uiMode);

  const commitRate = () => {
    const fxRate = parseFxRate(draft);
    if (fxRate === null) return setError(BAD_RATE);
    setError("");
    setDraft(String(fxRate));
    onMoney({ ...money, fxRate });
  };

  return (
    <>
      <PageHead page="settings" sub="หน้าตา ความเป็นส่วนตัว และที่เก็บข้อมูล" onGo={onGo} />
      <div className="col">
        <p className="sect">หน้าตาและภาษา</p>
        <div className="card">
          <div className="fields">
            <div className="fld">
              <label>ธีม</label>
              <Seg label="ธีม" choices={THEME_CHOICES} value={theme} onPick={onTheme} />
              <p className="hint">
                “ตามระบบ” เป็นค่าเริ่มต้น · ตามธีมของ Windows / macOS / Ubuntu · สลับด่วนด้วย Ctrl K แล้วพิมพ์ “ธีม” ·
                จำค่าที่เลือกไว้
              </p>
            </div>
            <div className="fld">
              <label htmlFor="ui-mode">ระดับรายละเอียด</label>
              <select id="ui-mode" className="inp" value={mode} onChange={(e) => setUiMode(e.target.value as UiMode)}>
                <option value="easy">โหมดง่าย — ซ่อนรหัสอ้างอิง</option>
                <option value="expert">โหมดผู้ชำนาญ — แสดงรหัสความต้องการ (FR) ข้างคำอธิบาย</option>
              </select>
              <p className="hint">
                เมนูและแท็บเหมือนกันทั้งสองโหมด ไม่มีหน้าไหนถูกซ่อน · สลับด่วนด้วย Ctrl K แล้วพิมพ์ “ผู้ชำนาญ”
              </p>
            </div>
          </div>
        </div>
        <DataCard />
        <details className="adv">
          <summary>
            ตั้งค่าขั้นสูง <small>สกุลเงินและอัตราแปลง</small>
          </summary>
          <div className="adv-in">
            <div className="fields">
              <div className="fld">
                <label>สกุลเงินที่แสดง</label>
                <Seg
                  label="สกุลเงิน"
                  choices={CURRENCY_CHOICES}
                  value={money.currency}
                  onPick={(currency) => onMoney({ ...money, currency })}
                />
                <p className="hint">
                  ค่าเริ่มต้นคือบาท · ผู้ให้บริการส่วนใหญ่เรียกเก็บเป็นดอลลาร์
                  ตัวเลขที่เห็นเป็นค่าประมาณตามอัตราด้านล่าง
                </p>
              </div>
              <div className="fld">
                <label htmlFor="fx-rate">อัตราแปลง (1 USD เท่ากับกี่บาท)</label>
                <input
                  id="fx-rate"
                  className="inp fx-inp"
                  inputMode="decimal"
                  value={draft}
                  aria-invalid={error !== ""}
                  aria-describedby="fx-hint"
                  onChange={(e) => setDraft(e.target.value)}
                  onBlur={commitRate}
                  onKeyDown={(e) => e.key === "Enter" && commitRate()}
                />
                {error && (
                  <p className="hint fx-error" role="alert">
                    {error}
                  </p>
                )}
                <p id="fx-hint" className="hint">
                  ใช้แสดงผลเท่านั้น ไม่ใช่ยอดเรียกเก็บจริง · ค่าเริ่มต้น 36 เป็นอัตราตัวอย่าง
                </p>
              </div>
            </div>
            <div className="fxnote" role="note">
              {fxNote(money)}
            </div>
          </div>
        </details>
      </div>
    </>
  );
}
