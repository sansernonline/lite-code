/** Which model Mini Brain uses: only those of a connection on this machine (FR-BRAIN-11). */
import { useMemo, useRef, useState } from "react";
import { flushSync } from "react-dom";
import type { BrainChange, BrainConfig, BrainModel as Listed } from "../../core/brain/brain";
import { isLocalPlace, type ModelPlace } from "../../core/providers/connections/place";
import { appConnections } from "../connections/connections-store";
import { useLoad } from "../obs/use-load";
import { useStore } from "../store";
import { isDefaultModel } from "./brain-found";

const CLOUD_REFUSED =
  "เลือกไม่ได้: สมองเล็กต้องรันในเครื่องเท่านั้น — เลือกโมเดลที่มีป้าย “ในเครื่อง” หรือ “ส่งให้ตัวรันในเครื่องนี้”";
const UNCHECKED = "เลือกไม่ได้: ตรวจไม่ได้ว่าโมเดลนี้รันในเครื่อง — เปิดหรืออัปเดต Ollama หรือ LM Studio แล้วลองใหม่";
const NO_DEFAULT =
  "ไม่พบ Ministral-3-3B ในตัวรัน (Ollama หรือ LM Studio) ที่ต่อไว้ Mini Brain จึงยังไม่ทำงาน — เลือกโมเดลในเครื่องจากรายการนี้ หรือติดตั้ง Ministral-3-3B";
const ONLY_UNCONFIRMED =
  "พบ Ministral-3-3B เฉพาะในการเชื่อมต่อที่นำเข้ามาและยังไม่ได้ยืนยัน Mini Brain จึงยังไม่ทำงาน — เลือกโมเดลจากรายการนี้ หรือทดสอบการเชื่อมต่อนั้นที่หน้า “การเชื่อมต่อ (API key)”";
const PLACES_NOT_READ = "ยืนยันไม่ได้ว่าโมเดลรันในเครื่อง — เปิดหรืออัปเดต Ollama หรือ LM Studio แล้วลองอีกครั้ง";
const PLACE_TEXT: Record<ModelPlace, string> = {
  here: "ในเครื่อง",
  runtime: "ส่งให้ตัวรันในเครื่องนี้",
  elsewhere: "เลือกไม่ได้ (คลาวด์)",
  unknown: "เลือกไม่ได้ (ยืนยันไม่ได้ว่ารันในเครื่อง)",
};
const NOT_KEPT = "บันทึกโมเดลไม่สำเร็จ — ค่าเดิมยังอยู่ ลองเลือกอีกครั้ง";
const valueOf = (connectionId: string, model: string) => `${connectionId}\n${model}`;

type Props = {
  config: BrainConfig;
  list: (models: Omit<Listed, "place">[]) => Promise<Listed[]>;
  onChange: (change: BrainChange) => Promise<void>;
  onGo: (page: string) => void;
};

