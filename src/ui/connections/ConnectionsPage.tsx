/** Mockup round 23, page "การเชื่อมต่อ" (FR-CONN). Only in the app. */
import { useState } from "react";
import type { Connection } from "../../core/providers/connections/types";
import { PageHead } from "../shell/PageHead";
import { useStore } from "../store";
import { ConnectionForm, FIRST_PRESET, OWN_PRESET } from "./ConnectionForm";
import { ConnectionTable } from "./ConnectionTable";
import { appConnections } from "./connections-store";
import { Dialog } from "./Dialog";

export function ConnectionsPage({ onGo }: { onGo: (page: string) => void }) {
  const connections = appConnections();
  const state = useStore(connections.store);
  /** The preset the open form starts from. */
  const [formPreset, setFormPreset] = useState<string | null>(null);
  const [removing, setRemoving] = useState<Connection | null>(null);
  const [message, setMessage] = useState("");

  const test = async (id: string) => {
    setMessage("กำลังทดสอบ…");
    setMessage((await connections.retest(id)).message);
  };
  const remove = async ({ id, name }: Connection) => {
    setRemoving(null);
    try {
      await connections.remove(id);
      setMessage(`เอา ${name} ออกแล้ว`);
    } catch (error) {
      setMessage(`เอา ${name} ออกไม่สำเร็จ (${String(error)}) — ลองอีกครั้ง`);
    }
  };
  const openForm = (presetId: string) => {
    setMessage("");
    setFormPreset(presetId);
  };
  const addConnection = () => openForm(FIRST_PRESET);
  const setUpOwn = () => openForm(OWN_PRESET);

  return (
    <>
      <PageHead
        page="conn"
        sub="จุดเชื่อมหนึ่งจุด = ปลายทาง + กุญแจ + ภาษา API (มีแค่ 3 ชนิด) เพิ่มผู้ให้บริการใหม่เป็นแค่การตั้งค่า"
        onGo={onGo}
      >
        <button type="button" className="btn ghost" disabled={state.load !== "ready"} onClick={setUpOwn}>
          ตั้งค่าการเชื่อมต่อเอง
        </button>
        <button type="button" className="btn pri" disabled={state.load !== "ready"} onClick={addConnection}>
          เพิ่มการเชื่อมต่อ
        </button>
      </PageHead>
      <div className="col wide">
        {state.load === "loading" && <p className="hint">กำลังอ่านรายการเชื่อมต่อ…</p>}
        {state.load === "failed" && (
          <div className="note warm" role="alert">
            <p>อ่านรายการเชื่อมต่อไม่ได้ — กุญแจยังอยู่ปลอดภัยในที่เก็บรหัสของระบบ ลองอีกครั้ง</p>
            <button type="button" className="btn sm" onClick={() => void connections.load()}>
              ลองอีกครั้ง
            </button>
          </div>
        )}
        {state.load === "ready" && state.items.length === 0 && (
          <div className="card">
            <b>ยังไม่มีการเชื่อมต่อ</b>
            <p className="hint">เริ่มจากใส่ API key หรือใช้โมเดลในเครื่อง</p>
            <button type="button" className="btn pri" onClick={addConnection}>
              เริ่มตั้งค่า
            </button>
          </div>
        )}
        {state.load === "ready" && state.items.length > 0 && (
          <>
            <ConnectionTable
              state={state}
              onTest={(id) => void test(id)}
              onRemove={setRemoving}
              onDiscover={(id) => void connections.discover(id)}
            />
            <p className="hint foot">กุญแจเก็บในที่เก็บรหัสของระบบปฏิบัติการ แสดงแค่ 4 ตัวท้าย</p>
          </>
        )}
        {message && (
          <p className="note" role="status">
            {message}
          </p>
        )}
        {formPreset && (
          <ConnectionForm
            initialPreset={formPreset}
            isAdding={state.isAdding}
            onAdd={connections.add}
            onCancel={connections.cancelAdd}
            onClose={() => setFormPreset(null)}
          />
        )}
        {removing && (
          <Dialog title={`เอา ${removing.name} ออก?`} onClose={() => setRemoving(null)}>
            <p>กุญแจของจุดเชื่อมนี้จะถูกลบ และโมเดลที่วิ่งผ่านจุดนี้จะหายจากตัวเลือก · แชตที่คุยไปแล้วยังอยู่</p>
            <div className="batch-actions">
              <button type="button" className="btn" autoFocus onClick={() => setRemoving(null)}>
                ยกเลิก
              </button>
              <button type="button" className="btn danger" onClick={() => void remove(removing)}>
                เอาออก
              </button>
            </div>
          </Dialog>
        )}
      </div>
    </>
  );
}
