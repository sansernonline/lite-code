/** "ความจำ" (mockup round 23, FR-MEM): three tiers the user can read, change and delete. */
import { useCallback, useEffect, useRef, useState } from "react";
import { CATEGORY_LABELS } from "../../core/memory/context";
import type { MemoryItem, MemoryTier } from "../../core/memory/memory";
import { appCore } from "../../core/providers/connections/tauri-client";
import { appChats } from "../chat/live/chat-store";
import { Dialog } from "../connections/Dialog";
import { useLoad, useReloadOn } from "../obs/use-load";
import { PageHead } from "../shell/PageHead";
import { Empty, Loading, ReadError } from "../shell/PageState";
import { useStore } from "../store";
import { Confirm } from "../tools/LiveActions";
import { MemoryDialog } from "./MemoryDialog";
import { authorText, editedText, importedText, memoryFailure, noteText, TIERS, usedText } from "./memory-text";

type Open =
  | { kind: "edit"; tier: MemoryTier; item?: MemoryItem }
  | { kind: "delete"; item: MemoryItem }
  | { kind: "clear" }
  | { kind: "import" };

type TierProps = {
  items: MemoryItem[];
  title: string;
  onEdit: (item: MemoryItem) => void;
  onDelete: (item: MemoryItem) => void;
};

