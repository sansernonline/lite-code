/** "กฎอนุญาตคำสั่ง": default policy per tool (TC-TOOL-008, 009, 020) and the typed exceptions. */
import { failureText } from "./failure-text";
import { useEffect, useState } from "react";
import type { ApprovalPolicy } from "../../core/tools/commands";
import { appChats } from "../chat/live/chat-store";
import { PageHead } from "../shell/PageHead";
import { Loading, PartlyRead } from "../shell/PageState";
import { useStore } from "../store";
import { CheckLayers, RiskLevels } from "./PolicyChecks";
import { toolLabel } from "./request-view";
import { Confirm } from "./LiveActions";
import { TryCommand } from "./TryCommand";
import { RuleDrawer } from "./RuleDrawer";
import { RuleList } from "./RuleList";

export const WEB = "builtin:web";
export const READS = ["builtin:fs_read", "builtin:fs_list", "builtin:fs_search"];

type SwitchProps = { title: string; hint: string; isOn: boolean; onToggle?: () => void };
/** Without `onToggle` the rule is fixed. */
const Switch = ({ title, hint, isOn, onToggle }: SwitchProps) => (
  <div className="tog">
    <div>
      <b>{title}</b>
      <small>{hint}</small>
    </div>
    <button
      type="button"
      role="switch"
      className="sw"
      aria-checked={isOn}
      aria-label={title}
      disabled={!onToggle}
      onClick={onToggle}
    />
  </div>
);

export function PolicyPage({ onGo }: { onGo: (page: string) => void }) {
  const { store, loadTools, setPolicy } = appChats().tools;
  const { chats, unread } = useStore(store);
  const groups = chats.new?.tools ?? [];
  const functions = groups.flatMap((g) => g.functions);
  const [error, setError] = useState("");
  const [isAdding, setIsAdding] = useState(false);
  const [isAskingWeb, setIsAskingWeb] = useState(false);
  const show = (failure: unknown) => setError(failureText(failure));
  // A failure is marked in the store, and drawn from there.
  const reload = () => void loadTools().catch(() => {});
  useEffect(reload, []);
  const change = (keys: string[], policy: ApprovalPolicy) => {
    setError("");
    setPolicy(keys, policy).catch(show);
  };
  const isReadFree = READS.every((key) => functions.find((f) => f.toolKey === key)?.policy === "allow_always");

  return (
    <>
      <PageHead page="policy" sub="ด่านที่บังคับจริงเป็นตรรกะตายตัว" onGo={onGo} />
      <div className="col">
        {error && (
          <p className="note warm" role="alert">
            {error}
          </p>
        )}
        <CheckLayers />
        <TryCommand />
        <RiskLevels />
        <p className="sect">ค่าเริ่มต้นของเครื่องมือ</p>
        {unread.tools && <PartlyRead what="ค่าเริ่มต้นของเครื่องมือ" onRetry={reload} />}
        {!chats.new && !unread.tools && <Loading />}
        {chats.new && (
          <div className="tbl-scroll">
            <table>
              <thead>
                <tr>
                  <th>เครื่องมือ</th>
                  <th>การอนุมัติ</th>
                </tr>
              </thead>
              <tbody>
                {functions.map((f) => (
                  <tr key={f.toolKey}>
                    <td>{toolLabel(f.toolKey)}</td>
                    <td>
                      {f.changes ? (
                        "ถามทุกครั้ง"
                      ) : (
                        <select
                          className="inp"
                          aria-label={`การอนุมัติของ${toolLabel(f.toolKey)}`}
                          value={f.policy === "allow_always" ? "allow_always" : "ask_every"}
                          onChange={(e) => {
                            const policy = e.target.value as ApprovalPolicy;
                            if (f.toolKey === WEB && policy === "allow_always") return setIsAskingWeb(true);
                            change([f.toolKey], policy);
                          }}
                        >
                          <option value="ask_every">ถามทุกครั้ง</option>
                          <option value="allow_always">อนุมัติอัตโนมัติ</option>
                        </select>
                      )}
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        )}
        <div className="card r14-gap">
          {chats.new && (
            <Switch
              title="อ่านโดยไม่ถาม"
              hint="ระดับ 1 ในโฟลเดอร์ที่ให้สิทธิ์ทำงานได้ทันที"
              isOn={isReadFree}
              onToggle={() => change(READS, isReadFree ? "ask_every" : "allow_always")}
            />
          )}
          <Switch
            title="เขียนไฟล์และรันคำสั่ง — ถามทุกครั้ง"
            hint="ปิดได้เฉพาะโดยเขียนรายการอนุญาตรายเส้นทางด้วยมือ"
            isOn
          />
          <Switch
            title="คำสั่งที่มาจากเนื้อหาภายนอก ยกระดับเสมอ"
            hint="ไฟล์ที่ผู้ช่วยอ่าน หน้าเว็บ ผลจากเครื่องมือ ถือเป็นข้อมูลที่ไม่น่าไว้ใจ"
            isOn
          />
        </div>
        <p className="sect">รายการที่ไม่ต้องถาม</p>
        <RuleList />
        <button type="button" className="btn sm r14-gap" onClick={() => setIsAdding(true)}>
          เพิ่มรายการ
        </button>
        {isAdding && <RuleDrawer onClose={() => setIsAdding(false)} />}
        {isAskingWeb && (
          <Confirm
            title="เปิดหน้าเว็บโดยไม่ถาม?"
            okLabel="ไม่ต้องถาม"
            onCancel={() => setIsAskingWeb(false)}
            onOk={() => {
              setIsAskingWeb(false);
              change([WEB], "allow_always");
            }}
          >
            ผู้ช่วยจะเปิดที่อยู่ใดก็ได้โดยไม่ถามคุณ ทุกแชต — ที่อยู่ที่เปิด<b>ส่งข้อมูลออกไป</b>นอกเครื่องได้
            แชตที่อ่านเนื้อหาภายนอกแล้วจะยังถามเหมือนเดิม
          </Confirm>
        )}
      </div>
    </>
  );
}
