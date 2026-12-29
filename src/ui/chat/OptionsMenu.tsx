/** "ตัวเลือก" in the message box (mockup round 23, `OPTS`). */
import type { ReactNode } from "react";
import { usePopup } from "./Picker";

type Item = { title: string; hint: string; isProposal?: boolean } & (
  { page: string; why?: never } | { why: string; page?: never }
);

// An item with `why` has nothing behind it yet: it stays listed and cannot be pressed (D186).
const GROUPS: { title: string; items: Item[] }[] = [
  {
    title: "ผลต่อข้อความนี้",
    items: [
      { title: "เทียบคำตอบหลายโมเดล", hint: "ถามคำถามเดียวกับหลายโมเดลแล้ววางเทียบ", why: "ตอนนี้ถามได้ทีละโมเดล" },
      {
        title: "เลือกแผนงานก่อนเริ่ม",
        hint: "เร็ว / สมดุล / ละเอียด / ในเครื่อง พร้อมราคาโดยประมาณ",
        why: "หน้าเลือกแผนยังไม่เปิดในรุ่นนี้",
      },
      {
        title: "ตั้งงานทำซ้ำ (Loop)",
        hint: "วนทำจนเงื่อนไขเป็นจริง ตั้งและเริ่มได้ในกล่องเดียว",
        why: "แอปยังวนทำงานเองไม่ได้",
      },
      {
        title: "ให้หลายผู้ช่วยทำพร้อมกัน (Swarm)",
        hint: "แบ่งงานให้ผู้ช่วยหลายตัว แล้วรวมผล",
        why: "แอปยังแบ่งงานให้หลายผู้ช่วยไม่ได้",
      },
    ],
  },
  {
    title: "พารามิเตอร์ของแชตนี้",
    items: [
      {
        title: "ปรับพารามิเตอร์ของแชตนี้",
        hint: "อุณหภูมิ ความยาวคำตอบ และระดับการคิด",
        why: "ตอนนี้ส่งด้วยค่าปกติของโมเดล",
      },
      {
        title: "Preset ของแชต",
        hint: "คำสั่งระบบ + พารามิเตอร์ · นำเข้าจากไฟล์หรือ URL / ส่งออก",
        why: "ยังบันทึกชุดคำสั่งของแชตไม่ได้",
      },
    ],
  },
  {
    title: "ความสามารถที่เปิดอยู่",
    items: [
      { title: "ทักษะที่เปิดใช้ (Skills)", hint: "สอนผู้ช่วยให้ทำงานเฉพาะทาง", why: "ยังเพิ่มทักษะไม่ได้" },
      {
        title: "เครื่องมือเสริม (MCP)",
        hint: "ต่อเครื่องมือภายนอกที่ผู้ช่วยเรียกใช้ได้",
        why: "ยังต่อเครื่องมือภายนอกไม่ได้",
      },
      { title: "ความจำ", hint: "สิ่งที่ผู้ช่วยจำไว้เกี่ยวกับงานและตัวคุณ", why: "ผู้ช่วยยังไม่จำข้อมูลข้ามแชต" },
      { title: "ตั้งค่า Mini Brain", hint: "ปรับคำถาม คัดบริบท เลือกโมเดลอัตโนมัติ", page: "brain" },
      {
        title: "โมเดลสำรองเมื่อโควตาหมด",
        hint: "ย้ายไปใช้โมเดลอื่นเองตามลำดับที่ตั้งไว้",
        why: "แอปยังไม่ย้ายโมเดลเอง",
      },
    ],
  },
  {
    title: "ความปลอดภัยและเงิน",
    items: [
      { title: "ดูรายละเอียดระดับความระวัง", hint: "ตารางว่าอะไรถามและอะไรไม่ถามในแต่ละระดับ", page: "safe" },
      { title: "ไฟล์และโฟลเดอร์ที่อนุญาต", hint: "ผู้ช่วยแตะไฟล์ไหนได้บ้าง", page: "files" },
      { title: "กฎอนุญาตคำสั่ง", hint: "คำสั่งแบบไหนอนุญาตเอง แบบไหนต้องถาม", page: "policy" },
      {
        title: "ตั้งเพดานค่าใช้จ่าย",
        hint: "หยุดเองเมื่อถึงเพดาน แล้วถามคุณ",
        isProposal: true,
        why: "ยังตั้งเพดานไม่ได้ แอปจึงไม่หยุดเองเมื่อถึงยอดใด",
      },
      { title: "ดูค่าใช้จ่ายละเอียด", hint: "แยกตามโมเดลและตามงาน", why: "ดูยอดที่มีได้ที่หน้า “ประวัติงาน”" },
      {
        title: "ดูบันทึกกิจกรรม",
        hint: "ไทม์ไลน์ของสิ่งที่ผู้ช่วยทำ",
        isProposal: true,
        why: "หน้านี้ยังไม่เปิดในรุ่นนี้",
      },
    ],
  },
];

type Props = {
  /** What can be set at once, above the list. */
  quick?: (close: () => void) => ReactNode;
  onGo: (page: string) => void;
};

export function OptionsMenu({ quick, onGo }: Props) {
  const { isOpen, setIsOpen, close, box, trigger, onKeyDown } = usePopup();
  return (
    <div className="cwrap optwrap" ref={box} onKeyDown={onKeyDown}>
      <button
        ref={trigger}
        type="button"
        className="btn ghost ag-pill"
        aria-haspopup="dialog"
        aria-expanded={isOpen}
        aria-label="ตัวเลือกเพิ่มเติม"
        title="ตัวเลือกเพิ่มเติม"
        onClick={() => setIsOpen((o) => !o)}
      >
        ⋯ ตัวเลือก
      </button>
      {isOpen && (
        <div className="cpop optpop" role="dialog" aria-label="ตัวเลือกเพิ่มเติม">
          {quick?.(close)}
          {GROUPS.map((group) => (
            <section key={group.title}>
              <h4>{group.title}</h4>
              {group.items.map((item) => (
                <button
                  key={item.title}
                  type="button"
                  className="ag-mi"
                  // Not `disabled`: the reason must be reachable by keyboard and screen reader.
                  aria-disabled={item.why ? true : undefined}
                  onClick={() => item.page && onGo(item.page)}
                >
                  <span>
                    <b>
                      {item.title} {item.isProposal && <span className="tag">ข้อเสนอ</span>}
                    </b>
                    <small>{item.hint}</small>
                    {item.why && <small className="opt-why">ยังใช้ไม่ได้ — {item.why}</small>}
                  </span>
                </button>
              ))}
            </section>
          ))}
        </div>
      )}
    </div>
  );
}