export function BrainModel({ config, list, onChange, onGo }: Props) {
  const connections = appConnections();
  const state = useStore(connections.store);
  const [error, setError] = useState("");
  /** The choice the runtime is being asked about. */
  const [asked, setAsked] = useState<string | null>(null);
  const select = useRef<HTMLSelectElement>(null);
  const all = useMemo(
    () =>
      state.items.flatMap(({ id }) => {
        const models = state.models[id];
        return models?.status === "ready" ? models.list.map((m) => ({ connectionId: id, model: m.id })) : [];
      }),
    [state.items, state.models],
  );
  const found = useLoad(() => list(all), all.map((m) => valueOf(m.connectionId, m.model)).join());

  const local = state.items.filter((c) => c.dataRoute === "on_device");
  const statusOf = (status: string) => local.filter((c) => (state.models[c.id]?.status ?? "loading") === status);
  if (state.load === "failed" || found.isFailed) {
    return (
      <Problem
        text="อ่านรายการโมเดลไม่ได้"
        onRetry={() => void (state.load === "failed" ? connections.load() : found.reload())}
      />
    );
  }
  const isReading = state.load === "loading" || statusOf("loading").length > 0 || !found.data;
  if (isReading) return <p className="hint">กำลังอ่านรายการโมเดล…</p>;
  const models = found.data!;
  if (!models.some((m) => isLocalPlace(m.place))) {
    const down = statusOf("failed");
    if (down.length) {
      const names = down.map((c) => c.name).join(", ");
      return (
        <Problem
          text={`ต่อ Mini Brain ไม่ติด: อ่านโมเดลของ ${names} ไม่ได้ — ระบบส่งข้อความต้นฉบับต่อให้ตามปกติ`}
          onRetry={() => down.forEach((c) => void connections.discover(c.id))}
        />
      );
    }
    // The runtime stopped after its list was read.
    if (models.some((m) => m.place === "unknown")) return <Problem text={PLACES_NOT_READ} onRetry={found.reload} />;
    return (
      <div className="fld brainempty">
        <b>ยังไม่ได้เลือกโมเดลสำหรับ Mini Brain</b>
        <p className="hint">
          ต้องมีโมเดลเล็กในเครื่อง (เช่น LM Studio) Mini Brain จึงทำงานได้ ถ้าไม่มี ระบบยังใช้งานได้ตามปกติ
          แค่ไม่มีตัวช่วยแยกแยะเจตนา
        </p>
        <button type="button" className="btn" onClick={() => onGo("conn")}>
          เลือกโมเดลในเครื่อง
        </button>
      </div>
    );
  }

  const current = config.connectionId && config.model ? valueOf(config.connectionId, config.model) : "";
  const isListed = models.some((m) => valueOf(m.connectionId, m.model) === current);
  const defaults = models.filter((m) => isLocalPlace(m.place) && isDefaultModel(m.model));
  const hasDefault = defaults.some((m) => !config.unconfirmedConnections.includes(m.connectionId));
  const label = (m: Listed) => {
    const name = state.items.find((c) => c.id === m.connectionId)?.name;
    return `${m.model} · ${name} · ${PLACE_TEXT[m.place]}`;
  };
  const pick = async (value: string) => {
    setError("");
    setAsked(value);
    const [connectionId, model] = value.split("\n");
    try {
      await onChange(value ? { connectionId, model } : { connectionId: "" });
    } catch (failure) {
      const chosen = models.find((m) => valueOf(m.connectionId, m.model) === value);
      const refused = chosen?.place === "elsewhere" ? CLOUD_REFUSED : UNCHECKED;
      setError(failure === "brain_model_not_local" ? refused : NOT_KEPT);
    }
    flushSync(() => setAsked(null));
    // A disabled field loses the focus.
    select.current?.focus();
  };

  return (
    <div className="fld">
      <label htmlFor="brain-model">โมเดลของ Mini Brain</label>
      <select
        ref={select}
        id="brain-model"
        className="inp"
        value={asked ?? current}
        disabled={asked !== null}
        onChange={(e) => void pick(e.target.value)}
      >
        <option value="">{hasDefault ? "Ministral-3-3B (ค่าเริ่มต้น)" : "ยังไม่ได้เลือกโมเดล"}</option>
        {current && !isListed && <option value={current}>{config.model} · ไม่พบตอนนี้</option>}
        {models.map((m) => (
          <option key={valueOf(m.connectionId, m.model)} value={valueOf(m.connectionId, m.model)}>
            {label(m)}
          </option>
        ))}
      </select>
      {asked && (
        <p className="hint" role="status">
          กำลังตรวจว่าโมเดลนี้รันในเครื่องหรือไม่… (ไม่เกิน 5 วินาที)
        </p>
      )}
      {!current && !asked && !hasDefault && (
        <p className="hint fx-error">{defaults.length ? ONLY_UNCONFIRMED : NO_DEFAULT}</p>
      )}
      {error && (
        <p className="hint fx-error" role="alert">
          {error}
        </p>
      )}
      <p className="hint">เลือกได้เฉพาะโมเดลในเครื่อง — โมเดลผ่านตัวกลางหรือคลาวด์เลือกไม่ได้</p>
    </div>
  );
}

const Problem = ({ text, onRetry }: { text: string; onRetry: () => void }) => (
  <div className="note warm" role="alert">
    <p>{text}</p>
    <button type="button" className="btn sm" onClick={onRetry}>
      ลองอีกครั้ง
    </button>
  </div>
);
