/** Mockup round 23, page "การเชื่อมต่อ" (FR-CONN). Only in the app. */
import { useState } from "react";
import type { Connection } from "../../core/providers/connections/types";
import { useStore } from "../store";
import { ConnectionForm } from "./ConnectionForm";
import { ConnectionTable } from "./ConnectionTable";
import { appConnections } from "./connections-store";
import { Dialog } from "./Dialog";

export function ConnectionsPage() {
  const connections = appConnections();
  const state = useStore(connections.store);
  const [isFormOpen, setIsFormOpen] = useState(false);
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
  const openForm = () => {
    setMessage("");
    setIsFormOpen(true);
  };

  return (
    <div className="col wide">
      <h2 className="pgtitle">การเชื่อมต่อ</h2>
      <p className="crumb">จุดเชื่อมหนึ่งจุด = ปลายทาง + กุญแจ + ภาษา API</p>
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
          <button type="button" className="btn pri" onClick={openForm}>
            เริ่มตั้งค่า
          </button>
        </div>
      )}
      {state.load === "ready" && state.items.length > 0 && (
        <>
          <button type="button" className="btn" onClick={openForm}>
            ตั้งค่าการเชื่อมต่อเอง
          </button>
          <ConnectionTable
            state={state}
            onTest={(id) => void test(id)}
            onRemove={setRemoving}
            onDiscover={(id) => void connections.discover(id)}
          />
          <p className="hint">กุญแจเก็บในที่เก็บรหัสของระบบปฏิบัติการ แสดงแค่ 4 ตัวท้าย</p>
        </>
      )}
      {message && (
        <p className="note" role="status">
          {message}
        </p>
      )}
      {isFormOpen && (
        <ConnectionForm
          isAdding={state.isAdding}
          onAdd={connections.add}
          onCancel={connections.cancelAdd}
          onClose={() => setIsFormOpen(false)}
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
  );
}
