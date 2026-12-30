/** A request core holds, as the screens show and count it. */
import type { PendingDecision } from "../../core/status/models";
import { READ_TOOLS, type PendingRequest, type RiskConcern } from "../../core/tools/commands";
import type { BrainReason } from "../../core/brain/brain";
import { REASONS } from "../brain/brain-text";

// Maps: the model chooses the names looked up, `__proto__` among them.
const TOOL_LABEL = new Map(
  Object.entries({
    fs_read: "อ่านไฟล์",
    fs_write: "เขียนไฟล์",
    fs_list: "ดูรายการในโฟลเดอร์",
    fs_search: "ค้นในโฟลเดอร์",
    shell: "รันคำสั่ง",
    web: "เปิดหน้าเว็บ",
    code: "รันโปรแกรม",
  }),
);
export const nameOf = (toolKey: string) => toolKey.replace("builtin:", "");
export const toolLabel = (toolKey: string) => TOOL_LABEL.get(nameOf(toolKey)) ?? nameOf(toolKey);

/** These write files or run programs (core `Func::changes`). */
export const CHANGING = ["fs_write", "shell", "code"];

// Characters that show as nothing or reorder text: controls, format marks, every space but U+0020,
// blank letters and variation selectors.
const HIDDEN =
  /(?![\n\t ])[\p{Cc}\p{Cf}\p{Zs}\p{Zl}\p{Zp}\u034F\u115F\u1160\u17B4\u17B5\u180B-\u180F\u2800\u3164\uFFA0\uFE00-\uFE0F\uFFF0-\uFFF8\p{Default_Ignorable_Code_Point}]/gu;
// A run this long pushes what follows out of the box, so it is folded into its count.
const BLANK_RUN =
  /[\s\p{Cc}\p{Cf}\p{Zs}\u034F\u115F\u1160\u17B4\u17B5\u180B-\u180F\u2800\u3164\uFFA0\uFE00-\uFE0F\uFFF0-\uFFF8\p{Default_Ignorable_Code_Point}]{40,}/gu;

const code = (c: string) => `\\u{${c.codePointAt(0)!.toString(16).toUpperCase().padStart(4, "0")}}`;

function folded(run: string) {
  const odd = [...new Set(run.match(HIDDEN))].slice(0, 3).map(code).join(" ");
  return `[เว้นว่าง ${[...run].length} ตัว${odd && ` ${odd}`}]`;
}

export const visible = (text: string) => text.replace(BLANK_RUN, folded).replace(HIDDEN, code);

/** Every argument in full. Names stay apart from values, so no value can pass for another one. */
export function argEntries(args: unknown): [name: string, value: string][] {
  if (typeof args !== "object" || args === null) return [["", visible(JSON.stringify(args) ?? "")]];
  return Object.entries(args).map(([name, value]) => [
    visible(name),
    visible(typeof value === "string" ? value : JSON.stringify(value)),
  ]);
}

/** FR-EXEC-04 levels 1–4; core counts from 0 and gives none for a web address. */
export const levelOf = ({ risk }: PendingRequest) => (risk === null ? 2 : risk + 1);

/** Mini Brain held this one, or the whole chat: nothing the user allows for later changes that. */
const isHeld = ({ advice, asksEveryTime }: PendingRequest) =>
  asksEveryTime || advice?.kind === "raised" || advice?.kind === "failed";

/** `isOnceOnly`: core asks again next time whatever is chosen (level 3 up, outside content, or held). */
export function scopesOf(request: PendingRequest) {
  const isHard = levelOf(request) >= 3;
  return {
    isHard,
    isOnceOnly: isHard || request.outside || isHeld(request),
    canAlways: !CHANGING.includes(nameOf(request.toolKey)),
  };
}