function TierTable({ items, title, onEdit, onDelete }: TierProps) {
  return (
    <div className="tbl-scroll">
      <table aria-label={title}>
        <thead>
          <tr>
            <th>ประเภท</th>
            <th>เนื้อหา</th>
            <th>ผู้เขียน</th>
            <th>ใช้ล่าสุด</th>
            <th>
              <span className="vh">แก้หรือลบ</span>
            </th>
          </tr>
        </thead>
        <tbody>
          {items.map((item) => (
            <tr key={item.id}>
              <td className="nowrap">{CATEGORY_LABELS[item.category]}</td>
              <td className="mem-text">{item.text}</td>
              <td className="nowrap">{authorText(item)}</td>
              <td className="nowrap mut">{usedText(item.lastUsedAt)}</td>
              <td className="nowrap">
                <button type="button" className="btn sm" aria-label={`แก้ ${item.text}`} onClick={() => onEdit(item)}>
                  แก้
                </button>{" "}
                <button
                  type="button"
                  className="btn sm danger"
                  aria-label={`ลบ ${item.text}`}
                  onClick={() => onDelete(item)}
                >
                  ลบ
                </button>
              </td>
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}

export function MemoryPage({ chatId, onGo }: { chatId: string | null; onGo: (page: string) => void }) {
  const { memory, brain } = appChats();
  const { data: config } = useLoad(() => brain.api.config(chatId ?? undefined), chatId ?? "");
  // The switch of a chat that is not there yet lives in the store.
  const newChat = useStore(brain.store).chats.new;
  const note = noteText(config && !chatId ? { ...config, chatEnabled: newChat ?? null } : config);
  const { data, isFailed, reload } = useLoad(() => memory.list(chatId), chatId ?? "");
  const [open, setOpen] = useState<Open | null>(null);
  const [notice, setNotice] = useState("");
  const [error, setError] = useState("");
  const [isFileOpen, setIsFileOpen] = useState(false);
  /** The last try to finish could not read the file: the next one removes it as it is. */
  const [isUnread, setIsUnread] = useState(false);
  const hasFile = useRef(false);
  const close = () => setOpen(null);

  const act = async (work: () => Promise<string | void>) => {
    setError("");
    setNotice("");
    try {
      setNotice((await work()) || "");
    } catch (failure) {
      setError(memoryFailure(failure));
    }
    reload();
  };

  useEffect(() => {
    const listening = appCore()?.listen?.("memory:changed", reload);
    return () => void listening?.then((stop) => (stop as () => void)?.()).catch(() => {});
  }, [reload]);

  // Back from the editor: what was saved there is taken over.
  const readFile = useCallback(() => {
    if (!hasFile.current) return;
    void act(async () => {
      const edited = await memory.readText();
      return edited ? editedText(edited) : "";
    });
  }, []);
  useReloadOn("focus", readFile);

  const openFile = () =>
    act(async () => {
      await memory.openText(chatId);
      hasFile.current = true;
      setIsFileOpen(true);
      setIsUnread(false);
    });
  const removeFile = async () => {
    hasFile.current = false;
    setIsFileOpen(false);
    await memory.closeText();
  };
  /** The last save in the editor counts, also when the window never lost the focus in between. */
  const finishFile = async () => {
    const edited = await memory.readText();
    await removeFile();
    return edited ? editedText(edited) : "";
  };
  useEffect(
    () => () => {
      if (hasFile.current) void finishFile().catch(removeFile);
    },
    [],
  );

  // A file that cannot be read stays for one more look: what was written in it would be lost.
  const doneWithFile = () =>
    act(() => {
      setIsUnread(!isUnread);
      return isUnread ? removeFile() : finishFile();
    });
  const run = (work: () => Promise<string | void>) => {
    close();
    void act(work);
  };
  const shownTiers = TIERS.filter(({ tier }) => tier !== "session" || chatId);
  const hasProject = !!data?.some((item) => item.tier === "project");

  return (
    <>
      <PageHead page="memory" sub={note.sub} onGo={onGo}>
        <button type="button" className="btn" disabled={isFileOpen || !data} onClick={() => void openFile()}>
          เปิดเป็นไฟล์ข้อความ
        </button>
        <button type="button" className="btn pri" onClick={() => setOpen({ kind: "import" })}>
          นำเข้าความจำโครงการ
        </button>
      </PageHead>
      <div className="col wide">
        <p className="note">
          ความจำทุกชั้นเก็บเป็น<b>ข้อความที่คนอ่านและแก้ได้</b> ไม่ใช่ตัวเลขที่ตรวจไม่ได้ · ข้อมูลอ่อนไหว (รหัสผ่าน
          กุญแจ เลขบัตร ข้อมูลสุขภาพ) จะไม่ถูกบันทึกอัตโนมัติ
        </p>
        {isFileOpen && (
          <p className="note warm r14-gap">
            เปิดไฟล์ความจำอยู่ในโปรแกรมแก้ข้อความ — บันทึกที่นั่นแล้วกลับมาหน้านี้ แอปจะรับการแก้ให้เอง
            ระหว่างนี้ไฟล์ไม่ได้เข้ารหัส{" "}
            <button type="button" className="btn sm" onClick={() => void doneWithFile()}>
              {isUnread ? "ลบไฟล์โดยไม่รับการแก้" : "แก้เสร็จแล้ว ลบไฟล์"}
            </button>
          </p>
        )}
        {error && (
          <p className="note warm r14-gap" role="alert">
            {error}
          </p>
        )}
        {notice && (
          <p className="note r14-gap" role="status">
            {notice}
          </p>
        )}
        {!data && !isFailed && <Loading />}
        {!data && isFailed && (
          <ReadError
            title="อ่านความจำไม่ได้"
            text="ความจำที่เก็บไว้ไม่ได้เปลี่ยน แค่หน้านี้อ่านรายการไม่ได้ ลองอีกครั้ง"
            onRetry={reload}
            onGo={onGo}
          />
        )}
        {data?.length === 0 && (
          <Empty
            title="ยังไม่มีความจำ"
            text={note.empty}
            action={
              note.goTo === "brain"
                ? { label: "ไปที่หน้า “Mini Brain”", onAct: () => onGo("brain") }
                : { label: "ไปที่แชต", onAct: () => onGo("home") }
            }
          />
        )}
        {data &&
          shownTiers.map(({ tier, title, hint }) => {
            const items = data.filter((item) => item.tier === tier);
            return (
              <section key={tier} aria-label={title}>
                <p className="sect">{title}</p>
                <p className="hint mem-hint">{hint}</p>
                {items.length > 0 && (
                  <TierTable
                    items={items}
                    title={title}
                    onEdit={(item) => setOpen({ kind: "edit", tier, item })}
                    onDelete={(item) => setOpen({ kind: "delete", item })}
                  />
                )}
                <p className="mem-add">
                  <button
                    type="button"
                    className="btn sm"
                    aria-label={`เพิ่มใน${title}`}
                    onClick={() => setOpen({ kind: "edit", tier })}
                  >
                    เพิ่ม
                  </button>
                  {tier === "project" && hasProject && (
                    <button type="button" className="btn sm danger" onClick={() => setOpen({ kind: "clear" })}>
                      ล้างความจำโครงการ
                    </button>
                  )}
                </p>
              </section>
            );
          })}
      </div>
      {open?.kind === "edit" && (
        <MemoryDialog chatId={chatId} tier={open.tier} item={open.item} onClose={close} onChanged={reload} />
      )}
      {open?.kind === "delete" && (
        <Confirm
          title="ลบความจำรายการนี้?"
          okLabel="ลบความจำ"
          isDanger
          onCancel={close}
          onOk={() => run(() => memory.remove(open.item.id))}
        >
          ผู้ช่วยจะ<b>ลืมข้อนี้ทันที</b>และไม่ใช้ในแชตถัดไป ลบแล้วเรียกคืนไม่ได้ — “{open.item.text}”
        </Confirm>
      )}
      {open?.kind === "clear" && (
        <Confirm
          title="ล้างความจำของโครงการนี้?"
          okLabel="ล้างความจำ"
          isDanger
          onCancel={close}
          onOk={() => run(async () => `ล้างแล้ว ${await memory.clearProject(chatId)} รายการ`)}
        >
          ทุกรายการในชั้นโครงการจะถูกลบและเรียกคืนไม่ได้ — ความจำระดับผู้ใช้ไม่ถูกแตะ
        </Confirm>
      )}
      {open?.kind === "import" && (
        <Dialog title="นำเข้าความจำโครงการ" onClose={close}>
          <p className="hint r14-flat">
            รับไฟล์ข้อความ (.md / .txt) ที่มีแต่รายการแบบตัวอย่างนี้ — หนึ่งบรรทัดต่อหนึ่งรายการ ขึ้นต้นด้วยประเภท
          </p>
          <pre className="mem-sample">
            {"- ข้อจำกัด: ห้ามแก้ไฟล์ใน /prod\n- สแตก: Rust · sqlx · tokio · Postgres 17"}
          </pre>
          <div className="batch-actions">
            <button type="button" className="btn ghost" autoFocus onClick={close}>
              ยกเลิก
            </button>
            <button
              type="button"
              className="btn pri"
              onClick={() =>
                run(async () => {
                  const imported = await memory.importFile(chatId);
                  return imported ? importedText(imported) : "";
                })
              }
            >
              เลือกไฟล์…
            </button>
          </div>
        </Dialog>
      )}
    </>
  );
}
