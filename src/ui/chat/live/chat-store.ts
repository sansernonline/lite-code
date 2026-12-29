/** The app's chats: what is stored, and what is arriving right now. */
import { blocksOf, tauriHistory, textOf, toCanonical } from "../../../core/chat/history";
import type { Conversation, StoredMessage } from "../../../core/chat/history";
import { runTurn, type ChatRoute, type Chooser } from "../../../core/chat/turn";
import type { Step } from "../../../core/chat/turn-log";
import { tauriObs } from "../../../core/obs/store";
import { tauriClient, type TauriCore } from "../../../core/providers/connections/tauri-client";
import { askPlaces, isLocalPlace } from "../../../core/providers/connections/place";
import { placeLabel } from "../../../core/providers/connections/view";
import { gateRoute } from "../../../core/providers/registry/local-only";
import { callsOf, type CallView } from "../../../core/tools/calls";
import { appLog } from "../../app-log";
import { createBrainStore } from "../../brain/brain-store";
import { liveCore } from "../../app-source";
import { appConnections } from "../../connections/connections-store";
import { createStore } from "../../store";
import { hasSomethingToKeep, turnsOf, withoutResent } from "./thread-view";
import { createToolStore } from "./tool-store";

export interface LiveAnswer {
  text: string;
  calls?: CallView[];
  modelLabel: string;
  startedAt: number;
}
export interface Thread {
  load: "loading" | "ready" | "failed";
  rows: StoredMessage[];
  live: LiveAnswer | null;
  notice: string;
}
/** A turn's messages the database does not have yet: kept, and shown, until it does. */
export interface Unsaved {
  chatId: string;
  turnId: string;
  questionId: string;
  rows: StoredMessage[];
  /** Writes what is left; `false` when it still cannot. */
  save: () => Promise<boolean>;
}
export interface ChatsState {
  unsaved: Unsaved[];
  list: { load: "loading" | "ready" | "failed"; items: Conversation[] };
  threads: Record<string, Thread>;
  /** Unsent text, by `keyOf` the chat. */
  drafts: Record<string, string>;
  /** Why the last send of a chat did not happen, by `keyOf` the chat. */
  notices: Record<string, string>;
}

export interface SendInput {
  chatId: string | null;
  text: string;
  route: ChatRoute;
  chosenBy?: Chooser;
  /** Continue the cut answer at the end of the chat. */
  isResume?: boolean;
  /** "ส่งดิบ" for this message. */
  isDirect?: boolean;
}

const NOT_SENT = "บันทึกข้อความลงเครื่องไม่สำเร็จ จึงยังไม่ได้ส่ง — ลองอีกครั้ง";
const NOT_SENT_TYPED = `${NOT_SENT} ข้อความยังอยู่ในช่องพิมพ์`;
const NOT_STARTED = "บันทึกลงเครื่องไม่สำเร็จ จึงยังไม่ได้ส่งให้โมเดล — ลองใหม่";
const PLACE_UNKNOWN =
  "ยืนยันไม่ได้แล้วว่าโมเดลนี้รันในเครื่อง จึงยังไม่ได้ส่ง — ตรวจว่าตัวรันโมเดลเปิดอยู่ แล้วลองอีกครั้ง";
const PLACE_LOST =
  "ยืนยันไม่ได้ว่าตอนนี้โมเดลนี้รันที่ไหน จึงยังไม่ได้ส่ง — ตรวจว่าตัวรันโมเดลเปิดอยู่ แล้วลองอีกครั้ง";
const placeMoved = (label: string) =>
  `โมเดลนี้ไม่ได้รันที่เดิมแล้ว ตอนนี้: ${label} จึงยังไม่ได้ส่ง — ส่งอีกครั้งถ้ายอมรับ หรือเลือกโมเดลอื่น`;
const placeFound = (label: string) =>
  `ตอนนี้ทราบแล้วว่าโมเดลนี้รันที่: ${label} ข้อความยังไม่ได้ส่ง — ส่งอีกครั้งถ้ายอมรับ หรือเลือกโมเดลอื่น`;