const CONCERNS: Record<RiskConcern, string> = {
  deletes_data: "อาจลบหรือเขียนทับข้อมูล",
  sends_data_out: "อาจส่งข้อมูลออกจากเครื่องนี้",
  changes_live_system: "อาจเปลี่ยนระบบที่ใช้งานจริง",
  runs_unknown_code: "อาจรันโค้ดที่มาจากภายนอก",
  changes_machine: "อาจเปลี่ยนการตั้งค่าของเครื่อง",
};
/** Where the words for a message do not fit a command. */
const RISK_REASONS: Partial<Record<BrainReason, string>> = {
  not_local: "ยืนยันไม่ได้ว่าโมเดลนี้รันในเครื่อง จึงไม่ส่งคำสั่งให้",
  too_large: "คำสั่งหรือคำตอบยาวเกินกำหนด",
  bad_body: "อ่านคำตอบของโมเดล หรือการตั้งค่าของ Mini Brain ไม่ได้",
  cancelled: "ถูกหยุดก่อนประเมินเสร็จ",
};

/** What Mini Brain did to this request, for the card. Only our own words: a command can write what a model says. */
export function adviceLines({ advice, asksEveryTime }: PendingRequest): string[] {
  const lines = [];
  if (advice?.kind === "raised")
    lines.push(`Mini Brain เตือนว่าคำสั่งนี้เสี่ยงกว่าที่กฎอ่านได้: ${CONCERNS[advice.concern]}`);
  if (advice?.kind === "failed") {
    const why = RISK_REASONS[advice.reason] ?? REASONS[advice.reason];
    lines.push(`Mini Brain ประเมินคำสั่งนี้ไม่ได้ จึงถือว่าเสี่ยงสูงสุดไว้ก่อน — ${why}`);
  }
  if (asksEveryTime)
    lines.push(
      "Mini Brain ยับยั้งคำสั่งในแชตนี้ 3 ครั้งติดกัน หรือครบ 20 ครั้ง — แชตนี้จึงกลับไปถามทุกครั้งจนกว่าจะปิดแอป",
    );
  return lines;
}

const AFTER_OUTSIDE = " หลังแชตอ่านเนื้อหาภายนอกจะถามใหม่";
const READ_WHY =
  "การอ่านไฟล์และโฟลเดอร์ถามเมื่อคุณตั้งการอนุมัติของเครื่องมือนี้เป็น “ถามทุกครั้ง” หรือเป็นไฟล์ที่ต้องถามก่อนอ่าน";
const WHY = new Map(
  Object.entries({
    fs_read: READ_WHY,
    fs_list: READ_WHY,
    fs_search: READ_WHY,
    web: "การเปิดหน้าเว็บส่งที่อยู่ออกจากเครื่อง จึงถามก่อน เว้นแต่คุณตั้งให้อนุมัติอัตโนมัติ และแชตยังไม่ได้อ่านเนื้อหาภายนอก",
    fs_write: `การเขียนไฟล์เปลี่ยนข้อมูลในเครื่อง จึงถามก่อน เว้นแต่คุณพิมพ์เส้นทางนี้ไว้ในรายการที่ไม่ต้องถาม หรืออนุญาตตลอดรอบนี้ไว้${AFTER_OUTSIDE}`,
    shell: `การรันคำสั่งเปลี่ยนแปลงเครื่องได้ จึงถามก่อน เว้นแต่คุณพิมพ์คำสั่งนี้ไว้ในรายการที่ไม่ต้องถาม หรืออนุญาตตลอดรอบนี้ไว้${AFTER_OUTSIDE}`,
    code: `โปรแกรมที่โมเดลเขียนต้องถามก่อน เว้นแต่คุณอนุญาตตลอดรอบนี้ไว้ รายการที่พิมพ์ไว้ไม่ครอบคลุม${AFTER_OUTSIDE}`,
  }),
);
const HELD_WHY = "Mini Brain ยับยั้งไว้ จึงต้องถามคุณก่อน แม้คุณเคยอนุญาตไว้แล้ว";
const FAILED_WHY = "Mini Brain ประเมินคำสั่งนี้ไม่ได้ จึงต้องถามคุณก่อน แม้คุณเคยอนุญาตไว้แล้ว";
export const whyOf = (request: PendingRequest) =>
  isHeld(request)
    ? request.advice?.kind === "failed"
      ? FAILED_WHY
      : HELD_WHY
    : (WHY.get(nameOf(request.toolKey)) ?? "");

