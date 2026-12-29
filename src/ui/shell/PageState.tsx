/** What a page shows when it has nothing, is reading, or could not read (mockup round 23, five states). */
import { Icon } from "./icons";

type Action = { label: string; onAct: () => void };

export function Empty({ title, text, action }: { title: string; text: string; action: Action }) {
  return (
    <div className="r14-empty">
      <span className="ic">
        <Icon name="spark" />
      </span>
      <b>{title}</b>
      <p>{text}</p>
      <button type="button" className="btn sm" onClick={action.onAct}>
        {action.label}
      </button>
    </div>
  );
}

export const Loading = () => (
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

type ReadErrorProps = { title: string; text: string; onRetry: () => void; onGo: (page: string) => void };

export function ReadError({ title, text, onRetry, onGo }: ReadErrorProps) {
  return (
    <div className="err" role="alert">
      <b>{title}</b>
      <p>{text}</p>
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

/** `what`: the part of the page that could not be read. */
export function PartlyRead({ what, onRetry }: { what: string; onRetry: () => void }) {
  return (
    <div className="note warm" role="alert">
      ส่วนหนึ่งของหน้านี้อ่านไม่ได้ตอนนี้ ({what}) — ส่วนที่เหลือใช้ได้ตามปกติ{" "}
      <button type="button" className="btn sm" onClick={onRetry}>
        ลองอ่านอีกครั้ง
      </button>
    </div>
  );
}
