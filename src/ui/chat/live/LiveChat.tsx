/** The app: stored chats and real models. */
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { BrainError, BrainQuick } from "../../brain/BrainBar";
import { BrainNotice } from "../../brain/BrainNotice";
import { useStore } from "../../store";
import type { ChatPageProps } from "../ChatPage";
import { ChatView } from "../ChatView";
import { OptionsMenu } from "../OptionsMenu";
import { openModelPicker } from "../Picker";
import { RewriteDialog } from "../RewriteDialog";
import { RoomDialog } from "../RoomDialog";
import { newComposer, NOT_AVAILABLE, type ComposerState, type Mode } from "../logic/composer";
import { ToolsNotice } from "../../tools/ToolsNotice";
import { ChatBanner } from "./ChatBanner";
import { queueCost } from "../queue/queue-cost";
import { QueuePanel } from "../queue/QueuePanel";
import { PlanDrawer } from "../plan/PlanDrawer";
import { focusBranch, type AgainActions } from "../AnswerActions";
import type { PlanActions } from "../plan/PlanCard";
import { fileTokensToSend, isImage, type AttachmentBlock } from "../../../core/chat/attachments";
import type { ModelChoice } from "../../../core/chat/models";
import { useSettled } from "../../use-settled";
import { appChats, type Job, type Room, type SendInput, keyOf, NO_COMMENT, retryOf, UNSETTLED } from "./chat-store";
import { charsOf, liveMeter } from "./live-meter";
import { NO_MODEL, summarizerOf } from "./model-choice";
import { hasOnlyRead, isUnanswered, liveMessage, threadView, withSwitchTo } from "./thread-view";
import { useModels } from "./use-models";

/** The chat on screen, which outlives the page: it is mounted again for every chat. */
let shownKey: string | undefined;

const NO_FILES: AttachmentBlock[] = [];
const EDITING = "แก้ในช่องพิมพ์ได้เลย แล้วส่งอีกครั้ง";
const NO_FILES_IN_QUEUE = "ยังเข้าคิวพร้อมไฟล์แนบไม่ได้ — เอาไฟล์ออก หรือรอรอบนี้จบแล้วส่ง";
const STILL_ANSWERING = "กำลังตอบอยู่ — รอให้จบ หรือกดหยุดก่อน";

