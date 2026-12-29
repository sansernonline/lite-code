/** "โฟลเดอร์และสิทธิ์ไฟล์" (mockup round 23, FR-FS): what is granted, for how long, and revoking it. */
import { failureText } from "../tools/failure-text";
import { useEffect, useState } from "react";
import type { GrantExpiry, GrantView } from "../../core/tools/commands";
import { appChats } from "../chat/live/chat-store";
import { Confirm } from "../tools/LiveActions";
import { LockList } from "../tools/LockList";
import { nameOf, visible } from "../tools/request-view";
import { Icon } from "../shell/icons";
import { PageHead } from "../shell/PageHead";
import { Empty, Loading, PartlyRead, ReadError } from "../shell/PageState";
import { useStore } from "../store";
import { GrantDialog } from "./GrantDialog";
import { useChatTitle } from "./use-chat-title";
import { EXPIRIES, expiryLabel, expiryOf, levelText, statusText } from "./grant-text";

const SECRETS = [
  [".env, .env.*", "ตัวแปรสภาพแวดล้อม — มักมีกุญแจ API"],
  ["*.pem", "กุญแจและใบรับรอง"],
  ["id_rsa, .ssh/", "กุญแจ SSH"],
  ["credentials.json", "ข้อมูลเข้าระบบ"],
];

type RowProps = {
  grant: GrantView;
  /** Without one, no grant can be made to end with it. */
  hasChat: boolean;
  /** The chat this grant ends with. */
  chatTitle?: string;
  onRevoke: () => void;
  onExpiry: (expiry: GrantExpiry) => void;
};

function Row({ grant, hasChat, chatTitle, onRevoke, onExpiry }: RowProps) {
  const isActive = grant.status === "active";
  const path = visible(grant.path);
  return (
    <tr aria-label={path}>
      <td className="mono">
        {path}
        {!isActive && <small className="chip w">{statusText(grant)}</small>}
      </td>
      <td>{grant.isDir ? "โฟลเดอร์" : "ไฟล์"}</td>
      <td>
        {levelText(grant.level)}
        {grant.localOnly && (
          <small className="chip k">
            <Icon name="lock" />
            เฉพาะโมเดลในเครื่อง
          </small>
        )}
      </td>
      <td>
        <select
          className="inp"
          aria-label={`อายุสิทธิ์ของ ${path}`}
          disabled={!isActive}
          value={expiryOf(grant)}
          onChange={(e) => onExpiry(e.target.value as GrantExpiry)}
        >
          {EXPIRIES.filter(([id]) => hasChat || id !== "conversation" || expiryOf(grant) === id).map(([id, label]) => (
            <option key={id} value={id}>
              {expiryLabel(id, label, chatTitle)}
            </option>
          ))}
        </select>
        {expiryOf(grant) === "conversation" && <small>หมดเมื่อปิดแอปด้วย</small>}
      </td>
      <td>
        {/* A moved folder is still held: one back at that path would open it again. */}
        {(isActive || grant.status === "moved") && (
          <button type="button" className="btn sm danger" onClick={onRevoke}>
            เพิกถอน
          </button>
        )}
      </td>
    </tr>
  );
}

