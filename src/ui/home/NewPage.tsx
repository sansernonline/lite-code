/** "เลือกแผนงานก่อนเริ่ม": the prompt, the style of work, its steps and what to expect (FR-EASE-02, 04). */
import { useEffect, useId, useRef, useState } from "react";
import type { MoneySetting } from "../chat/logic/currency";
import { Picker } from "../chat/Picker";
import { Icon } from "../shell/icons";
import { PageHead } from "../shell/PageHead";
import { Figures } from "./Figures";
import { StepEditor } from "./StepEditor";
import { STYLES, type StyleId } from "./styles";
import { changePlan, PICK_GONE, usePlan, type Plan } from "./use-plan";

const STYLE_ICONS = { fast: "fast", balanced: "bal", deep: "srch", local: "local" } as const;

const STARTERS: { title: string; hint: string; prompt?: string; why?: string }[] = [
  {
    title: "แก้บั๊กจากข้อความ error",
    hint: "วางข้อความ error แล้วให้ไล่หาสาเหตุและเสนอวิธีแก้",
    prompt: "ระบบขึ้น error ตอนกดบันทึกใบเสนอราคา ไล่หาสาเหตุในโค้ดแล้วเสนอวิธีแก้ให้ดูก่อน",
  },
  {
    title: "สรุปเอกสารในโฟลเดอร์",
    hint: "อ่านไฟล์ทั้งโฟลเดอร์แล้วสรุปเป็นรายงานหนึ่งหน้า",
    prompt: "อ่านไฟล์ทุกไฟล์ในโฟลเดอร์ docs แล้วสรุปเป็นรายงานหนึ่งหน้า พร้อมอ้างอิงว่าข้อไหนมาจากไฟล์ไหน",
  },
  { title: "เทียบคำตอบหลายโมเดล", hint: "ถามคำถามเดียวกันหลายโมเดลแล้ววางเทียบกัน", why: "ตอนนี้ถามได้ทีละโมเดล" },
  {
    title: "ทำงานซ้ำตามแบบที่บันทึกไว้",
    hint: "เลือกจาก “ความสามารถของผู้ช่วย”",
    why: "แอปยังบันทึกขั้นตอนไว้ใช้ซ้ำไม่ได้",
  },
];

type Props = { money: MoneySetting; onGo: (page: string) => void };

function Unavailable({ label, why }: { label: string; why: string }) {
  const reason = useId();
  return (
    <>
      <button type="button" className="btn sm ghost" aria-disabled="true" aria-describedby={reason}>
        {label}
      </button>
      <span className="hint" id={reason}>
        ยังใช้ไม่ได้ — {why}
      </span>
    </>
  );
}

function Ask({ plan }: { plan: Plan }) {
  const { prompt, style, models, choice } = plan;
  const offered = style === "local" ? models.choices.filter((c) => c.route.dataRoute === "on_device") : models.choices;
  const items = offered.map((c) => ({ id: c.id, label: c.label, hint: c.placeLabel }));
  if (!choice) items.unshift({ id: "", label: items.length ? "เลือกโมเดล" : "ยังไม่มีโมเดล", hint: "" });
  return (
    <div className="hero">
      <h3>วันนี้อยากให้ช่วยอะไร</h3>
      <p className="hint">
        พิมพ์เป็นภาษาคนได้เลย · <span className="kbd">Ctrl Enter</span> เพื่อเริ่ม
      </p>
      <label className="vh" htmlFor="plan-prompt">
        โจทย์ของงาน
      </label>
      <textarea
        className="ask"
        id="plan-prompt"
        autoFocus
        value={prompt}
        placeholder="เช่น ระบบขึ้น error ตอนกดบันทึกใบเสนอราคา ช่วยไล่หาสาเหตุแล้วเสนอวิธีแก้ให้ดูก่อน"
        onChange={(e) => changePlan({ prompt: e.target.value })}
      />
      <div className="askbar">
        <Unavailable label="แนบไฟล์" why="แอปยังแนบไฟล์กับข้อความไม่ได้" />
        <span className="spacer" />
        <Picker
          id="model-pick"
          name="โมเดล"
          current={choice?.id ?? ""}
          items={items}
          onPick={(id) => changePlan({ pickedId: id })}
        />
        <span className="kbd">Ctrl M</span>
      </div>
    </div>
  );
}

function Styles({ plan }: { plan: Plan }) {
  const { style: current, pickedId, isGone } = plan;
  // Choosing the local style is choosing a model of this machine in place of a pick that is gone.
  const choose = (style: StyleId) => changePlan({ style, pickedId: style === "local" && isGone ? "" : pickedId });
  return (
    <>
      <p className="sect" id="plan-styles">
        อยากได้แบบไหน
      </p>
      <div className="modes" role="group" aria-labelledby="plan-styles">
        {STYLES.map((s) => (
          <button
            key={s.id}
            type="button"
            className="mode"
            aria-pressed={current === s.id}
            onClick={() => choose(s.id)}
          >
            <span className="ic">
              <Icon name={STYLE_ICONS[s.id]} />
            </span>
            <b>{s.name}</b>
            <small>{s.about}</small>
          </button>
        ))}
      </div>
    </>
  );
}

