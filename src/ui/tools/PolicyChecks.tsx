/** What core checks before anything runs, as it is today (`policy/gate.rs`, `denylist.rs`, `paths.rs`). */
import { appChats } from "../chat/live/chat-store";
import { riskText } from "../brain/brain-text";
import { useLoad } from "../obs/use-load";
import { LockList } from "./LockList";

const CHECKS = [
  [
    "ตรวจสิทธิ์และเส้นทางคุ้มครอง (โค้ด · ด่านจริง)",
    "เส้นทางคุ้มครองตรวจก่อนรายการที่ไม่ต้องถามเสมอ · เข้าถึงได้เฉพาะโฟลเดอร์ที่ให้สิทธิ์",
  ],
  ["วิเคราะห์รูปคำสั่ง (โค้ด · ด่านจริง)", "อ่านคำสั่ง เทียบรายการปฏิเสธถาวรและรายการที่ไม่ต้องถาม แล้วกำหนดระดับ 1–4"],
  ["คนตัดสิน (ด่านสุดท้าย)", "การเขียนไฟล์และรันคำสั่งถามก่อน เว้นแต่คุณอนุญาตไว้เอง"],
];

const LEVELS = [
  ["1 อ่านอย่างเดียว", "ls -la src/", "อ่านไฟล์ตามที่ตั้งไว้ด้านล่าง · คำสั่งยังถาม"],
  ["2 เปลี่ยนแปลงที่ย้อนคืนได้", "mkdir reports", "ถามก่อน เว้นแต่คุณอนุญาตไว้เอง"],
  ["3 ย้อนคืนไม่ได้", "npm publish", "ถามก่อน อนุญาตได้ทีละครั้งจากหน้าจอ"],
  ["4 ทำลายล้าง", "rm -rf build/", "ถามทุกครั้ง · ที่อยู่ในรายการปฏิเสธถาวรถูกปฏิเสธ"],
];

const DENIED = [
  ["ลบทั้งระบบไฟล์", "rm -rf /"],
  ["เขียนทับอุปกรณ์บล็อก", "dd of=/dev/*"],
  ["จัดรูปแบบดิสก์", "mkfs, format"],
  ["แก้ค่าระบบที่ทำให้เครื่องบูตไม่ได้", "bootloader, registry บูต, /etc/fstab"],
  ["ปิดกลไกความปลอดภัยของ OS", "Defender, SIP, SELinux, ไฟร์วอลล์"],
  ["ดาวน์โหลดสคริปต์เข้าตัวแปลคำสั่งโดยตรง", "curl | sh"],
  ["เข้ารหัสไฟล์จำนวนมากในคราวเดียว", "ทุกเครื่องมือ"],
  ["แก้ไฟล์ตั้งค่าความปลอดภัยของ Lite Code", "ผู้ช่วยแก้ไม่ได้ด้วยเครื่องมือใด"],
];

const PROTECTED = [
  [".git/ · .hg/ · .svn/", "ไดเรกทอรีของระบบควบคุมเวอร์ชัน"],
  ["~/.lite-code/", "ไฟล์ตั้งค่าของ Lite Code เอง"],
  ["~/.bashrc · ~/.zshrc · $PROFILE", "ไฟล์ตั้งค่าเชลล์"],
  ["~/.npmrc", "ไฟล์ตั้งค่าตัวจัดการแพ็กเกจ"],
  ["*.pem · id_rsa · .ssh/", "กุญแจและใบรับรอง"],
];

export function CheckLayers() {
  const { data } = useLoad(() => appChats().brain.api.config(), "policy");
  return (
    <>
      <p className="sect">ตรวจก่อนรันทุกคำสั่ง</p>
      <div className="r14-plan">
        <ol>
          {CHECKS.map(([name, how]) => (
            <li key={name}>
              {name}
              <small>{how}</small>
            </li>
          ))}
        </ol>
      </div>
      <p className="hint">{riskText(data)}</p>
    </>
  );
}

export const RiskLevels = () => (
  <>
    <p className="sect">ระดับความเสี่ยง</p>
    <div className="tbl-scroll">
      <table>
        <thead>
          <tr>
            <th>ระดับ</th>
            <th>ตัวอย่าง</th>
            <th>ผล</th>
          </tr>
        </thead>
        <tbody>
          {LEVELS.map(([level, example, result]) => (
            <tr key={level}>
              <td>{level}</td>
              <td className="mono">{example}</td>
              <td>{result}</td>
            </tr>
          ))}
        </tbody>
      </table>
    </div>
    <p className="sect">รายการปฏิเสธถาวร — แก้ไม่ได้</p>
    <p className="hint r14-flat">ไม่มีการตั้งค่า ผู้ใช้ หรือโมเดลใดข้ามรายการนี้ได้</p>
    <LockList items={DENIED} />
    <p className="sect">เส้นทางคุ้มครอง — แก้ไม่ได้</p>
    <p className="hint r14-flat">รายการที่ไม่ต้องถามของคุณเปิดสิทธิ์เขียนที่นี่ไม่ได้</p>
    <LockList items={PROTECTED} />
  </>
);
