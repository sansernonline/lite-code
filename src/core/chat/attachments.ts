/** Files attached to questions, and how much of each a request takes (FR-CTX-09). */
import { fileTokens, planCompaction, tokensOfAll, USABLE_SHARE, type Compaction } from "../context/compaction/plan";
import type { Invoke } from "../secrets";
import { nameForModel, type CanonicalMessage, type ContentBlock } from "../schema/content";
import type { ChatRoute } from "./turn";

export type AttachmentBlock = Extract<ContentBlock, { type: "attachment" }>;

export type Attached =
  | { status: "added"; attachmentId: string; name: string; mime: string; tokens: number }
  | { status: "refused"; name: string; code: string };

interface Wanted {
  attachmentId: string;
  conversationId: string | null;
  question: string;
  maxTokens: number | null;
}

export interface Content {
  text: string | null;
  data: string | null;
  isPartial: boolean;
  tokens: number;
  /** An image that found no room beside the newer ones. */
  isLeftOut?: boolean;
}

export function tauriAttachments(invoke: Invoke) {
  return {
    /** The core opens the file box; `null` when the user closes it. */
    add: (conversationId: string | null, takesImages: boolean) =>
      invoke("attachment_add", { conversationId, takesImages }) as Promise<Attached | null>,
    remove: async (attachmentId: string) => void (await invoke("attachment_remove", { attachmentId })),
    content: (wanted: Wanted) => invoke("attachment_content", { wanted }) as Promise<Content>,
    /** Why this chat, with the files waiting to go, may not go to the model of `route`; the core finds out where that runs. */
    refusal: async (conversationId: string | null, waiting: readonly AttachmentBlock[], route: ChatRoute) => {
      const attachmentIds = waiting.map((a) => a.attachmentId);
      const models = [{ connectionId: route.connection.id, model: route.model }];
      const name = await invoke("attachment_held_back", { conversationId, attachmentIds, models });
      return typeof name === "string" ? refusalText("attachment_local_only", name) : null;
    },
  };
}
export type Attachments = ReturnType<typeof tauriAttachments>;

export const isImage = (mime: string) => mime.startsWith("image/");

export const attachmentsOf = (blocks: readonly ContentBlock[]) =>
  blocks.filter((block): block is AttachmentBlock => block.type === "attachment");

export const noVision = (modelLabel: string) => `${modelLabel} อ่านรูปไม่ได้ — เปลี่ยนเป็นโมเดลที่รับรูป หรือเอารูปออก`;

const REFUSALS: Record<string, (name: string) => string> = {
  attachment_secret: () =>
    "แนบไม่ได้: ไฟล์นี้เป็นไฟล์ความลับที่ระบบไม่อ่านเสมอ — เลือกไฟล์อื่น หรือคัดลอกเฉพาะส่วนที่ต้องการวางเอง",
  attachment_outside: (name) =>
    `แนบ ${name} ไม่ได้ — ไฟล์อยู่นอกโฟลเดอร์ที่อนุญาต ให้สิทธิ์โฟลเดอร์ก่อนที่ โฟลเดอร์และสิทธิ์ไฟล์`,
  attachment_unsupported: (name) =>
    `แนบ ${name} ไม่ได้ — แนบได้เฉพาะไฟล์ข้อความ (UTF-8 หรือ UTF-16) และรูป png, jpg, gif, webp`,
  attachment_too_big: (name) => `แนบ ${name} ไม่ได้ — ไฟล์ใหญ่เกิน 20 MB`,
  attachment_missing: (name) => `แนบ ${name} ไม่ได้ — อ่านไฟล์ไม่ได้ ตรวจว่าไฟล์ยังอยู่ แล้วลองใหม่`,
  attachment_local_only: (name) =>
    `ไม่ส่ง ${name} ไปคลาวด์: โฟลเดอร์ของไฟล์ตั้งให้ส่งเฉพาะโมเดลในเครื่อง — เลือกโมเดลในเครื่อง หรือเริ่มแชตใหม่โดยไม่แนบไฟล์นี้`,
};

/** A code the core answered with, or its own words when it is not one of these. */
export const refusalText = (code: string, name: string) => REFUSALS[code]?.(name) ?? `แนบ ${name} ไม่ได้ — ${code}`;

// Of the window: what the excerpts of long files get at most, and at least when the chat is already full.
const MAX_EXCERPT_SHARE = 0.3;
const MIN_EXCERPT_SHARE = 0.05;
// Of a model that does not say: a long file goes in part, which the model is told.
const DEFAULT_WINDOW = 32_000;
// The core sends 32 MiB at most (`max_body`); the rest is for the words. One image of 20 MB fits.
const MAX_IMAGE_CHARS = 28 * 1024 * 1024;

const withoutFiles = (messages: readonly CanonicalMessage[]) =>
  messages.map((m) => ({ ...m, blocks: m.blocks.filter((b) => b.type !== "attachment") }));

/**
 * A file named by two questions goes once, with the newer. Newest first, each text goes whole while it fits beside the rest of the chat with room for the
 * answer; one that does not is marked to go in part, with `tokens` its room.
 */
