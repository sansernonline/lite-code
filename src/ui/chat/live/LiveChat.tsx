/** The app: stored chats and real models. */
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { BrainError, BrainQuick } from "../../brain/BrainBar";
import { BrainNotice } from "../../brain/BrainNotice";
import { useStore } from "../../store";
import type { ChatPageProps } from "../ChatPage";
import { ChatView } from "../ChatView";
import { OptionsMenu } from "../OptionsMenu";
import { openModelPicker } from "../Picker";
import { newComposer, NOT_AVAILABLE, type ComposerState, type Mode } from "../logic/composer";
import { ToolsNotice } from "../../tools/ToolsNotice";
import { ChatBanner } from "./ChatBanner";
import { appChats, keyOf, retryOf } from "./chat-store";
import { liveMeter } from "./live-meter";
import { NO_MODEL } from "./model-choice";
import { liveMessage, threadView } from "./thread-view";
import { useModels } from "./use-models";

/** The chat on screen, which outlives the page: it is mounted again for every chat. */
let shownKey: string | undefined;

const STILL_ANSWERING = "กำลังตอบอยู่ — รอให้จบ หรือกดหยุดก่อน";

export function LiveChat(props: ChatPageProps) {
  const { chatId, money, requests, textOf, askNotice, onDecide, onGo, onOpenChat, intent, onIntentDone } = props;
  const chats = appChats();
  const state = useStore(chats.store);
  const { pending } = useStore(chats.tools.store);
  const [composer, setComposer] = useState(newComposer);
  const [permId, setPermId] = useState("ask");
  const [notice, setNotice] = useState("");
  const inputRef = useRef<HTMLTextAreaElement>(null);

  const key = keyOf(chatId);
  const draft = state.drafts[key] ?? "";
  const thread = chatId ? state.threads[chatId] : undefined;
  const threadLoad = chatId ? (thread?.load ?? "loading") : "ready";
  const rows = thread?.rows;
  const models = useModels(chatId, rows);
  const live = thread?.live ?? null;
  const stored = useMemo(() => threadView(rows ?? [], null), [rows]);
  // Stored bubbles keep their identity while an answer arrives, so only that one is drawn again.
  const messages = useMemo(() => {
    if (!live) return stored;
    const waiting = new Set(pending.filter((p) => p.conversationId === chatId).map((p) => p.callId));
    // The question being answered is not an unanswered one.
    const before = stored.filter((m) => !m.id.startsWith("unanswered-"));
    return [...before, liveMessage(live, waiting)];
  }, [stored, live, pending, chatId]);
  const historyChars = useMemo(
    () => stored.reduce((n, m) => n + (m.kind === "switch" ? 0 : m.text.length), 0),
    [stored],
  );
  const isAvailable = composer.mode === "chat" && permId === "ask";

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

  const send = (text: string, isResume?: boolean, isRetry?: boolean) => {
    if (!isAvailable) return refuse(NOT_AVAILABLE);
    if (threadLoad !== "ready") return refuse("ยังอ่านข้อความของแชตนี้ไม่ได้ — รอสักครู่ หรือกดลองอีกครั้ง");
    if (live) return refuse(STILL_ANSWERING);
    if (!models.choice) {
      return refuse(models.missingNote ? `${models.missingNote} · ข้อความที่พิมพ์ไว้ยังอยู่` : NO_MODEL);
    }
    if (!isResume && text.trim() === "") return refuse("พิมพ์ข้อความก่อนส่ง");
    setNotice("");
    models.remember(chatId);
    const { route } = models.choice;
    void chats.send({ chatId, text, route, chosenBy: models.chosenBy, isResume, isRetry }, (id) => {
      models.remember(id);
      if (shownKey !== key) return;
      chats.takeDraft(id);
      onOpenChat(id);
    });
  };

  // "ลองต่อ" continues the cut answer; "ลองใหม่" asks the last question again.
  const askAgain = (id: string) => {
    const again = retryOf(rows ?? [], id);
    if (again) send(again.text, again.isResume, true);
  };
  // One function for the life of the page, so an arriving answer does not redraw every other bubble.
  const latest = useRef(askAgain);
  latest.current = askAgain;
  const retry = useCallback((id: string) => latest.current(id), []);

  // "ลองใหม่" of the jobs page is this chat's own: it waits only while that is loading, and is
  // otherwise done or dropped at once, never sent at some later time.
  const isLoading =
    threadLoad === "loading" || (!models.choice && (models.load === "loading" || models.searching.length > 0));
  useEffect(() => {
    if (!intent || (intent === "retry" && isLoading)) return;
    onIntentDone?.();
    if (intent === "model") return void openModelPicker();
    const last = messages.at(-1);
    if (last?.kind === "ai" && last.retryLabel) retry(last.id);
  }, [intent, isLoading]);

  const change = (next: ComposerState, perm: string) => {
    setComposer(next);
    setPermId(perm);
    setNotice(next.mode === "chat" && perm === "ask" ? "" : NOT_AVAILABLE);
  };
  const useStarter = (prompt: string, mode: Mode) => {
    chats.setDraft(key, prompt);
    change({ ...composer, mode }, permId);
    inputRef.current?.focus();
  };

  const options = models.choices.map((c) => ({ id: c.id, name: c.label, hint: c.placeLabel }));
  // Without a choice the picker must not look as if the first model were chosen.
  if (!models.choice) options.unshift({ id: "", name: options.length ? "เลือกโมเดล" : "ยังไม่มีโมเดล", hint: "" });

  return (
    <ChatView
      messages={messages}
      requests={requests}
      textOf={textOf}
      askNotice={askNotice}
      onDecide={onDecide}
      onGo={onGo}
      onRetry={retry}
      onStarter={useStarter}
      inputRef={inputRef}
      money={money}
      meter={liveMeter({
        draft,
        historyChars: chatId ? historyChars : null,
        route: threadLoad === "ready" ? models.choice?.route : undefined,
      })}
      banner={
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
      }
      composer={{
        composer,
        onComposer: (next) => change(next, permId),
        draft,
        onDraft: (text) => {
          chats.setDraft(key, text);
          setNotice("");
        },
        models: options,
        modelId: models.choice?.id ?? "",
        onModel: models.pick,
        permId,
        onPerm: (perm) => change(composer, perm),
        notice: notice || state.notices[key] || thread?.notice || "",
        onSend: () => send(draft),
        onStop: live && chatId ? () => chats.stop(chatId) : undefined,
        isPreview: false,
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
}
