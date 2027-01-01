/** Mini Brain as the chat sees it: the switches, the raw press, the last decision and the outage notice. */
import {
  tauriBrain,
  type BrainChange,
  type BrainConfig,
  type BrainDecision,
  type BrainOutcome,
  type BrainReason,
  type LargeModel,
  type RewriteChoice,
} from "../../core/brain/brain";
import type { TauriCore } from "../../core/providers/connections/tauri-client";
import { appLog } from "../app-log";
import { createStore } from "../store";

export type BrainChoice = "on" | "raw" | "off" | "allOff";
export interface BrainState {
  /** `null`: not read, or a core without Mini Brain. */
  config: BrainConfig | null;
  /** By chat id, `new` for the one not created yet: its own switch, and "ส่งดิบ" for the next message. */
  chats: Record<string, boolean | null>;
  raw: Record<string, boolean>;
  /** By chat id: an adjusted message goes without being shown first. */
  rewriteAuto: Record<string, boolean>;
  last: Record<string, BrainDecision>;
  notice: "down" | "key" | null;
  /** By chat: its last choice could not be kept. */
  errors: Record<string, string>;
}

const NOT_KEPT = "บันทึกตัวเลือก Mini Brain ไม่สำเร็จ — ลองเลือกอีกครั้ง";
const NOT_ADOPTED =
  "ปิด Mini Brain ของแชตนี้ไม่สำเร็จ — ข้อความนี้ส่งดิบให้แล้ว ถ้าไม่ต้องการใช้กับข้อความถัดไป เลือก “ปิดแชตนี้” อีกครั้ง";

/** The runtime answered, there is none to be in trouble, or it is only slow: as `Health` in src-tauri/src/brain/mod.rs. */
const ENDS_OUTAGE: (BrainReason | null)[] = [
  "no_connection",
  "too_large",
  "bad_body",
  "off_schema",
  "abstain",
  "too_slow",
];

export function createBrainStore(core: TauriCore) {
  const api = tauriBrain(core.invoke);
  const store = createStore<BrainState>({
    config: null,
    chats: {},
    raw: {},
    rewriteAuto: {},
    last: {},
    notice: null,
    errors: {},
  });
  const setChat = (key: string, enabled: boolean | null) =>
    store.set((s) => ({ chats: { ...s.chats, [key]: enabled } }));
  const setRaw = (key: string, isRaw: boolean) => store.set((s) => ({ raw: { ...s.raw, [key]: isRaw } }));
  const setLast = (chatId: string, decision?: BrainDecision) =>
    store.set((s) => {
      const { [chatId]: _, ...others } = s.last;
      return { last: decision ? { ...others, [chatId]: decision } : others };
    });
  const setError = (key: string, message: string) => store.set((s) => ({ errors: { ...s.errors, [key]: message } }));
  const failed = (key: string, error: unknown, message: string) => {
    appLog.error("mini brain setting not kept", { code: String(error) });
    setError(key, message);
  };

  const keepRewriteAuto = (chatId: string, isAuto: boolean) =>
    store.set((s) => ({ rewriteAuto: { ...s.rewriteAuto, [chatId]: isAuto } }));

  /** Whether this chat takes every adjusted message without asking. */
  async function setRewriteAuto(chatId: string, isAuto: boolean) {
    setError(chatId, "");
    try {
      await api.setRewriteAuto(chatId, isAuto);
      keepRewriteAuto(chatId, isAuto);
    } catch (error) {
      failed(chatId, error, NOT_KEPT);
    }
  }

  async function load(chatId: string | null) {
    try {
      const config = await api.config(chatId ?? undefined);
      store.set({ config });
      // A new chat has no row yet, so its switch lives here until it does.
      if (chatId && config) {
        setChat(chatId, config.chatEnabled);
        keepRewriteAuto(chatId, !!config.isRewriteAuto);
      }
    } catch (error) {
      appLog.error("mini brain not read", { code: String(error) });
    }
  }

  /** Rejects when nothing was kept. */
  async function saveConfig(change: BrainChange) {
    const config = await api.setConfig(change);
    store.set({ config });
    if (change.enabled === false || change.functions?.intent === false) store.set({ notice: null });
    return config;
  }

  async function choose(chatId: string | null, choice: BrainChoice) {
    const key = chatId ?? "new";
    setError(key, "");
    if (choice === "raw") return setRaw(key, true);
    try {
      const enabled = choice === "off" ? false : null;
      if (choice !== "allOff") {
        if (chatId) await api.setChat(chatId, enabled);
        setChat(key, enabled);
      }
      const isSystemOn = choice !== "allOff";
      // "ปิด" is of this chat only: the app's switch stays as it is.
      if (choice !== "off" && store.get().config?.enabled !== isSystemOn) {
        await saveConfig({ enabled: isSystemOn });
      }
      setRaw(key, false);
    } catch (error) {
      failed(key, error, NOT_KEPT);
      // One of two steps may have been kept.
      await load(chatId);
    }
  }

  /** The new chat takes the switch chosen before it was there. `false`: it could not be kept. */
  async function adopt(chatId: string) {
    const enabled = store.get().chats.new ?? null;
    if (enabled === null) return true;
    setChat("new", null);
    try {
      await api.setChat(chatId, enabled);
      setChat(chatId, enabled);
      return true;
    } catch (error) {
      failed(chatId, error, NOT_ADOPTED);
      return false;
    }
  }

  /** At each send: "ส่งดิบ" lasts one message, and an error of the last choice leaves. */
  function takeRaw(key: string) {
    if (store.get().errors[key]) setError(key, "");
    const isRaw = !!store.get().raw[key];
    if (isRaw) setRaw(key, false);
    return isRaw;
  }

  function saw(chatId: string, outcome: BrainOutcome | null) {
    if (!outcome?.decision) return;
    const { decision, state, isNoticeDue, isKeyUnreadable } = outcome;
    setLast(chatId, decision);
    const isBack = state === "ran" || (ENDS_OUTAGE.includes(decision.reason) && !isKeyUnreadable);
    if (isNoticeDue) store.set({ notice: isKeyUnreadable ? "key" : "down" });
    else if (isBack) store.set({ notice: null });
  }

  /** The turn loop's step, watched as it answers so the notice does not wait for the answer. */
  const stepOf = (chatId: string) => ({
    cancel: api.cancel,
    rewrite: api.rewrite,
    context: api.context,
    answerHere: async (turnId: string, large: LargeModel) => {
      const answer = await api.answerHere(turnId, large);
      const decision = answer && (await api.decision(turnId).catch(() => null));
      if (decision) setLast(chatId, decision);
      return answer;
    },
    decideRewrite: async (turnId: string, choice: RewriteChoice) => {
      await api.decideRewrite(turnId, choice);
      const decision = await api.decision(turnId);
      if (decision) setLast(chatId, decision);
    },
    run: async (turnId: string, isDirect: boolean) => {
      // What is shown is of this message, never of the one before.
      setLast(chatId);
      const outcome = await api.run(turnId, isDirect);
      saw(chatId, outcome);
      return outcome;
    },
  });

  /** Also what is measured beside a send. */
  const stopAll = () =>
    api.cancelAll().catch((error) => appLog.error("mini brain not cancelled", { code: String(error) }));

  return { api, store, load, saveConfig, choose, setRewriteAuto, adopt, takeRaw, stepOf, stopAll };
}