function PlanCard({ plan, money }: { plan: Plan; money: MoneySetting }) {
  const [isEditing, setIsEditing] = useState(false);
  const { style, steps, edits, isStarting, start } = plan;
  const name = STYLES.find((s) => s.id === style)!.name;
  return (
    <section className="plan" aria-labelledby="plan-title">
      <div className="ph">
        <Icon name="spark" />
        <b id="plan-title">ก่อนเริ่ม จะทำตามนี้</b>
        <span className="chip k">แบบ{name}</span>
        <span className="spacer" />
        <button type="button" className="btn sm" onClick={() => setIsEditing((was) => !was)}>
          {isEditing ? "เสร็จแล้ว" : "แก้แผน"}
        </button>
      </div>
      {isEditing ? (
        <StepEditor steps={steps} onChange={(next) => changePlan({ edits: { ...edits, [style]: next } })} />
      ) : (
        <ol>
          {steps.map((s) => (
            <li key={s.id}>
              <span className="txt">{s.text}</span>
              {s.hint && <small>{s.hint}</small>}
            </li>
          ))}
        </ol>
      )}
      <p className="hint stepnote">ขั้นเหล่านี้ส่งให้โมเดลพร้อมโจทย์ โมเดลอาจทำไม่ครบทุกขั้น</p>
      <div className="pf">
        <Figures plan={plan} money={money} />
        <span className="spacer" />
        {isStarting && (
          <span className="hint" id="plan-starting">
            กำลังเริ่มงาน…
          </span>
        )}
        {/* Not `disabled`, which would drop the focus. */}
        <button
          type="button"
          className="btn pri"
          aria-disabled={isStarting}
          aria-describedby={isStarting ? "plan-starting" : undefined}
          onClick={start}
        >
          เริ่มงาน
        </button>
      </div>
    </section>
  );
}

/** What keeps a job from starting, or a part of the page from being whole. */
function ModelNotes({ plan, onGo }: { plan: Plan; onGo: Props["onGo"] }) {
  const { models, isSearching, isGone, missingNote } = plan;
  if (models.load === "failed") {
    return (
      <div className="err" role="alert">
        <b>อ่านรายการเชื่อมต่อไม่ได้</b>
        <p>ยังบอกไม่ได้ว่าจะใช้โมเดลไหน โจทย์และแผนที่แก้ไว้ยังอยู่</p>
        <div className="row">
          <button type="button" className="btn sm" onClick={() => void models.reload()}>
            ลองอีกครั้ง
          </button>
        </div>
      </div>
    );
  }
  if (models.load === "ready" && !models.hasConnections) {
    return (
      <div className="r14-empty">
        <span className="ic">
          <Icon name="spark" />
        </span>
        <b>ยังไม่ได้เชื่อมโมเดลใดเลย</b>
        <p>ต้องมีอย่างน้อยหนึ่งทางก่อนสั่งงานได้: ใส่ API key หรือใช้โมเดลในเครื่อง (LM Studio / Ollama)</p>
        <button type="button" className="btn sm" onClick={() => onGo("conn")}>
          เริ่มตั้งค่า
        </button>
      </div>
    );
  }
  return (
    <>
      {isSearching && <p className="hint">กำลังค้นหาโมเดล…</p>}
      {models.failed.map((c) => (
        <div key={c.id} className="note warm" role="status">
          ค้นหาโมเดลของ {c.name} ไม่สำเร็จ — ส่วนที่เหลือใช้ได้ตามปกติ{" "}
          <button type="button" className="btn sm" onClick={() => void models.discover(c.id)}>
            ลองอีกครั้ง
          </button>
        </div>
      ))}
      {(isGone || missingNote) && !isSearching && (
        <div className="note warm" role="status">
          {isGone ? PICK_GONE : missingNote}
        </div>
      )}
    </>
  );
}

function Starters() {
  return (
    <>
      <p className="sect">เริ่มจากงานที่คนทำบ่อย</p>
      <div className="starter">
        {STARTERS.map((s) => (
          <button
            key={s.title}
            type="button"
            // Not `disabled`: the reason must be reachable by keyboard and screen reader.
            aria-disabled={s.why ? true : undefined}
            onClick={() => s.prompt && changePlan({ prompt: s.prompt })}
          >
            <b>{s.title}</b>
            <small>{s.hint}</small>
            {s.why && <small>ยังใช้ไม่ได้ — {s.why}</small>}
          </button>
        ))}
      </div>
    </>
  );
}

export function NewPage({ money, onGo }: Props) {
  const plan = usePlan(onGo);
  const latest = useRef(plan.start);
  latest.current = plan.start;
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const isStart = e.key === "Enter" && (e.ctrlKey || e.metaKey) && !e.shiftKey && !e.repeat;
      // Not while a menu or a window is open: the keys are its own.
      if (!isStart || document.querySelector('[role="menu"], [role="dialog"]')) return;
      e.preventDefault();
      latest.current();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);
  return (
    <>
      <PageHead page="new" sub="บอกเป็นภาษาคนว่าอยากได้อะไร — ที่เหลือจัดการให้" onGo={onGo} />
      <div className="col">
        <Ask plan={plan} />
        {plan.notice && (
          <div className="note warm" role="alert">
            {plan.notice}
          </div>
        )}
        <ModelNotes plan={plan} onGo={onGo} />
        <Styles plan={plan} />
        <PlanCard plan={plan} money={money} />
        <div className="row planfoot">
          <Unavailable label="บันทึกเป็นขั้นตอนใช้ซ้ำ" why="แอปยังบันทึกขั้นตอนไว้ใช้ซ้ำไม่ได้" />
          <span className="spacer" />
          <span className="hint">
            ยกเลิกกลางทางได้เสมอ · <span className="kbd">Ctrl .</span> หยุดทุกอย่างทันที
          </span>
        </div>
        <Starters />
      </div>
    </>
  );
}
