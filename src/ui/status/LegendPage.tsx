import { PageHead } from "../shell/PageHead";
import { STATUS_CATALOG, type WorkStatus } from "../../core/status";
import { StatusMark } from "./StatusMark";

type Row = { status: WorkStatus; shape: string; movement: string; when: string };
type Group = { title: string; rows: Row[] };

const STILL = "นิ่งสนิท";
const row = (status: WorkStatus, shape: string, movement: string, when: string): Row => ({
  status,
  shape,
  movement,
  when,
});

// Copied from mockup viewLegend (round 23); the catalogue decides what exists.
const GROUPS: Group[] = [
  {
    title: "ระบบกำลังทำงาน — มีการเคลื่อนไหว",
    rows: [
      row("brain_processing", "จุดเล็ก + คลื่น", "กระพริบเร็ว", "โมเดลเล็กในเครื่องกำลังเกลาคำถามหรือคัดบริบท"),
      row("running", "จุด + วงแหวน", "เต้นเป็นจังหวะ", "ระบบทำงานอยู่ ยังไม่ต้องทำอะไร"),
      row("queued", "นาฬิกา", STILL, "รับงานแล้ว รอทรัพยากรว่าง"),
    ],
  },
  {
    title: "รอคุณ — นิ่งสนิท",
    rows: [
      row("awaiting_decision", "จุด + วงแหวนหนา", STILL, "ผู้ช่วยถามคำถาม รอคุณตอบ"),
      row("awaiting_approval", "โล่", STILL, "คำสั่งหรือการเขียนไฟล์รออนุมัติ"),
    ],
  },
  {
    title: "จบแล้ว",
    rows: [
      row("done_unseen", "จุดทึบ", STILL, "เสร็จแล้ว จุดหายเองเมื่อเปิดดู"),
      row("done_with_notes", "วงแหวนมีแกน", STILL, "เสร็จแต่ชนเพดาน หรือผลไม่ครบ"),
      row("failed", "กากบาท", STILL, "หยุดเพราะข้อผิดพลาด"),
      row("stopped_by_user", "สี่เหลี่ยม", STILL, "คุณสั่งหยุดเอง"),
    ],
  },
  {
    title: "อื่น ๆ",
    rows: [
      row("blocked_external", "วงแหวนขีดกลาง", STILL, "โควตาหมด ผู้ให้บริการล่ม หรือรอ CI"),
      row("paused", "สองขีด", STILL, "Loop ถูกพักไว้ ยังไม่ลบ"),
      row("idle", "วงประ", STILL, "ไม่มีอะไรทำงานอยู่"),
    ],
  },
];

export function LegendPage({ onGo }: { onGo: (id: string) => void }) {
  return (
    <>
      <PageHead page="legend" sub="ข้อตกลงร่วมของผู้ใช้ ทีมออกแบบ และทีมพัฒนา" onGo={onGo} />
      <div className="col wide legend">
        <div className="note">
          <b>กฎข้อเดียวที่ต้องจำ: เคลื่อนไหว = ระบบกำลังทำงาน · นิ่งสนิท = ลูกบอลอยู่ที่คุณ</b>
          <br />
          ทุกสถานะต่างกันทั้งสี รูปทรง และการเคลื่อนไหว ไม่ใช้สีอย่างเดียว
        </div>
        {GROUPS.map((g) => (
          <section key={g.title}>
            <p className="sect">{g.title}</p>
            <div className="tbl-scroll">
              <table>
                <thead>
                  <tr>
                    <th>สถานะ</th>
                    <th>รูปทรง</th>
                    <th>การเคลื่อนไหว</th>
                    <th>ใช้เมื่อไร</th>
                  </tr>
                </thead>
                <tbody>
                  {g.rows.map((r) => (
                    <tr key={r.status} data-status={r.status} data-shape={STATUS_CATALOG[r.status].shape}>
                      <td>
                        <StatusMark status={r.status} />
                      </td>
                      <td>{r.shape}</td>
                      <td>{r.movement}</td>
                      <td>{r.when}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          </section>
        ))}
      </div>
    </>
  );
}