const STOPPED = "หยุดแล้ว ข้อความนี้ยังไม่ได้ส่ง";
const CHECKING_OTHER = "กำลังตรวจโมเดลของอีกข้อความ ข้อความนี้จึงยังไม่ได้ส่ง — รอสักครู่แล้วส่งอีกครั้ง";
const LOCAL_ONLY_NOT_READ = "อ่านไม่ได้ว่าแชตนี้ให้ใช้เฉพาะโมเดลในเครื่องหรือไม่ จึงยังไม่ได้ส่ง — ลองอีกครั้ง";
const NOT_READ = "บันทึกคำตอบแล้ว แต่อ่านจากเครื่องกลับมาไม่ได้ — เปิดแชตนี้อีกครั้ง";
const IMPORTING = "กำลังนำเข้าข้อมูล — รอให้เสร็จก่อนส่ง";
// The stop button takes the send button's place; a second press of a double press is not a stop.
const STOP_GUARD_MS = 400;
const NOT_SAVED = "บันทึกคำตอบลงเครื่องไม่สำเร็จ — คัดลอกเก็บไว้ก่อนปิดแอป";
const WAITING = "โมเดลขอใช้เครื่องมือและกำลังรออนุมัติ — กดหยุดเพื่อยกเลิก";
const RESUME_TEXT = "ลองต่อจากคำตอบที่ค้างไว้";
const TITLE_CHARS = 80;
const EMPTY: Thread = { load: "ready", rows: [], live: null, notice: "" };

/** `new` for the chat not created yet. */
export const keyOf = (chatId: string | null) => chatId ?? "new";
const titleOf = (text: string) => [...text.split("\n")[0]].slice(0, TITLE_CHARS).join("");
const row = (patch: Pick<StoredMessage, "id" | "role" | "contentJson"> & Partial<StoredMessage>): StoredMessage => ({
  origin: patch.role === "user" ? "user" : "model",
  status: "complete",
  createdAt: Date.now(),
  modelLabel: null,
  turnStatus: null,
  errorCode: null,
  usage: null,
  ...patch,
});

const callsTools = (message: StoredMessage) => blocksOf(message).some((block) => block.type === "tool_use");

/**
 * The last answer with text: what follows it can only be failed tries to go on. Not past a tool's
 * result, which the history must keep.
 */
function cutAt(rows: readonly StoredMessage[]) {
  for (let i = rows.length - 1; i >= 0 && rows[i].role !== "tool"; i--)
    if (rows[i].role === "assistant" && textOf(rows[i]) && !callsTools(rows[i])) return i;
  return -1;
}

/** What a finished turn holds, as the database would give it back. */
const rowsOf = (turnId: string, steps: readonly Step[], modelLabel: string, errorCode: string | null) =>
  steps.map((step, i) =>
    row({
      id: `unsaved-${turnId}-${i}`,
      contentJson: JSON.stringify(step.blocks),
      ...(step.kind === "answer"
        ? { role: "assistant", status: step.status, modelLabel, errorCode }
        : { role: "tool", origin: step.origin }),
    }),
  );

/** What "ลองต่อ" or "ลองใหม่" under the message `id` sends. */
export function retryOf(rows: readonly StoredMessage[], id: string) {
  const turn = turnsOf(rows).find((messages) => messages.some((m) => m.id === id));
  if (turn && hasSomethingToKeep(turn)) return { text: "", isResume: true };
  const question = [...rows].reverse().find((m) => m.role === "user");
  if (!question) return null;
  const isContinuation = textOf(question) === RESUME_TEXT && cutAt(rows) >= 0;
  return isContinuation ? { text: "", isResume: true } : { text: textOf(question), isResume: false };
}

