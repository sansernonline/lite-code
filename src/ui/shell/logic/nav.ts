import { modifierLabel } from "./shortcuts";

export type Os = "windows" | "mac" | "linux";
export type PageRef = { id: string; label: string };
export type PageGroup = { title: string; pages: PageRef[] };
export type SearchResult = { groups: PageGroup[]; emptyMessage?: string };

export const RAIL_ITEMS: PageRef[] = [
  { id: "home", label: "แชต" },
  { id: "run", label: "งานที่กำลังทำ" },
  { id: "out", label: "ไฟล์ที่ได้" },
  { id: "acct", label: "โมเดลและบัญชี" },
];

export const RAIL_FOOTER: PageRef[] = [
  { id: "more", label: "เพิ่มเติม" },
  { id: "settings", label: "ตั้งค่า" },
];

const group = (title: string, pages: [string, string][]): PageGroup => ({
  title,
  pages: pages.map(([id, label]) => ({ id, label })),
});

export const PAGE_GROUPS: PageGroup[] = [
  group("คุยและสั่งงาน", [
    ["home", "แชต"],
    ["new", "เลือกแผนงานก่อนเริ่ม"],
    ["compare", "เทียบคำตอบหลายโมเดล"],
    ["build", "ตั้งงานทำซ้ำ / หลายผู้ช่วย"],
  ]),
  group("ดูว่างานไปถึงไหน", [
    ["run", "งานที่กำลังทำ"],
    ["ask", "คำขอที่รออนุมัติ"],
    ["dag", "ลำดับขั้นของงาน"],
    ["swarm", "ผู้ช่วยหลายตัวทำพร้อมกัน"],
    ["loops", "งานที่ทำซ้ำเอง"],
    ["activity", "บันทึกกิจกรรม"],
  ]),
  group("ผลที่ได้จากงาน", [
    ["out", "ไฟล์ที่ได้จากงาน"],
    ["xevid", "สรุปการทำงานแต่ละรอบ"],
    ["vcs", "ย้อนไฟล์กลับ"],
  ]),
  group("สอนและเสริมความสามารถ", [
    ["lib", "ภาพรวมความสามารถ"],
    ["agents", "ผู้ช่วยสำเร็จรูป (Agents)"],
    ["wf", "ขั้นตอนสำเร็จรูป"],
    ["skills", "ทักษะ (Skills)"],
    ["hooks", "ตัวทำอัตโนมัติ (Hooks)"],
    ["tools", "เครื่องมือเสริม (MCP)"],
    ["memory", "ความจำ"],
  ]),
  group("โมเดล บัญชี และโควตา", [
    ["acct", "ภาพรวมบัญชี"],
    ["conn", "การเชื่อมต่อ (API key)"],
    ["models", "รายการโมเดล"],
    ["xacct", "บัญชีผู้ให้บริการ"],
    ["quota", "โควตาและโมเดลสำรอง"],
    ["ext", "ผู้ช่วยภายนอก (CLI)"],
  ]),
  group("ความปลอดภัยของเครื่อง", [
    ["safe", "ระดับความระวัง"],
    ["policy", "กฎอนุญาตคำสั่ง"],
    ["files", "โฟลเดอร์และสิทธิ์ไฟล์"],
    ["audit", "บันทึกการเข้าถึงไฟล์"],
  ]),
  group("เงินและประวัติ", [
    ["hist", "ประวัติงาน"],
    ["usage", "ค่าใช้จ่ายละเอียด"],
  ]),
  group("เครื่องและการเชื่อมต่อ", [
    ["server", "ภาพรวม server"],
    ["devices", "อุปกรณ์"],
    ["unattended", "โหมดไม่มีคนเฝ้า"],
    ["notify", "การแจ้งเตือน"],
  ]),
  group("ตั้งค่าและช่วยเหลือ", [
    ["settings", "ตั้งค่าทั่วไป"],
    ["brain", "Mini Brain"],
    ["legend", "ความหมายของจุดสถานะ"],
  ]),
];

export const pageLabel = (id: string) => PAGE_GROUPS.flatMap((g) => g.pages).find((p) => p.id === id)?.label ?? id;

// The requirement codes of the mockup's pages (its `FRS` table), shown beside the description in expert mode.
export const PAGE_CODES: Record<string, string> = {
  new: "FR-EASE-02/03/04/12",
  compare: "FR-UI-05 · FR-UI-15",
  build: "FR-LOOP · FR-ORCH · FR-UI-12",
  run: "FR-EASE-05 · FR-STAT",
  ask: "FR-STAT-08 · FR-EASE-06",
  dag: "FR-DAG",
  swarm: "FR-ORCH · FR-VCS-05",
  loops: "FR-LOOP",
  activity: "FR-OBS-09 · FR-SRV-15",
  out: "FR-EVID",
  xevid: "FR-EVID",
  vcs: "FR-VCS",
  lib: "FR-WF · FR-AGT · FR-SKL",
  agents: "FR-AGT",
  wf: "FR-WF",
  skills: "FR-SKL",
  hooks: "FR-HOOK",
  tools: "FR-TOOL",
  memory: "FR-MEM",
  acct: "FR-ACCT · FR-QUOTA · FR-CONN",
  conn: "FR-CONN",
  models: "FR-MDL",
  xacct: "FR-ACCT",
  quota: "FR-QUOTA",
  ext: "FR-EXT",
  safe: "FR-EXEC · FR-SBX · FR-FS · FR-DATA",
  policy: "FR-EXEC · FR-SBX",
  files: "FR-FS",
  audit: "FR-FS-16",
  hist: "FR-OBS · FR-STAT-12",
  usage: "FR-OBS-02/03",
  server: "FR-SRV-01/02/05/07",
  devices: "FR-SRV-06/08",
  unattended: "FR-SRV-11",
  notify: "FR-SRV-12",
  settings: "FR-UI-03/04 · FR-DATA · FR-EASE-13 · FR-SRV-10",
  brain: "FR-BRAIN",
  legend: "FR-STAT-01…12",
};

// The tabs of the mockup's page groups.
const TAB_GROUPS = [
  ["run", "ask", "dag", "swarm", "loops", "activity"],
  ["hist", "usage"],
  ["acct", "conn", "models", "xacct", "quota", "ext"],
  ["safe", "policy", "files", "audit"],
  ["settings", "brain"],
];

export const tabsOf = (id: string): string[] => TAB_GROUPS.find((group) => group.includes(id)) ?? [];

// The approval page's tabs keep the name their test case gives them (TC-STAT-008).
export const tabsLabel = (id: string): string => {
  const title = PAGE_GROUPS.find((g) => g.pages.some((p) => p.id === id))?.title ?? "";
  return tabsOf(id).includes("ask") ? `หน้าที่${title}` : `หน้าในหมวด${title}`;
};

export const searchPages = (query: string, os: Os): SearchResult => {
  const words = query.toLowerCase().split(/\s+/).filter(Boolean);
  if (!words.length) return { groups: PAGE_GROUPS };

  const matches = (p: PageRef) => words.every((w) => `${p.label} ${p.id}`.toLowerCase().includes(w));
  const groups = PAGE_GROUPS.map((g) => ({ ...g, pages: g.pages.filter(matches) })).filter((g) => g.pages.length);
  if (groups.length) return { groups };

  return {
    groups,
    emptyMessage: `ไม่พบหน้าที่ตรงกับ “${query.trim()}” — ลองคำสั้นลง หรือกด ${modifierLabel(os)} K เพื่อค้นคำสั่งด้วย`,
  };
};