/** What allowing it does to files or the machine, as core does it (`tools/files.rs`, `run.rs`, `web.rs`). */
export function effectOf({ toolKey, target }: PendingRequest): string {
  const place = visible(target);
  switch (nameOf(toolKey)) {
    case "fs_write":
      return `${writeEffect(target)} ถ้ามีไฟล์นี้อยู่แล้ว เนื้อหาเดิมจะถูกเขียนทับ แต่แอปเก็บสำเนาไฟล์เดิมไว้ก่อนแก้ครั้งแรกของรอบนี้ และลบสำเนาเมื่อเปิดแอปครั้งถัดไป`;
    case "fs_read":
      return `จะอ่านไฟล์ ${place} แล้วส่งเนื้อหาให้โมเดลในแชตนี้ ไม่แก้ไฟล์`;
    case "fs_list":
      return `จะดูรายชื่อในโฟลเดอร์ ${place} แล้วส่งให้โมเดลในแชตนี้ ไม่แก้ไฟล์`;
    case "fs_search":
      return `จะค้นใน ${place} แล้วส่งสิ่งที่พบให้โมเดลในแชตนี้ ไม่แก้ไฟล์`;
    case "web":
      return `จะเปิด ${place} ที่อยู่นี้จะถูกส่งออกจากเครื่อง และเนื้อหาที่ได้จะส่งให้โมเดลในแชตนี้`;
    case "shell":
    case "code":
      return `จะรัน${nameOf(toolKey) === "code" ? "โปรแกรม" : "คำสั่ง"}ด้านล่างในเครื่องนี้ ซึ่งอาจแก้หรือลบไฟล์ได้ และแอปไม่ได้เก็บสำเนาไฟล์ไว้ก่อนรัน`;
    default:
      return "";
  }
}

/** Core has written hidden characters out as `\u{200B}` by now: that backslash is part of a name. */
const LAST_SEPARATOR = /[\\/](?!u\{[0-9A-F]+\})(?!.*[\\/](?!u\{[0-9A-F]+\}))/i;

function writeEffect(target: string) {
  const cut = target.startsWith("/") ? target.lastIndexOf("/") : target.search(LAST_SEPARATOR);
  const folder = visible(target.slice(0, Math.max(cut, 0)));
  return `จะเขียนไฟล์ “${unquoted(target.slice(cut + 1))}”${folder && ` ในโฟลเดอร์ ${folder}`}`;
}

export function decisionOf(request: PendingRequest): PendingDecision {
  const name = nameOf(request.toolKey);
  return {
    id: request.pendingId,
    workItemId: request.conversationId,
    source: "chat",
    kind: name === "fs_write" ? "write_approval" : "command_approval",
    risk: levelOf(request),
    // The batch takes reads only: a command may reach the network, and nothing says it will not.
    usesNetwork: !READ_TOOLS.includes(name),
    touchesOutsideFolder: request.outside,
    waitingSince: request.waitingSince,
    resolvedAt: null,
    outcome: null,
  };
}

/** TC-TOOL-019, the same words core refuses with. */
export const ALWAYS_REFUSED =
  "เครื่องมือนี้เขียนไฟล์หรือรันคำสั่ง — ระบบอนุญาตเสมอได้เฉพาะรายเส้นทางที่คุณพิมพ์เอง ดูวิธีที่ “ไม่ต้องถามเส้นทางนี้อีก”";

const TITLE_CHARS = 30;
const unquoted = (text: string) => visible(text).replace(/["“”„‟«»]/g, "'");

/** A chat title put between our quotes: short, and unable to close them. */
export function quotedTitle(title: string) {
  const chars = Array.from(unquoted(title));
  return chars.length > TITLE_CHARS ? `${chars.slice(0, TITLE_CHARS).join("")}…` : chars.join("");
}
