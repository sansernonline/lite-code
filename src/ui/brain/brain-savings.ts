import type { BrainStats } from "../../core/brain/brain";
import { formatMoney, type MoneySetting } from "../chat/logic/currency";

/** Never "0%" of some, nor "100%" of not quite all. */
function shareText(percent: number) {
  if (percent > 0 && percent < 1) return "<1%";
  if (percent > 99 && percent < 100) return ">99%";
  return `${Math.round(percent)}%`;
}

function savedText(usdMicros: number, money: MoneySetting) {
  const text = formatMoney(usdMicros, money);
  const isTiny = usdMicros > 0 && Number(text.slice(1)) === 0;
  if (!isTiny) return text;
  return money.currency === "USD" ? "<$0.001" : "<฿0.01";
}

/** The two figures of FR-BRAIN-15 as shown; an unknown price is never an amount. */
export function savingFigures(stats: BrainStats, money: MoneySetting) {
  const { answeredCount, selfAnsweredCount, savedUsdMicros, unknownSavingCount } = stats;
  const percent = answeredCount ? (selfAnsweredCount / answeredCount) * 100 : 0;
  const isAllUnknown = unknownSavingCount > 0 && unknownSavingCount === selfAnsweredCount;
  const leftOut = unknownSavingCount
    ? ` · ไม่นับ ${unknownSavingCount} ข้อความที่ไม่ทราบราคาหรือตอบก่อนเริ่มเก็บยอด`
    : "";
  return {
    share: {
      value: shareText(percent),
      percent,
      hint: `${selfAnsweredCount} จาก ${answeredCount} ข้อความที่ได้คำตอบแล้ว · นับสะสม รวมแชตที่นำเข้า ไม่รวมแชตที่ลบ · ข้อที่โมเดลใหญ่ตอบซ้ำไม่นับว่าตอบเอง`,
    },
    saving: {
      value: isAllUnknown ? "ไม่ทราบราคา" : savedText(savedUsdMicros, money),
      hint: `ยอดสะสม คิดจากคำถาม บริบท และคำตอบ ตามราคาของโมเดลที่จะถูกถามแทน · ไม่รวมเครื่องมือ การคิดของโมเดล และประวัติที่ต้องย่อ · ไม่ได้หักส่วนลดแคชของผู้ให้บริการ ยอดจริงจึงอาจต่ำกว่านี้${leftOut}`,
    },
  };
}
