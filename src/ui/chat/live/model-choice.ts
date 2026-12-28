/** Which model a chat goes to. It never moves to another one by itself (NFR-SEC). */
import type { ModelChoice } from "../../../core/chat/models";
import { createStore } from "../../store";

export interface Remembered {
  id: string;
  label: string;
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

const isLocal = (c: ModelChoice) => c.route.dataRoute === "on_device";

/**
 * `undefined` when nobody knows: older records hold 0 for models that Ollama ran on its servers, and an
 * unknown price may be of a model of a local connection that could not be confirmed.
 */
export function isWrittenHere(costUsdMicros: number | null | undefined, hasLocalConnection = true) {
  const isElsewhere = costUsdMicros === null ? !hasLocalConnection : !!costUsdMicros;
  return isElsewhere ? false : undefined;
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
  return {
    of: (chatId: string) => {
      const value = chats().get(chatId);
      return isRemembered(value) ? value : undefined;
    },
    last: () => {
      const value = parse(storage.getItem(LAST_KEY));
      return isRemembered(value) ? value : undefined;
    },
    remember(chatId: string | null, { id, label }: Remembered) {
      storage.setItem(LAST_KEY, JSON.stringify({ id, label }));
      if (!chatId) return;
      const all = chats();
      all.delete(chatId);
      all.set(chatId, { id, label });
      storage.setItem(CHATS_KEY, JSON.stringify([...all].slice(-MAX_CHATS)));
    },
  };
}

/** The connection of the model the open chat would send to, for the chip. */
export const activeModel = createStore<{ connectionId?: string }>({});