export function LiveChat(props: ChatPageProps) {
  const { chatId, money, requests, textOf, askNotice, onDecide, onGo, onOpenChat, intent, onIntentDone } = props;
  const chats = appChats();
  const state = useStore(chats.store);
  const { pending } = useStore(chats.tools.store);
  const [composerState, setComposer] = useState(newComposer);
  const [openPlanId, setOpenPlanId] = useState<string | null>(null);
  const [permId, setPermId] = useState("ask");
  const [notice, setNotice] = useState("");
  const inputRef = useRef<HTMLTextAreaElement>(null);

  const key = keyOf(chatId);
  const draft = state.drafts[key] ?? "";
  // Kept with the chat: the first send mounts the page again.
  const composer = { ...composerState, mode: state.modes[key] ?? "chat" };
  const thread = chatId ? state.threads[chatId] : undefined;
  const threadLoad = chatId ? (thread?.load ?? "loading") : "ready";
  const { rows, plans } = thread ?? {};
  const models = useModels(chatId, rows);
  const live = thread?.live ?? null;
  const stored = useMemo(() => threadView(rows ?? [], null, plans), [rows, plans]);
  // Stored bubbles keep their identity while an answer arrives, so only that one is drawn again.
  const pickedLabel = models.choice?.route.modelLabel;
  const messages = useMemo(() => {
    if (!live) return withSwitchTo(stored, pickedLabel);
    const waiting = new Set(pending.filter((p) => p.conversationId === chatId).map((p) => p.callId));
    // The question being answered is not an unanswered one.
    const before = stored.filter((m) => !isUnanswered(m.id));
    return [...withSwitchTo(before, live.modelLabel), liveMessage(live, waiting)];
  }, [stored, live, pending, chatId, pickedLabel]);
  const attached = state.attachments[key] ?? NO_FILES;
  const route = models.choice?.route;
  const contextWindow = route?.contextWindow ?? null;
  // Comparing a long chat with the words is not for every key pressed.
  const settledDraft = useSettled(draft, 400);
  const history = useMemo(
    () => chats.historyFor(chatId, settledDraft, route),
    [chatId, rows, thread?.compactions, settledDraft, contextWindow, route?.modelLabel],
  );
  const historyChars = useMemo(() => charsOf(history), [history]);
  const fileTokens = useMemo(
    () => fileTokensToSend(history, attached, contextWindow),
    [history, attached, contextWindow],
  );
  const isAvailable = composer.mode !== "loop" && permId === "ask";

  // Also when an import cleared the thread that is on screen.
  const opened = useRef<string | null>(null);
  const isMissing = !thread;
  useEffect(() => {
    if (!chatId || (opened.current === chatId && !isMissing)) return;
    opened.current = chatId;
    void chats.open(chatId);
  }, [chatId, isMissing]);

  const isAnswering = !!live;
  useEffect(() => {
    if (!isAnswering) setNotice((shown) => (shown === STILL_ANSWERING ? "" : shown));
  }, [isAnswering]);

  const noModel = models.missingNote ?? NO_MODEL;

  useEffect(() => {
    shownKey = key;
    return () => void (shownKey = undefined);
  }, [key]);

  // The first send of a chat mounts the page again; typing goes on where it was.
  useEffect(() => {
    if (live) inputRef.current?.focus();
  }, []);

  const refuse = (message: string) => {
    setNotice(message);
    inputRef.current?.focus();
  };

  /** Why nothing can be sent right now. */
  const whyNot = () => {
    if (!isAvailable) return NOT_AVAILABLE;
    if (threadLoad !== "ready") return "ยังอ่านข้อความของแชตนี้ไม่ได้ — รอสักครู่ หรือกดลองอีกครั้ง";
    if (live) return STILL_ANSWERING;
    if (models.checking)
      return `กำลังตรวจว่า ${models.checking} พร้อมใช้หรือไม่ จึงยังไม่ได้ส่ง — รอสักครู่แล้วส่งอีกครั้ง`;
    if (models.choice) return null;
    return models.missingNote ? `${models.missingNote} · ข้อความที่พิมพ์ไว้ยังอยู่` : NO_MODEL;
  };

  const [asking, setAsking] = useState<{
    model: ModelChoice;
    summarizer: ModelChoice;
    room: Room;
    answer: (isAgreed: boolean) => void;
  }>();
  /** What the user agreed to, until something is sent. */
  const agreed = useRef<{ modelId: string; summarizerId: string; messageCount: number }>(undefined);
  /**
   * What a send to this model needs beside its words, after asking the user when the chat outgrew
   * its window; `null` when they said no.
   */
  const makeRoom = async (model: ModelChoice, input: Partial<SendInput> = {}) => {
    const room = chats.roomFor({ chatId, text: "", route: model.route, ...input });
    if (!room || room.saved) return {};
    const summarizer = summarizerOf(rows ?? [], models.choices) ?? model;
    const last = agreed.current;
    const isAgreed =
      last?.modelId === model.id && last.summarizerId === summarizer.id && room.messageCount <= last.messageCount;
    if (!isAgreed) {
      const isYes = await new Promise<boolean>((answer) => setAsking({ model, summarizer, room, answer }));
      setAsking(undefined);
      if (!isYes) return null;
      agreed.current = { modelId: model.id, summarizerId: summarizer.id, messageCount: room.messageCount };
    }
    return { summarizer: summarizer.route };
  };

  const rewrite = thread?.rewrite;
  const queues = useStore(chats.queue.store);
  const queue = queues.byChat[chatId ?? ""];
  // Before the chat and the models are read, the sum would be too small or all unknown.
  const isPriceable = threadLoad === "ready" && models.load !== "loading" && !models.searching.length;
  const queueEstimate = useMemo(
    () =>
      isPriceable && queue
        ? queueCost(
            queue.items,
            (id) => models.choices.find((c) => c.id === id)?.route,
            (text, to) => chats.historyFor(chatId, text, to),
            money,
          )
        : null,
    [isPriceable, queue, rows, thread?.compactions, models.choices, money],
  );
  const isRunning = !!live || !!thread?.isStarting;
  // The words of a round that waits for a choice are that round's, not the queue's.
  const isQueueing = !!chatId && isRunning && !rewrite?.isEditing;
  useEffect(() => {
    if (chatId) void chats.queue.load(chatId);
  }, [chatId, isRunning]);

  const enqueue = async (chat: string, text: string) => {
    if (!isAvailable) return refuse(NOT_AVAILABLE);
    if (attached.length) return refuse(NO_FILES_IN_QUEUE);
    if (!models.choice) return refuse(models.missingNote ?? NO_MODEL);
    if (!text.trim()) return refuse("พิมพ์ข้อความก่อนเข้าคิว");
    const { id: modelChoiceId, route } = models.choice;
    const refused = await chats.queue.add(chat, {
      text,
      modelChoiceId,
      modelLabel: route.modelLabel,
      isLocal: route.dataRoute === "on_device",
      mode: composer.mode === "agent" ? "agent" : "chat",
      permission: "ask",
    });
    // A second press while the first was on its way.
    if (refused === undefined) return;
    if (refused) return refuse(refused);
    // Whatever was typed meanwhile stays.
    if (chats.store.get().drafts[chat] === text) chats.setDraft(chat, "");
    setNotice("");
  };

  const resumeQueue = async () => {
    const head = queue?.items.find((i) => i.status === "queued");
    const model = models.choices.find((c) => c.id === head?.modelChoiceId);
    let summarizer;
    if (head && model) {
      const job = head.mode === "agent" ? ({ kind: "plan" } as const) : undefined;
      const room = await makeRoom(model, { text: head.text, job });
      if (!room) return;
      summarizer = room.summarizer;
      agreed.current = undefined;
    }
    const refused = await chats.queue.resume(chatId!, summarizer);
    if (refused) setNotice(refused);
  };
  const send = async (text: string, isResume?: boolean, isRetry?: boolean) => {
    if (rewrite?.isEditing && chatId) {
      return chats.sendWords(chatId, text) ? setNotice("") : refuse("พิมพ์ข้อความก่อนส่ง");
    }
    if (isQueueing && !isResume && !isRetry) return enqueue(chatId, text);
    const why = whyNot();
    if (why) return refuse(why);
    if (!isResume && text.trim() === "") return refuse("พิมพ์ข้อความก่อนส่ง");
    setNotice("");
    const { route } = models.choice!;
    // A round asked again is what it was, whatever the message box is set to now.
    const job = composer.mode === "agent" && !isRetry ? ({ kind: "plan" } as const) : undefined;
    const room = await makeRoom(models.choice!, { text, isResume, isRetry, job });
    if (!room) return;
    agreed.current = undefined;
    models.remember(chatId);
    void chats.send({ chatId, text, route, chosenBy: models.chosenBy, isResume, isRetry, job, ...room }, (id) => {
      models.remember(id);
      if (shownKey !== key) return;
      chats.takeDraft(id);
      onOpenChat(id);
    });
  };

  // "ลองต่อ" continues the cut answer; "ลองใหม่" asks the last question again.
  const askAgain = (id: string) => {
    const again = retryOf(rows ?? [], id);
    if (again) void send(again.text, again.isResume, true);
  };
  // One function for the life of the page, so an arriving answer does not redraw every other bubble.
  const latest = useRef(askAgain);
  latest.current = askAgain;
  const retry = useCallback((id: string) => latest.current(id), []);

  const openPlan = plans?.find((plan) => plan.id === openPlanId);
  /** Sends the comments of a plan or goes on with it; the reason when it cannot. */
  const goWithPlan = (planId: string, step: "revisePlan" | "approvePlan") => {
    const why = whyNot();
    if (why) return why;
    const hasComments = !!plans?.find((plan) => plan.id === planId)?.comments.length;
    if (step === "revisePlan" && !hasComments) return NO_COMMENT;
    if (step === "approvePlan" && hasComments) return UNSETTLED;
    setNotice("");
    setOpenPlanId(null);
    const { choice, chosenBy } = models;
    const kind = step === "revisePlan" ? ("revise" as const) : ("approve" as const);
    void makeRoom(choice!, { job: { kind, planId, commentIds: [] } }).then((room) => {
      if (!room) return;
      agreed.current = undefined;
      models.remember(chatId);
      void chats[step]({ chatId: chatId!, planId, route: choice!.route, chosenBy, ...room });
    });
    inputRef.current?.focus();
    return null;
  };
  const latestGo = useRef(goWithPlan);
  latestGo.current = goWithPlan;
  const planActions = useMemo<PlanActions>(
    () => ({
      onRead: setOpenPlanId,
      onApprove: (id) => {
        const why = latestGo.current(id, "approvePlan");
        if (why) refuse(why);
      },
    }),
    [],
  );

  /** Makes an answer again, with another model once that one is known to be ready. */
  const again = async (questionId: string, modelId?: string) => {
    const why = whyNot();
    if (why) return refuse(why);
    const job = { kind: "regenerate", questionId } as const;
    if (modelId && !(await pickModel(modelId, job))) return;
    const model = modelId ? models.choices.find((c) => c.id === modelId) : models.choice;
    if (!model) return;
    setNotice("");
    chats.setNotice(key, "");
    const room = await makeRoom(model, { job });
    if (!room) return;
    agreed.current = undefined;
    if (!modelId) models.remember(chatId);
    const chosenBy = modelId ? "user" : models.chosenBy;
    void chats.send({ chatId, text: "", route: model.route, chosenBy, job, ...room }, () => {});
    // The button that was pressed is gone with its answer.
    if (shownKey === key) inputRef.current?.focus();
  };
  const showBranch = async (questionId: string, side: "previous" | "next") => {
    if (live) return refuse(STILL_ANSWERING);
    await chats.switchBranch(chatId!, questionId);
    // The other answer is a new bubble: the focus, and with it the view, goes to its counter.
    setTimeout(() => focusBranch(questionId, side));
  };
  const latestAgain = useRef({ again, showBranch });
  latestAgain.current = { again, showBranch };
  const againActions = useMemo<AgainActions>(
    () => ({
      models: models.choices.map((c) => ({ id: c.id, label: c.label, hint: c.placeLabel })),
      onAgain: (questionId, modelId) => void latestAgain.current.again(questionId, modelId),
      onBranch: (questionId, side) => void latestAgain.current.showBranch(questionId, side),
    }),
    [models.choices],
  );

  // "ลองใหม่" of the jobs page is this chat's own: it waits only while that is loading, and is
  // otherwise done or dropped at once, never sent at some later time.
  const isLoading =
    threadLoad === "loading" || (!models.choice && (models.load === "loading" || models.searching.length > 0));
  useEffect(() => {
    if (!intent || (intent === "retry" && isLoading)) return;
    onIntentDone?.();
    if (intent === "model") return void openModelPicker();
    const last = stored.at(-1);
    if (last?.kind === "ai" && last.retryLabel) retry(last.id);
  }, [intent, isLoading]);

  /** `false` when the chat stays on the model it has. */
  const pickModel = async (id: string, job?: Job) => {
    setNotice("");
    chats.setNotice(key, "");
    const model = models.choices.find((c) => c.id === id);
    if (model && !live && !(await makeRoom(model, { job }))) return false;
    const refusal = await models.pick(id);
    // What was said while it was being checked is over.
    setNotice("");
    // Kept with the chat, which may not be on screen any more.
    if (!refusal) return refusal === null;
    chats.setNotice(key, refusal);
    if (shownKey === key) inputRef.current?.focus();
    return false;
  };
  const change = (next: ComposerState, perm: string) => {
    setComposer(next);
    chats.setMode(key, next.mode);
    setPermId(perm);
    setNotice(next.mode !== "loop" && perm === "ask" ? "" : NOT_AVAILABLE);
  };
  const useStarter = (prompt: string, mode: Mode) => {
    chats.setDraft(key, prompt);
    change({ ...composer, mode }, permId);
    inputRef.current?.focus();
  };

  const options = models.choices.map((c) => ({ id: c.id, name: c.label, hint: c.placeLabel }));
  // Without a choice the picker must not look as if the first model were chosen.
  if (!models.choice) options.unshift({ id: "", name: options.length ? "เลือกโมเดล" : "ยังไม่มีโมเดล", hint: "" });

  const chat = (
    <ChatView
      messages={messages}
      requests={requests}
      textOf={textOf}
      askNotice={askNotice}
      onDecide={onDecide}
      onGo={onGo}
      onRetry={retry}
      planActions={planActions}
      againActions={againActions}
      onStarter={useStarter}
      inputRef={inputRef}
      money={money}
      meter={liveMeter({
        draft,
        historyChars: chatId ? historyChars : null,
        route: threadLoad === "ready" ? models.choice?.route : undefined,
        fileTokens,
      })}
      banner={
        <>
          <ChatBanner
            models={models}
            missingNote={models.missing && models.searching.length === 0 ? noModel : undefined}
            onSaveAgain={
              state.unsaved.some((u) => u.chatId === chatId) ? () => chatId && void chats.saveAgain(chatId) : undefined
            }
            threadLoad={threadLoad}
            onReopen={() => chatId && void chats.open(chatId)}
            onGo={onGo}
            tools={
              <>
                <ToolsNotice chatId={chatId} onGo={onGo} />
                <BrainNotice brain={chats.brain} chatId={chatId} onGo={onGo} />
              </>
            }
          />
          {chatId && (
            <QueuePanel
              key={chatId}
              queue={queue}
              cost={queueEstimate}
              isAnswering={isRunning}
              isGoing={!!queues.going[chatId]}
              waitingFor={
                rewrite ? "words" : live && pending.some((p) => p.conversationId === chatId) ? "approval" : undefined
              }
              onEdit={(item, text) => chats.queue.update(chatId, item, text)}
              onRemove={(itemId) => chats.queue.remove(chatId, itemId)}
              onMove={(itemId, to) => chats.queue.move(chatId, itemId, to)}
              onPause={() => chats.queue.pause(chatId, "user")}
              onResume={() => void resumeQueue()}
            />
          )}
        </>
      }
      composer={{
        isQueueing,
        composer,
        onComposer: (next) => change(next, permId),
        draft,
        onDraft: (text) => {
          chats.setDraft(key, text);
          setNotice("");
        },
        models: options,
        modelId: models.choice?.id ?? "",
        onModel: (id) => void pickModel(id),
        permId,
        onPerm: (perm) => change(composer, perm),
        notice: notice || state.notices[key] || (rewrite?.isEditing ? EDITING : thread?.notice) || "",
        onSend: () => void send(draft),
        onStop: live && chatId ? () => chats.stop(chatId) : undefined,
        isAwaited: rewrite?.isEditing,
        isPreview: false,
        files: attached.map(({ attachmentId, name, mime }) => ({
          id: attachmentId,
          name,
          offBecause:
            isImage(mime) && models.choice?.route.canSeeImages === false
              ? `${models.choice.route.modelLabel} ไม่รับภาพ`
              : undefined,
        })),
        onAttach: () => void chats.attach(chatId, models.choice?.route),
        onDetach: (id) => chats.detach(chatId, id),
        options: (
          <OptionsMenu
            quick={(close) => <BrainQuick brain={chats.brain} chatId={chatId} money={money} close={close} />}
            onGo={onGo}
          />
        ),
        below: <BrainError brain={chats.brain} chatId={chatId} />,
        inputRef,
      }}
    />
  );
  return (
    <>
      {chat}
      {asking && (
        <RoomDialog
          modelLabel={asking.model.route.modelLabel}
          window={asking.model.route.contextWindow!}
          tokens={asking.room.tokens}
          messageCount={asking.room.messageCount}
          cutCount={asking.room.cutCount}
          summarizer={`${asking.summarizer.label} (${asking.summarizer.placeLabel})`}
          onCancel={() => asking.answer(false)}
          onConfirm={() => asking.answer(true)}
        />
      )}
      {rewrite && !rewrite.isEditing && (
        <RewriteDialog
          original={rewrite.original}
          rewritten={rewrite.rewritten}
          onClose={() => chats.stop(chatId!)}
          onAccept={(isAlways) => void chats.chooseWords(chatId!, "accept", isAlways)}
          onEdit={() => {
            chats.editWords(chatId!);
            // After the dialog gave the focus back.
            setTimeout(() => inputRef.current?.focus());
          }}
          onReject={() => void chats.chooseWords(chatId!, "reject")}
        />
      )}
      {openPlan && (
        <PlanDrawer
          doc={openPlan}
          isUntouched={!live && !rows?.some((m) => m.branch) && hasOnlyRead(rows ?? [])}
          onClose={() => setOpenPlanId(null)}
          onAdd={(quote, text) => chats.addPlanComment(chatId!, openPlan.id, quote, text)}
          onDelete={(id) => chats.deletePlanComment(chatId!, id)}
          onRevise={() => goWithPlan(openPlan.id, "revisePlan")}
          onApprove={() => goWithPlan(openPlan.id, "approvePlan")}
        />
      )}
    </>
  );
}
