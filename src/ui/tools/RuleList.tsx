/** The paths and commands the user typed to be let through without a question, each removable. */
import { useEffect, useState } from "react";
import { appChats } from "../chat/live/chat-store";
import { useStore } from "../store";
import { visible } from "./request-view";

export function RuleList() {
  const { store, loadRules, removeRule } = appChats().tools;
  const { rules } = useStore(store);
  const [error, setError] = useState("");
  const show = (failure: unknown) => setError(String(failure));
  useEffect(() => void loadRules().catch(show), []);

  return (
    <>
      {error && (
        <p className="note warm" role="alert">
          {error}
        </p>
      )}
      {rules.length === 0 ? (
        <p className="hint">ยังไม่มีรายการ — ทุกการเขียนไฟล์และรันคำสั่งจะถามก่อน</p>
      ) : (
        <ul className="r14-lst" aria-label="รายการที่ไม่ต้องถาม">
          {rules.map((rule) => (
            <li key={`${rule.kind} ${rule.value}`}>
              <div>
                <b className="mono">{visible(rule.value)}</b>
                <small>
                  {rule.unusable
                    ? `ใช้ไม่ได้แล้ว — ${rule.unusable}`
                    : rule.kind === "path"
                      ? "เขียนได้ไม่ต้องถาม"
                      : "รันคำสั่งได้ไม่ต้องถาม"}
                </small>
              </div>
              <button
                type="button"
                className="btn sm danger"
                aria-label={`ลบรายการ ${rule.value}`}
                onClick={() => removeRule(rule).catch(show)}
              >
                ลบ
              </button>
            </li>
          ))}
        </ul>
      )}
    </>
  );
}
