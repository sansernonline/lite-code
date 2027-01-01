/** Which model a chat goes to. It never moves to another one by itself (NFR-SEC). */
import type { StoredMessage } from "../../../core/chat/history";
import { modelChoices, type ModelChoice } from "../../../core/chat/models";
import type { ConnectionsState } from "../../connections/connections-store";
import type { Chooser, ChatRoute } from "../../../core/chat/turn";
import { createStore } from "../../store";

export interface Remembered {
  id: string;
  label: string;
  by?: Chooser;
  /** Picked on the new chat screen and not sent yet. */
  isNext?: boolean;
}

interface Known {
  /** Picked or used in this chat. */
  own?: Remembered;
  /** The last one picked or used anywhere. */
  picked?: Remembered;
  /** The model of the chat's last answer. */
  lastLabel?: string;
  /** Unset: nobody knows where it was written. */
  isLastLocal?: boolean;
}

/** The chat and the plan page say this in the same words (TC-EASE-021). */
export const NO_MODEL =
  "ยังไม่มีโมเดลที่ใช้ได้ — เชื่อมต่อผู้ให้บริการก่อนที่หน้า “การเชื่อมต่อ (API key)” หรือติดตั้งโมเดลในเครื่อง";

const isLocal = (c: ModelChoice) => c.route.dataRoute === "on_device";

/**
 * `undefined` when nobody knows: older records hold 0 for models that Ollama ran on its servers, and an
 * unknown price may be of a local connection that could not be confirmed, also one removed since.
 */
export const isWrittenHere = (costUsdMicros: number | null | undefined) => (costUsdMicros ? false : undefined);

/** What the picker offers; a connection whose list is not read offers nothing yet. */
export function choicesOf(items: ConnectionsState["items"], models: ConnectionsState["models"]) {
  const lists = Object.entries(models).map(([id, m]) => [id, m.status === "ready" ? m.list : []]);
  return modelChoices(items, Object.fromEntries(lists));
}

/** The first model only when nothing is known; `missing` names the one that is not there. */
export function chooseModel(choices: readonly ModelChoice[], { own, picked, lastLabel, isLastLocal }: Known) {
  const found = (wanted: Remembered) => {
    const choice = choices.find((c) => c.id === wanted.id);
    return { choice, missing: choice ? undefined : wanted.label };
  };
  if (own) return found(own);
  if (lastLabel) {
    const named = choices.filter((c) => c.route.modelLabel === lastLabel);
    const choice = named.find(isLocal) ?? (isLastLocal === false && named.length === 1 ? named[0] : undefined);
    return { choice, missing: choice ? undefined : lastLabel };
  }
  return picked ? found(picked) : { choice: choices[0], missing: undefined };
}

/** What to do about the model `chooseModel` calls missing. */
export function missingNote(choices: readonly ModelChoice[], { own, lastLabel }: Known, missing: string) {
  const isOffered = !own && !!lastLabel && choices.some((c) => c.route.modelLabel === lastLabel);
  return isOffered
    ? `แชตนี้เคยใช้ ${missing} — เลือกอีกครั้งที่ปุ่มโมเดลเพื่อยืนยันปลายทาง`
    : `โมเดลที่เลือกไว้ (${missing}) ใช้ไม่ได้ตอนนี้ — เปิดปลายทางของมันแล้วกดลองอีกครั้ง หรือเลือกโมเดลอื่นที่ปุ่มโมเดล`;
}

/** Who chose what `chooseModel` returns; `undefined` for a choice kept without that. */
export function chooserOf({ own, picked, lastLabel }: Known, isNewChat: boolean): Chooser | undefined {
  if (own) return own.by;
  if (lastLabel || !picked) return "system";
  if (picked.by !== "user") return picked.by;
  return isNewChat && picked.isNext ? "user" : "carried";
}

const LAST_KEY = "ui.model";
const CHATS_KEY = "ui.chatModels";
// As many as the chat list shows.
const MAX_CHATS = 200;

const parse = (text: string | null): unknown => {
  try {
    return JSON.parse(text ?? "null");
  } catch {
    return null;
  }
};
const isRemembered = (value: unknown): value is Remembered =>
  typeof (value as Remembered | null)?.id === "string" && typeof (value as Remembered).label === "string";

export function createModelMemory(storage: Pick<Storage, "getItem" | "setItem">) {
  const chats = () => {
    const stored = parse(storage.getItem(CHATS_KEY));
    return new Map(Array.isArray(stored) ? (stored as [string, Remembered][]) : []);
  };
  const keep = (chatId: string, value: Remembered) => {
    const all = chats();
    all.delete(chatId);
    all.set(chatId, value);
    storage.setItem(CHATS_KEY, JSON.stringify([...all].slice(-MAX_CHATS)));
  };
  return {
    of: (chatId: string) => {
      const value = chats().get(chatId);
      return isRemembered(value) ? value : undefined;
    },
    last: () => {
      const value = parse(storage.getItem(LAST_KEY));
      return isRemembered(value) ? value : undefined;
    },
    /** A pick by the user, the only thing that changes the last pick. */
    remember(chatId: string | null, { id, label }: Remembered, by?: Chooser) {
      const isNext = (!chatId && by === "user") || undefined;
      storage.setItem(LAST_KEY, JSON.stringify({ id, label, by, isNext }));
      if (chatId) keep(chatId, { id, label, by });
    },
    sent: (chatId: string, { id, label }: Remembered, by?: Chooser) => keep(chatId, { id, label, by }),
    /** The new chat screen's pick went out with its first message. */
    used() {
      const value = parse(storage.getItem(LAST_KEY));
      if (isRemembered(value)) storage.setItem(LAST_KEY, JSON.stringify({ ...value, isNext: undefined }));
    },
  };
}

/** Picks being checked, by the key of their chat: they outlive the page, and only the last one counts. */
export const checkingPicks = createStore<{ byChat: Record<string, string | undefined> }>({ byChat: {} });

/** The model the open chat would send to, its connection for the chip, and who would sum the chat up. */
export const activeModel = createStore<{ connectionId?: string; route?: ChatRoute; summarizer?: ModelChoice }>({});

/** The last answer of the chat's model, not one of Mini Brain's own. */
export const lastOfModel = (rows: readonly StoredMessage[]) =>
  rows.filter((m) => m.role === "assistant" && m.modelLabel && !m.brainAnswer).at(-1);

/**
 * The model that has read the chat so far, which is the one to sum it up; not one that was only
 * picked, or whose name could mean another account. `undefined` when it is not known.
 */
export function summarizerOf(rows: readonly StoredMessage[], choices: readonly ModelChoice[]) {
  const isWhole = (m: StoredMessage) => m.turnStatus === "done" && m.status === "complete";
  const label = lastOfModel(rows.filter(isWhole))?.modelLabel;
  const named = choices.filter((c) => c.route.modelLabel === label);
  return named.length === 1 ? named[0] : undefined;
}