/** `reread` reads a connection's models again, when one of them no longer runs where the list says. */
export function createChats(core: TauriCore, reread: (connectionId: string) => void = () => {}) {
  const store = createStore<ChatsState>({
    list: { load: "loading", items: [] },
    threads: {},
    drafts: {},
    notices: {},
    unsaved: [],
  });
  const history = tauriHistory(core.invoke);
  const toolStore = createToolStore(core);
  const brain = createBrainStore(core);
  const deps = {
    client: tauriClient(core),
    obs: tauriObs(core.invoke),
    saveAnswer: history.saveAnswer,
    saveResult: history.saveResult,
    access: { tools: toolStore.tools, approvals: toolStore.approvals },
    log: appLog,
  };
  const running = new Map<string, AbortController>();
  const sends = new Set<Promise<void>>();
  /** The message whose model is being asked about, until its question is stored. */
  let starting: { input: SendInput; controller: AbortController } | undefined;
  let isPaused = false;
  const saving = new Map<string, Promise<void>>();
  /** A chat created for a message that then could not be stored; the next try uses it. */
  let emptyId: string | undefined;

  const setThread = (id: string, patch: Partial<Thread>) =>
    store.set((s) => ({ threads: { ...s.threads, [id]: { ...(s.threads[id] ?? EMPTY), ...patch } } }));
  const setNotice = (key: string, notice: string) => store.set((s) => ({ notices: { ...s.notices, [key]: notice } }));
  const setDraft = (key: string, text: string) =>
    store.set((s) => ({ drafts: { ...s.drafts, [key]: text }, notices: { ...s.notices, [key]: "" } }));

  /** The user is taken along to the chat just created, and so is what was typed since. */
  const takeDraft = (id: string) => {
    const typed = store.get().drafts.new;
    if (!typed) return;
    setDraft(id, typed);
    setDraft("new", "");
  };

  async function loadList() {
    try {
      store.set({ list: { load: "ready", items: await history.list() } });
    } catch (error) {
      appLog.error("chats not read", { code: String(error) });
      store.set((s) => ({ list: { ...s.list, load: "failed" } }));
    }
  }

  /** `rows` with each answer that is not stored yet in its place. */
  function withUnsaved(chatId: string, rows: readonly StoredMessage[]) {
    const all = [...rows];
    for (const { questionId, rows: kept } of store.get().unsaved.filter((u) => u.chatId === chatId)) {
      const at = all.findIndex((m) => m.id === questionId) + 1;
      if (at === 0) continue;
      let end = at;
      while (end < all.length && all[end].role !== "user") end++;
      all.splice(at, end - at, ...kept);
    }
    return all;
  }

  async function open(id: string) {
    const thread = store.get().threads[id];
    // A running answer is newer than the database.
    if (thread?.live) return;
    setThread(id, { load: thread?.load === "ready" ? "ready" : "loading" });
    try {
      const rows = await history.messages(id);
      if (!running.has(id)) setThread(id, { load: "ready", rows: withUnsaved(id, rows) });
    } catch (error) {
      appLog.error("messages not read", { code: String(error) });
      setThread(id, { load: "failed" });
    }
  }

  /** The list may be old: a model can be made again under the same name, to run elsewhere (75). */
  async function moved({ connection, model, place }: ChatRoute) {
    if (connection.dataRoute !== "on_device") return null;
    const [now] = await askPlaces(core.invoke, connection, [model], appLog);
    if (now === place) return null;
    reread(connection.id);
    if (now === "unknown") return isLocalPlace(place) ? PLACE_UNKNOWN : PLACE_LOST;
    const say = place === "unknown" ? placeFound : placeMoved;
    return say(placeLabel(connection, now));
  }

  /** FR-CONN-07: why this model may not be sent to from this chat; `null` when it may. */
  async function refusalOf({ chatId, route }: SendInput) {
    try {
      const isLocalOnly = (await core.invoke("chat_is_local_only", { conversationId: chatId })) as boolean;
      // A folder's own rule needs no check here: the core gives its content to no model.
      const gate = gateRoute(route, { workspaceLocalOnly: isLocalOnly, folderLocalOnly: false }, []);
      return gate.allowed ? await moved(route) : gate.reason;
    } catch (error) {
      appLog.error("local-only not read", { code: String(error) });
      return LOCAL_ONLY_NOT_READ;
    }
  }

  /** Stores the question first; `null` when nothing may be sent. */
  async function begin({ chatId, text }: SendInput, signal: AbortSignal) {
    try {
      const id = chatId ?? (emptyId ??= await history.create(titleOf(text)));
      if (signal.aborted) {
        setNotice(keyOf(chatId), STOPPED);
        return null;
      }
      const turn = await history.beginTurn(id, [{ type: "text", text }]);
      if (!chatId) emptyId = undefined;
      return { id, ...turn };
    } catch (error) {
      appLog.error("message not stored", { code: String(error) });
      const isTyped = store.get().drafts[keyOf(chatId)]?.trim() === text;
      setNotice(keyOf(chatId), isTyped ? NOT_SENT_TYPED : NOT_SENT);
      return null;
    }
  }

  /** `null` when nothing may be sent, which the user is told. */
  async function start(input: SendInput, { signal }: AbortController) {
    // A runtime that hangs keeps the check waiting for seconds; a stop does not wait for it.
    const stopped = new Promise<string>((done) => signal.addEventListener("abort", () => done(STOPPED)));
    const notice = await Promise.race([refusalOf(input), stopped]);
    // Also takes away the refusal of the try before.
    setNotice(keyOf(input.chatId), notice ?? "");
    return notice ? null : begin(input, signal);
  }

  async function deliver(input: SendInput, onCreated: (id: string) => void) {
    const { chatId, route, chosenBy, isResume, isDirect } = input;
    const before = chatId ? store.get().threads[chatId] : EMPTY;
    if (before?.load !== "ready" || before.live) return;
    if (starting) {
      const isSecondPress = starting.input.chatId === chatId && starting.input.text === input.text;
      if (!isSecondPress) setNotice(keyOf(chatId), CHECKING_OTHER);
      return;
    }
    const controller = new AbortController();
    starting = { input, controller };
    const text = isResume ? RESUME_TEXT : input.text.trim();
    const turn = await start({ ...input, text }, controller);
    starting = undefined;
    if (!turn) return;

    const { id, turnId, messageId } = turn;
    const question = row({ id: messageId, role: "user", contentJson: JSON.stringify([{ type: "text", text }]) });
    const at = isResume ? cutAt(before.rows) : -1;
    const cut = before.rows[at];
    const earlier = cut ? before.rows.slice(0, at) : before.rows;
    running.set(id, controller);
    const live = { text: "", modelLabel: route.modelLabel, startedAt: Date.now() };
    const isRaw = !isResume && brain.takeRaw(keyOf(chatId));
    setThread(id, { load: "ready", rows: [...before.rows, question], live, notice: "" });
    // Whatever was typed while the question was being stored stays.
    const key = keyOf(chatId);
    if (!isResume && store.get().drafts[key]?.trim() === text) setDraft(key, "");
    if (!chatId) onCreated(id);
    void loadList();
    // The user turned the step off for this chat: when that is not kept, this message still skips it.
    const isSwitchKept = !!chatId || (await brain.adopt(id));

    let shown: LiveAnswer = live;
    const show = (patch: Partial<LiveAnswer>) => setThread(id, { live: (shown = { ...shown, ...patch }) });

    const result = await runTurn(
      {
        conversationId: id,
        turnId,
        messages: (cut ? earlier : withoutResent([...earlier, question])).map(toCanonical),
        route,
        chosenBy,
        signal: controller.signal,
        partial: cut && textOf(cut),
        isDirect: isDirect || isRaw || !isSwitchKept,
        isResume,
      },
      { ...deps, brain: brain.stepOf(id) },
      {
        onText: (answer) => {
          show({ text: answer });
          setThread(id, { notice: "" });
        },
        onSteps: (steps) => {
          const calls = callsOf(steps.flatMap((step) => step.blocks));
          if (calls.length) show({ calls });
        },
        onWait: () => setThread(id, { notice: WAITING }),
        onPlaceChanged: () => reread(route.connection.id),
      },
    );
    running.delete(id);
    await settle({ chatId: id, turnId, questionId: messageId }, result, route.modelLabel);
  }

  function send(input: SendInput, onCreated: (id: string) => void) {
    if (isPaused) {
      setNotice(keyOf(input.chatId), IMPORTING);
      return Promise.resolve();
    }
    const sending = deliver(input, onCreated);
    sends.add(sending);
    return sending.finally(() => sends.delete(sending));
  }

  /** The database is the record of what happened; what could not be saved stays on screen. */
  async function settle(
    { chatId, turnId, questionId }: Pick<Unsaved, "chatId" | "turnId" | "questionId">,
    result: Awaited<ReturnType<typeof runTurn>>,
    modelLabel: string,
  ) {
    if (!result.isSent) return setThread(chatId, { live: null, notice: NOT_STARTED });
    const made = rowsOf(turnId, result.steps, modelLabel, result.stopReason);
    const notice = result.warnings.join(" · ");
    // An import may have cleared the thread meanwhile.
    const shown = () => store.get().threads[chatId]?.rows ?? [];
    if (!result.isSaved) {
      const item = { chatId, turnId, questionId, rows: made, save: result.saveAgain };
      store.set((s) => ({ unsaved: [...s.unsaved, item] }));
      return setThread(chatId, { rows: withUnsaved(chatId, shown()), live: null, notice: NOT_SAVED });
    }
    try {
      setThread(chatId, { rows: withUnsaved(chatId, await history.messages(chatId)), live: null, notice });
    } catch (error) {
      appLog.error("messages not read", { code: String(error) });
      setThread(chatId, { rows: [...shown(), ...made], live: null, notice: NOT_READ });
    }
  }

  /** A second press while the first is still saving would be refused by the core and look like a failure. */
  function saveAgain(chatId: string) {
    const current = saving.get(chatId) ?? saveUnsaved(chatId).finally(() => saving.delete(chatId));
    saving.set(chatId, current);
    return current;
  }

  async function saveUnsaved(chatId: string) {
    for (const item of store.get().unsaved.filter((u) => u.chatId === chatId)) {
      if (!(await item.save())) return setThread(chatId, { notice: NOT_SAVED });
      store.set((s) => ({ unsaved: s.unsaved.filter((u) => u !== item) }));
    }
    setThread(chatId, { notice: "" });
    await open(chatId);
  }

  const stop = (id: string, now = Date.now()) => {
    const startedAt = store.get().threads[id]?.live?.startedAt ?? 0;
    if (now - startedAt >= STOP_GUARD_MS) running.get(id)?.abort();
  };
  const stopAll = () => {
    starting?.controller.abort();
    running.forEach((controller) => controller.abort());
  };
  /** "หยุดทุกงาน": the core stops what it holds too, and writes it to the audit log. */
  const stopEverything = () => {
    stopAll();
    void core
      .invoke("emergency_stop", {})
      .catch((error) => appLog.error("stop not recorded", { code: String(error) }))
      .then(toolStore.refresh);
  };
  /** Before an import, which ends unfinished turns: all answers are stopped and stored; no sends until `resume`. */
  const pause = async () => {
    isPaused = true;
    stopAll();
    await Promise.allSettled([...sends]);
    await brain.stopAll();
    for (const id of new Set(store.get().unsaved.map((u) => u.chatId))) await saveAgain(id);
  };
  const resume = () => {
    isPaused = false;
    const isKept = ([, notice]: [string, string]) => notice !== IMPORTING;
    store.set((s) => ({ notices: Object.fromEntries(Object.entries(s.notices).filter(isKept)) }));
  };
  /** After an import: everything on screen may be stale. Returns the chats that are there now. */
  const reload = async () => {
    stopAll();
    emptyId = undefined;
    store.set({ threads: {} });
    await loadList();
    const ids = new Set(store.get().list.items.map((c) => c.id));
    store.set((s) => ({ unsaved: s.unsaved.filter((u) => ids.has(u.chatId)) }));
    return ids;
  };

  return {
    store,
    tools: toolStore,
    brain,
    loadList,
    open,
    send,
    stop,
    stopEverything,
    saveAgain,
    pause,
    resume,
    setDraft,
    takeDraft,
    reload,
  };
}

let app: ReturnType<typeof createChats> | undefined;
/** Only for the app (`liveCore()` not null). */
export const appChats = () => (app ??= createChats(liveCore()!, (id) => void appConnections().discover(id)));
