/** "ระดับความระวัง": what the assistant may do today, and the sandbox of this machine (D167). */
import type { ApprovalPolicy } from "../../core/tools/commands";
import { appChats } from "../chat/live/chat-store";
import { PageHead } from "../shell/PageHead";
import { PartlyRead } from "../shell/PageState";
import { useStore } from "../store";
import { READS, WEB } from "./PolicyPage";
import { SandboxBlock } from "./SandboxBlock";

const CHIPS = { g: "✓ ", w: "! ", r: "✕ " };
type Chip = [text: string, tone: keyof typeof CHIPS];
type Rule = [what: string, chip: Chip | null, how: string];

const FREE: Chip = ["ทำได้เลย ไม่ถาม", "g"];
const ASKS: Chip = ["ถามก่อน", "w"];
const NEVER: Chip = ["ทำไม่ได้", "r"];

/** What the user's defaults say about `keys`; `null` while they are not read. */
function chipOf(policies: (ApprovalPolicy | undefined)[]): Chip | null {
  if (policies.includes(undefined)) return null;
  const free = policies.filter((policy) => policy === "allow_always").length;
  if (free === 0) return ASKS;
  return free === policies.length ? FREE : ["ถามบางอย่าง", "w"];
}

// Mockup round 23 (viewSafe), worded to what the app does: the levels there have no setting yet.
const rules = (reads: Chip | null, web: Chip | null): Rule[] => {
  // Core asks anyway once a chat has read something from outside.
  const still = web === FREE ? "แชตที่อ่านเนื้อหาภายนอกแล้วยังถาม · " : "";
  return [
    ["อ่านไฟล์", reads, "เฉพาะในโฟลเดอร์ที่คุณให้สิทธิ์ · ไฟล์ความลับอ่านไม่ได้เสมอ"],
    ["เขียนหรือแก้ไฟล์", ASKS, "ต้องมีกล่องจำกัดสิทธิ์ · ไม่ถามเฉพาะที่คุณตั้งเองว่าไม่ต้องถาม (โฟลเดอร์หรือกฎอนุญาต)"],
    ["รันคำสั่งเชลล์", ASKS, "รันในกล่องจำกัดสิทธิ์เท่านั้น · ไม่ถามเฉพาะคำสั่งที่คุณอนุญาตไว้เอง"],
    ["เปิดหน้าเว็บ", web, `${still}ตั้งได้ที่หน้า “กฎอนุญาตคำสั่ง” ว่าจะให้ถามก่อนหรือไม่`],
    ["จัดการโปรเซส", NEVER, "ผู้ช่วยยังไม่มีเครื่องมือนี้ · คุณหยุดคำสั่งที่กำลังรันได้เอง"],
    ["สั่งงานหน้าจอโปรแกรมอื่น", NEVER, "ไม่มีความสามารถนี้ในตัวโปรแกรม"],
    ["จับภาพหน้าจอ", NEVER, "ไม่มีความสามารถนี้ในตัวโปรแกรม"],
  ];
};

export function SafetyPage({ onGo }: { onGo: (page: string) => void }) {
  const { store, loadTools } = appChats().tools;
  // SandboxBlock below loads the list.
  const { chats, unread } = useStore(store);
  const groups = chats.new?.tools ?? [];
  const functions = groups.flatMap((g) => g.functions);
  const policyOf = (key: string) => functions.find((f) => f.toolKey === key)?.policy;

  return (
    <>
      <PageHead page="safe" sub="ดูว่า Lite Code แตะอะไรได้บ้าง — เขียนเป็นภาษาคน" onGo={onGo} />
      <div className="col">
        <p className="sect">อะไรทำได้ อะไรทำไม่ได้</p>
        {unread.tools && (
          <PartlyRead what="ค่าที่ตั้งไว้และสถานะกล่องจำกัดสิทธิ์" onRetry={() => void loadTools().catch(() => {})} />
        )}
        <ul className="r14-lst" aria-label="อะไรทำได้ อะไรทำไม่ได้">
          {rules(chipOf(READS.map(policyOf)), chipOf([policyOf(WEB)])).map(([what, chip, how]) => (
            <li key={what}>
              <div>
                <b>{what}</b>
                <small>{how}</small>
              </div>
              {chip && (
                <span className={`chip ${chip[1]}`}>
                  {CHIPS[chip[1]]}
                  {chip[0]}
                </span>
              )}
            </li>
          ))}
        </ul>
        <SandboxBlock />
      </div>
    </>
  );
}