export function FilesPage({ chatId, onGo }: { chatId: string | null; onGo: (page: string) => void }) {
  const { store, loadGrants, updateGrant, revokeGrant } = appChats().tools;
  const { grants, pending, unread } = useStore(store);
  const [isGranting, setIsGranting] = useState(false);
  const [revoking, setRevoking] = useState<GrantView | null>(null);
  const [error, setError] = useState("");
  const chatTitle = useChatTitle();
  const show = (failure: unknown) => setError(failureText(failure));
  const act = (work: Promise<unknown>) => {
    setError("");
    work.catch(show);
  };
  const isFailed = !!unread.grants;
  // A failure is marked in the store, and drawn from there.
  const reload = () => void loadGrants(chatId ?? undefined).catch(() => {});
  useEffect(reload, [chatId]);

  const active = grants?.filter((g) => g.status === "active") ?? [];
  const folders = active.filter((g) => g.isDir).length;
  const writes = pending.filter((p) => nameOf(p.toolKey) === "fs_write").length;

  return (
    <>
      <PageHead page="files" sub="ให้สิทธิ์เป็นโฟลเดอร์หรือไฟล์ ถอนได้ทันที และบันทึกทุกการเข้าถึง" onGo={onGo}>
        <button type="button" className="btn pri" onClick={() => setIsGranting(true)}>
          ให้สิทธิ์โฟลเดอร์
        </button>
      </PageHead>
      <div className="col wide">
        {error && (
          <p className="note warm" role="alert">
            {error}
          </p>
        )}
        {!grants && !isFailed && <Loading />}
        {!grants && isFailed && (
          <ReadError
            title="อ่านรายการสิทธิ์ไม่ได้"
            text="สิทธิ์ที่ให้ไว้ไม่ได้เปลี่ยน แค่หน้านี้อ่านรายการไม่ได้ ลองอีกครั้ง"
            onRetry={reload}
            onGo={onGo}
          />
        )}
        {grants && isFailed && <PartlyRead what="รายการสิทธิ์ล่าสุด" onRetry={reload} />}
        {grants?.length === 0 && (
          <Empty
            title="ยังไม่ได้ให้สิทธิ์โฟลเดอร์ใด"
            text="ผู้ช่วยเห็นได้เฉพาะโฟลเดอร์ที่คุณให้สิทธิ์ ให้สิทธิ์โฟลเดอร์งานก่อนเริ่ม"
            action={{ label: "ให้สิทธิ์โฟลเดอร์", onAct: () => setIsGranting(true) }}
          />
        )}
        {!!grants?.length && (
          <>
            <div className="r14-stats">
              <div className="card">
                <p className="hint">สิทธิ์ที่ให้ไว้</p>
                <p className="stat">{active.length}</p>
                <p className="hint">
                  โฟลเดอร์ {folders} · ไฟล์ {active.length - folders}
                </p>
              </div>
              <div className="card">
                <p className="hint">เขียนรออนุมัติ</p>
                <p className="stat">{writes}</p>
                <p className="hint">ดูที่หน้า “คำขอที่รออนุมัติ”</p>
              </div>
            </div>
            <div className="tbl-scroll r14-grants">
              <table>
                <thead>
                  <tr>
                    <th>เส้นทาง</th>
                    <th>ชนิด</th>
                    <th>สิทธิ์</th>
                    <th>อายุสิทธิ์</th>
                    <th>
                      <span className="vh">เพิกถอน</span>
                    </th>
                  </tr>
                </thead>
                <tbody>
                  {grants.map((g) => (
                    <Row
                      key={g.id}
                      grant={g}
                      hasChat={!!chatId}
                      // Its own chat, or the one the choice would bind it to.
                      chatTitle={chatTitle(g.expiryKind === "conversation" ? g.conversationId : chatId)}
                      onRevoke={() => setRevoking(g)}
                      onExpiry={(expiry) =>
                        act(updateGrant({ grantId: g.id, expiry, ...(chatId && { conversationId: chatId }) }))
                      }
                    />
                  ))}
                </tbody>
              </table>
            </div>
          </>
        )}
        <p className="sect">ไฟล์ความลับที่อ่านไม่ได้เสมอ</p>
        <p className="hint r14-flat">ปฏิเสธการอ่านแม้อยู่ในโฟลเดอร์ที่ให้สิทธิ์ — รายการนี้ล็อกไว้ แก้ไม่ได้</p>
        <LockList items={SECRETS} />
        <p className="note r14-gap">
          เพิกถอนแล้ว<b>มีผลทันทีกับงานที่กำลังทำ</b> ไม่ต้องรอให้จบ — การอ่านหรือเขียนครั้งถัดไปจะถูกปฏิเสธ
          และผู้ช่วยได้รับแจ้งเหตุผล
        </p>
      </div>
      {isGranting && <GrantDialog chatId={chatId} onClose={() => setIsGranting(false)} />}
      {revoking && (
        <Confirm
          title="เพิกถอนสิทธิ์โฟลเดอร์นี้?"
          okLabel="เพิกถอน"
          isDanger
          onCancel={() => setRevoking(null)}
          onOk={() => {
            act(revokeGrant(revoking.id));
            setRevoking(null);
          }}
        >
          มีผล<b>ทันที</b>กับงานที่กำลังทำอยู่ — การอ่านหรือเขียนครั้งถัดไปจะถูกปฏิเสธ และผู้ช่วยจะได้รับแจ้งเหตุผล
          ไฟล์ในโฟลเดอร์ไม่ถูกลบหรือเปลี่ยน
        </Confirm>
      )}
    </>
  );
}