export function sized(
  messages: readonly CanonicalMessage[],
  contextWindow: number | null,
  kept: readonly Compaction[] = [],
): CanonicalMessage[] {
  const once = withoutRepeats(messages);
  const window = contextWindow ?? DEFAULT_WINDOW;
  // What a summary stands for takes no room of its own.
  const covered = Math.max(0, ...kept.map((c) => messages.findIndex((m) => m.id === c.throughMessageId) + 1));
  let left = window * USABLE_SHARE - tokensOfAll(withoutFiles(once.slice(covered)));
  const fit = (block: ContentBlock): ContentBlock => {
    if (block.type !== "attachment") return block;
    const room = Math.min(Math.max(left, window * MIN_EXCERPT_SHARE), window * MAX_EXCERPT_SHARE);
    const isPartial = !isImage(block.mime) && block.tokens > left && block.tokens > room;
    const tokens = isPartial ? Math.floor(room) : block.tokens;
    left -= tokens;
    return { ...block, tokens, isPartial };
  };
  return newestFirst(once, fit);
}

/** `change` sees the blocks from the last of the chat to the first; the order stays. */
function newestFirst(messages: readonly CanonicalMessage[], change: (block: ContentBlock) => ContentBlock) {
  const result = [...messages];
  for (let i = result.length - 1; i >= 0; i--)
    result[i] = { ...result[i], blocks: [...result[i].blocks].reverse().map(change).reverse() };
  return result;
}

function withoutRepeats(messages: readonly CanonicalMessage[]) {
  const seen = new Set<string>();
  return newestFirst(messages, (block) => {
    if (block.type !== "attachment") return block;
    if (seen.has(block.attachmentId))
      return { type: "text", text: `[ไฟล์แนบ ${nameForModel(block.name)} อยู่กับข้อความถัดไป]` };
    seen.add(block.attachmentId);
    return block;
  });
}

const fileTokensOf = (messages: readonly CanonicalMessage[]) =>
  messages.flatMap((m) => attachmentsOf(m.blocks)).reduce((n, block) => n + fileTokens(block), 0);

/** What the files take when the next question goes: those `waiting` with it, and those of the chat. */
export function fileTokensToSend(
  messages: readonly CanonicalMessage[],
  waiting: AttachmentBlock[],
  contextWindow: number | null,
  kept: readonly Compaction[] = [],
) {
  const asked: CanonicalMessage = { id: "asked", role: "user", origin: "user", blocks: waiting };
  const sent = sized([...messages, asked], contextWindow, kept);
  const covered = planCompaction(sent, contextWindow, kept)?.count ?? 0;
  return { pending: fileTokensOf(sent.slice(-1)), history: fileTokensOf(sent.slice(covered, -1)) };
}

/** The content of every attachment that goes, by id; throws the words to show when one may not go. */
export async function contentsOf(
  messages: readonly CanonicalMessage[],
  { content }: Pick<Attachments, "content">,
  to: Pick<Wanted, "conversationId" | "question"> & {
    canSeeImages: boolean;
    /** The first messages, which a summary stands for: nothing reads them again. */
    readBefore?: number;
  },
): Promise<Map<string, Content>> {
  const { canSeeImages, readBefore = 0, ...wanted } = to;
  const found = new Map<string, Content>();
  let imageRoom = MAX_IMAGE_CHARS;
  const files = messages.slice(readBefore).flatMap((m) => attachmentsOf(m.blocks));
  // The newest first, so the oldest images give way. One at a time: each may be 20 MB.
  for (const { attachmentId, mime, name, tokens, isPartial } of files.reverse()) {
    if (isImage(mime) && !canSeeImages) continue;
    if (isImage(mime) && imageRoom < 0) {
      found.set(attachmentId, LEFT_OUT);
      continue;
    }
    try {
      const got = await content({ ...wanted, attachmentId, maxTokens: isPartial ? tokens : null });
      imageRoom -= got.data?.length ?? 0;
      found.set(attachmentId, isImage(mime) && imageRoom < 0 ? LEFT_OUT : got);
    } catch (error) {
      throw new Error(refusalText(String(error), name), { cause: error });
    }
  }
  return found;
}

const LEFT_OUT: Content = { text: null, data: null, isPartial: false, tokens: 0, isLeftOut: true };

/** For the user; the model is told in the place of each image. */
const leftOutWarning = (names: readonly string[]) =>
  `ไม่ได้ส่งรูป ${names.join(", ")} เพราะรูปในแชตรวมกันใหญ่เกินที่ส่งได้ในครั้งเดียว — ถ้าต้องใช้ ให้แนบอีกครั้งกับคำถามถัดไป โดยแนบรูปให้น้อยลง`;

/** `messages` as they are sent, the image bytes beside them and what the user has to know. */
export function filled(messages: readonly CanonicalMessage[], contents: ReadonlyMap<string, Content>) {
  const blobs: Record<string, string> = {};
  const leftOut: string[] = [];
  const fill = (block: ContentBlock): ContentBlock => {
    if (block.type !== "attachment") return block;
    const content = contents.get(block.attachmentId);
    // An image for a model that cannot see was not fetched; it is told there was one.
    if (!content && isImage(block.mime))
      return { type: "text", text: `[รูป ${nameForModel(block.name)} — โมเดลนี้อ่านรูปไม่ได้ จึงไม่ได้ส่ง]` };
    if (!content) return block;
    if (content.isLeftOut) {
      leftOut.push(block.name);
      const why = "รูปทั้งหมดรวมกันใหญ่เกินที่ส่งได้ในครั้งเดียว จึงไม่ได้ส่งรูปนี้";
      return { type: "text", text: `[รูป ${nameForModel(block.name)} — ${why}]` };
    }
    if (content.data !== null) blobs[block.attachmentId] = content.data;
    const { text, isPartial, tokens } = content;
    return { ...block, tokens, isPartial, ...(text !== null && { text }) };
  };
  const sent = messages.map((m) => ({ ...m, blocks: m.blocks.map(fill) }));
  return { messages: sent, blobs, warnings: leftOut.length ? [leftOutWarning(leftOut)] : [] };
}
