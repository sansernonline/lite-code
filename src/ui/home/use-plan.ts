/** What the plan page holds, and starting its job. */
import { useEffect, useRef } from "react";
import { appChats } from "../chat/live/chat-store";
import { createModelMemory, NO_MODEL } from "../chat/live/model-choice";
import { useModels } from "../chat/live/use-models";
import { EMPTY_LOOP_PROMPT as EMPTY_PROMPT } from "../chat/logic/composer";
import { createStore, useStore } from "../store";
import { defaultSteps, planMessage, planModel, type Step, type StyleId } from "./styles";

/** Where the chats keep why a start did not happen, apart from the new chat's own words. */
const PLAN_KEY = "plan";
const NO_LOCAL_MODEL = "ยังไม่มีโมเดลในเครื่องที่ใช้ได้ — ติดตั้งโมเดลในเครื่อง หรือเลือกแบบอื่น";
const SEARCHING = "กำลังค้นหาโมเดล — รอสักครู่แล้วกดเริ่มงานอีกครั้ง";
export const PICK_GONE = "โมเดลที่เลือกไว้สำหรับงานนี้ใช้ไม่ได้แล้ว — เลือกใหม่ที่ปุ่มโมเดล";

// Outlives the page: what was typed and changed is still there after a visit elsewhere.
const fresh = () => ({
  prompt: "",
  style: "balanced" as StyleId,
  /** The steps of the styles the user changed. */
  edits: {} as Partial<Record<StyleId, Step[]>>,
  pickedId: "",
  notice: "",
  isStarting: false,
});
type PlanState = ReturnType<typeof fresh>;
const planStore = createStore(fresh());

/** A change by the user: what was said about the plan before it no longer holds. */
export function changePlan(patch: Partial<PlanState>) {
  planStore.set({ ...patch, notice: "" });
  appChats().clearNotice(PLAN_KEY);
}

/** Only what went out, and was not changed while it did, is cleared. */
function afterStart(sent: PlanState) {
  const now = planStore.get();
  const edits = { ...now.edits };
  if (edits[sent.style] === sent.edits[sent.style]) delete edits[sent.style];
  const left = <K extends "prompt" | "style" | "pickedId">(key: K) =>
    now[key] === sent[key] ? fresh()[key] : now[key];
  planStore.set({
    prompt: left("prompt"),
    style: left("style"),
    pickedId: left("pickedId"),
    edits,
    notice: "",
    isStarting: false,
  });
}

export function usePlan(onGo: (page: string) => void) {
  const state = useStore(planStore);
  const models = useModels(null, undefined);
  const chats = appChats();
  const refused = useStore(chats.store).notices[PLAN_KEY];
  const { prompt, style, edits, pickedId } = state;
  const remembered = { choice: models.choice, chosenBy: models.chosenBy };
  const { choice, chosenBy, isGone } = planModel(models.choices, remembered, pickedId, style);
  const steps = edits[style] ?? defaultSteps(style);
  const isOnPage = useRef(true);
  useEffect(() => {
    isOnPage.current = true;
    return () => void (isOnPage.current = false);
  }, []);

  const isSearching = models.load === "loading" || models.searching.length > 0;
  // The new chat's remembered model matters here only while it is the one this job would use.
  const missingNote = !choice && !pickedId && style !== "local" ? models.missingNote : undefined;
  const noModel = () => {
    if (isSearching) return SEARCHING;
    if (isGone) return PICK_GONE;
    if (style === "local" && models.choices.length) return NO_LOCAL_MODEL;
    return missingNote ?? NO_MODEL;
  };

  const start = () => {
    // Read from the store: a second press can come before the page is drawn again.
    const sent = planStore.get();
    if (sent.isStarting) return;
    if (!prompt.trim()) {
      document.getElementById("plan-prompt")?.focus();
      return planStore.set({ notice: EMPTY_PROMPT });
    }
    if (!choice) return planStore.set({ notice: noModel() });
    planStore.set({ isStarting: true, notice: "" });
    let isStarted = false;
    const job = {
      chatId: null,
      noticeKey: PLAN_KEY,
      text: planMessage(prompt, steps),
      route: choice.route,
      chosenBy,
      isToolless: style === "fast",
    };
    void chats
      .send(job, (id) => {
        isStarted = true;
        // The chat goes on with this model; the new chat's own pick stays.
        createModelMemory(localStorage).sent(id, choice, chosenBy);
        if (isOnPage.current) onGo("run");
        afterStart(sent);
      })
      .finally(() => {
        if (!isStarted) planStore.set({ isStarting: false });
      });
  };

  const notice = state.notice || refused || "";
  return { ...state, notice, models, choice, isGone, missingNote, steps, isSearching, start };
}
export type Plan = ReturnType<typeof usePlan>;
