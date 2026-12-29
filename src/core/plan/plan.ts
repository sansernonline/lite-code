/** The parts of a plan, read from a model's answer. It is outside text: nothing here makes markup of it. */
export const PLAN_HEADINGS = ["เป้าหมาย", "ไฟล์ที่จะแก้", "ขั้นตอน", "วิธีตรวจว่าเสร็จ", "ความเสี่ยง"] as const;
type Heading = (typeof PLAN_HEADINGS)[number];

export type PlanBlock =
  | { kind: "text"; text: string }
  | { kind: "code"; text: string }
  /** `start`: the number of the first item; `null` when it is not numbered. */
  | { kind: "list"; start: number | null; indent: number; items: string[] };

export interface PlanView {
  title: string;
  /** What the model wrote before the first part. */
  intro: PlanBlock[];
  sections: { heading: Heading; blocks: PlanBlock[] }[];
  goal: string;
  fileCount: number;
  stepCount: number;
}

const FENCE = /^\s*(?:`{3,}|~{3,})\s*(.*)$/;
const ITEM = /^( *)(?:[-*+•]|(\d+)[.)])\s+(.*)$/;
const DEFAULT_TITLE = "แผนการแก้";
const isNone = (text: string) => /^ไม่มี(?![\p{L}\p{M}.])/u.test(text);

/** The words of a heading line; `null` for any other line. */
function headingOf(line: string) {
  const found = /^ {0,3}#{1,6}\s+(.+?)\s*#*\s*$/.exec(line) ?? /^\s*\*\*(.+?)\*\*:?\s*$/.exec(line);
  return found && found[1].replace(/\*\*/g, "").trim();
}

function partOf(heading: string): Heading | undefined {
  const name = heading
    .replace(/^\d+[.)]\s*/, "")
    .replace(/\s*:$/, "")
    .replace(/^(วิธีตรวจว่าเสร็จ)จริง$/, "$1");
  return PLAN_HEADINGS.find((each) => each === name);
}

function blocksOf(lines: readonly string[]): PlanBlock[] {
  const blocks: PlanBlock[] = [];
  let isCode = false;
  let isNew = true;
  for (const raw of lines) {
    const line = raw.replace(/\t/g, "    ");
    const last = blocks.at(-1);
    const fence = FENCE.exec(line);
    if (fence) {
      isCode = !isCode;
      isNew = true;
      // The model reads what is written on these lines too, so the user must see it.
      if (isCode) blocks.push({ kind: "code", text: fence[1] });
      else if (fence[1] && last?.kind === "code") last.text += (last.text && "\n") + fence[1];
      continue;
    }
    if (isCode && last?.kind === "code") {
      last.text += (last.text && "\n") + raw;
      continue;
    }
    if (!line.trim()) {
      isNew = true;
      continue;
    }
    const item = ITEM.exec(line);
    const indent = /^ */.exec(line)![0].length;
    if (last?.kind === "list" && indent > last.indent + 1) {
      last.items[last.items.length - 1] += `\n${item ? `– ${item[3]}` : line.trim()}`;
    } else if (item) {
      const start = item[2] ? Number(item[2]) : null;
      if (last?.kind === "list" && (last.start === null) === (start === null)) last.items.push(item[3]);
      else blocks.push({ kind: "list", start, indent, items: [item[3]] });
    } else {
      const text = headingOf(line) ?? line.trim();
      if (last?.kind === "text" && !isNew) last.text += `\n${text}`;
      else blocks.push({ kind: "text", text });
    }
    isNew = false;
  }
  return blocks;
}

const itemsOf = (blocks: readonly PlanBlock[], isWanted: (start: number | null) => boolean = () => true) =>
  blocks.flatMap((block) => (block.kind === "list" && isWanted(block.start) ? block.items : []));

/** `null` when the files are described but not listed, so they cannot be counted. */
function countFiles(blocks: readonly PlanBlock[]) {
  const items = itemsOf(blocks);
  if (items.length) return items.filter((item) => !isNone(item)).length;
  const [first] = blocks;
  return first?.kind === "text" && isNone(first.text) ? 0 : null;
}

/** The lines of each part; `null` when a part is written twice. */
function split(lines: readonly string[]) {
  const parts = new Map<Heading, string[]>();
  const intro: string[] = [];
  let title = "";
  let open = intro;
  let isCode = false;
  for (const line of lines) {
    if (FENCE.test(line)) isCode = !isCode;
    const heading = isCode ? null : headingOf(line);
    const part = heading ? partOf(heading) : undefined;
    if (part) {
      if (parts.has(part)) return null;
      parts.set(part, (open = []));
    } else if (heading && !title && open === intro) title = heading;
    else open.push(line);
  }
  return { parts, intro, title };
}

/** `null` when the answer is not a whole plan; it is then an ordinary answer. */
export function readPlan(answer: string): PlanView | null {
  const wrapped = /^```(?:markdown|md)\r?\n([\s\S]*?)\r?\n```$/.exec(answer.trim());
  const found = split((wrapped?.[1] ?? answer).split(/\r?\n/));
  if (!found) return null;
  const sections = PLAN_HEADINGS.map((heading) => ({ heading, blocks: blocksOf(found.parts.get(heading) ?? []) }));
  if (sections.some((section) => !section.blocks.length)) return null;
  const [goal, files, steps] = sections;
  const numbered = itemsOf(steps.blocks, (start) => start !== null).length;
  const stepCount = numbered || itemsOf(steps.blocks).length;
  const fileCount = countFiles(files.blocks);
  if (!stepCount || fileCount === null) return null;
  const [first] = goal.blocks;
  return {
    title: found.title || DEFAULT_TITLE,
    intro: blocksOf(found.intro),
    sections,
    goal: first.kind === "list" ? first.items[0] : first.text,
    fileCount,
    stepCount,
  };
}
