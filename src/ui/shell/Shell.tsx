import { useEffect, useState } from "react";
import { BrainPage } from "../brain/BrainPage";
import { pendingList } from "../../core/status/pending";
import { pageLabel, type Os } from "./logic/nav";
import { shortcutForEvent, shortcutLabel } from "./logic/shortcuts";
import { Icon } from "./icons";
import { OPEN_CHAT_TITLE } from "./mock-data";
import { ChatPage, type ChatIntent } from "../chat/ChatPage";
import { openModelPicker } from "../chat/Picker";
import { QueueChip } from "../chat/queue/QueueChip";
import { NewPage } from "../home/NewPage";
import { RunPage } from "../home/RunPage";
import { CONVERSATION_CHAT_ID } from "../chat/PreviewChat";
import { FilesPage } from "../files/FilesPage";
import { MemoryPage } from "../memory/MemoryPage";
import { SafetyPage } from "../tools/SafetyPage";
import { PolicyPage } from "../tools/PolicyPage";
import { ConnectionsPage } from "../connections/ConnectionsPage";
import { OverviewPanel, useOverviewState, type OverviewState } from "../chat/OverviewPanel";
import { HistoryPage } from "../obs/HistoryPage";
import { useMoneySetting } from "../settings/money-setting";
import { SettingsPage } from "../settings/SettingsPage";
import { AskPage } from "../status/AskPage";
import { useAsk } from "../status/ask-store";
import { PageBoundary } from "./PageBoundary";
import { LegendPage } from "../status/LegendPage";
import { useWork } from "../status/work-store";
import type { Theme, ThemeController } from "../theme/theme";
import { KeysDialog } from "./KeysDialog";
import { MoreMenu } from "./MoreMenu";
import { PageHead } from "./PageHead";
import { Empty } from "./PageState";
import { Rail } from "./Rail";
import { useShellData } from "./shell-data";

type Overlay = "none" | "more" | "keys";

const detectOs = (): Os => {
  if (/Mac/.test(navigator.platform)) return "mac";
  return /Win/.test(navigator.platform) ? "windows" : "linux";
};

const toggleOverview = (s: OverviewState): OverviewState => (s === "open" ? "closed" : "open");

export function Shell({ themeController }: { themeController: ThemeController }) {
  const os = detectOs();
  const [theme, setThemeState] = useState(themeController.getTheme());
  const [money, setMoney] = useMoneySetting();
  const [view, setView] = useState("home");
  const [chatId, setChatId] = useState<string | null>(null);
  const [overlay, setOverlay] = useState<Overlay>("none");
  const [isRailMini, setIsRailMini] = useState(false);
  const [overview, setOverview] = useOverviewState();
  const ask = useAsk();
  const work = useWork(ask.decisions);
  // The open chat may be one the import replaced.
  const data = useShellData((ids) => setChatId((id) => (id && ids.has(id) ? id : null)));
  const statusOf = data.statusOf ?? work.statusOf;
  const viewChat = data.viewChat ?? work.view;

  useEffect(() => viewChat(view === "home" ? chatId : null), [viewChat, view, chatId]);

  const closeOverlay = () => {
    setOverlay("none");
    document.getElementById("more-btn")?.focus();
  };

  useEffect(() => {
    const actions: Record<string, () => void> = {
      palette: () => setOverlay("more"),
      keys: () => setOverlay("keys"),
      rail: () => setIsRailMini((m) => !m),
      // Only the chat has the button. The focus goes there so Tab and Esc work in the list.
      model: () => {
        if (openModelPicker()) setOverlay("none");
      },
      overview: () => {
        setView("home");
        setOverview(toggleOverview);
      },
      close: closeOverlay,
      stop: () => data.stopAll?.(),
    };
    const onKey = (e: KeyboardEvent) => {
      const action = actions[shortcutForEvent(e, os) ?? ""];
      if (!action) return;
      e.preventDefault();
      action();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [os]);

  const setTheme = (next: Theme) => {
    themeController.setTheme(next);
    setThemeState(next);
  };
  const [visit, setVisit] = useState(0);
  // What another page asked the chat to do when it opens.
  const [intent, setIntent] = useState<ChatIntent | null>(null);
  const go = (id: string) => {
    // A message about a press belongs to the page it was made on.
    ask.clearNotice();
    setVisit((n) => n + 1);
    setView(id);
    setOverlay("none");
    setIntent(null);
  };
  const openChat = (id: string, next?: ChatIntent) => {
    setChatId(id || null);
    go("home");
    setIntent(next ?? null);
  };
  const pausedTask =
    chatId && statusOf(chatId) === "paused"
      ? { notice: work.notices[chatId], onResume: () => work.resume(chatId) }
      : undefined;
  const isOverviewShown = view === "home" && overview !== "closed";
  const allChats = [...data.projects.flatMap((p) => p.chats), ...data.others];
  const title = allChats.find((c) => c.id === chatId)?.title ?? data.queueTitles?.[chatId ?? ""] ?? OPEN_CHAT_TITLE;

  return (
    <div
      className={["app", isRailMini && "railmini", isOverviewShown && `ins ins-${overview}`].filter(Boolean).join(" ")}
    >
      <Rail
        os={os}
        view={view}
        chatId={chatId}
        decisions={ask.decisions}
        decisionsLoad={ask.load}
        statusOf={statusOf}
        data={data}
        onGo={go}
        onOpenChat={openChat}
        onMore={() => setOverlay("more")}
        onToggleRail={() => setIsRailMini((m) => !m)}
      />
      <div className="main">
        {view === "home" && (
          <header className="hhead">
            <div className="ht r12-hq">
              <b>{title}</b>
              <QueueChip count={data.queueCounts?.[chatId ?? ""]} />
            </div>
            {data.openProject && (
              <button
                type="button"
                className="btn sm ghost r12-ws"
                aria-label={`โปรเจกต์ตอนนี้ ${data.openProject.name}`}
              >
                <span className="ag-pj" style={{ ["--pj" as string]: `var(${data.openProject.tone})` }}>
                  {data.openProject.initial}
                </span>
                <span>{data.openProject.name}</span>
                <span className="chev down" aria-hidden="true" />
              </button>
            )}
            <div className="zen-hb">
              <button
                type="button"
                className="r6-ib"
                title={`หยุดทุกงาน (${shortcutLabel("stop", os)})`}
                aria-label="หยุดทุกงาน"
                onClick={data.stopAll}
              >
                <Icon name="stop" />
              </button>
              <button
                type="button"
                className="r6-ib"
                title={`แผงภาพรวม (${shortcutLabel("overview", os)})`}
                aria-label="แผงภาพรวม"
                aria-pressed={overview === "open"}
                onClick={() => setOverview(toggleOverview)}
              >
                <Icon name="panel" />
              </button>
            </div>
          </header>
        )}
        <PageBoundary key={`${view} ${chatId}`} visit={visit} onStop={() => data.stopAll?.()}>
          {view === "home" ? (
            <main className="body chatbody" tabIndex={-1}>
              <ChatPage
                key={chatId ?? "new"}
                chatId={chatId}
                money={money}
                requests={pendingList(ask.decisions).filter((p) => p.workItemId === chatId)}
                textOf={ask.textOf}
                askNotice={ask.noticeFor(chatId)}
                onDecide={ask.decideOne}
                onGo={go}
                onOpenChat={openChat}
                intent={intent}
                onIntentDone={() => setIntent(null)}
              />
            </main>
          ) : view === "new" && data.isLive ? (
            <main className="body" tabIndex={-1}>
              <NewPage money={money} onGo={go} />
            </main>
          ) : view === "run" ? (
            <main className="body" tabIndex={-1}>
              <RunPage chats={allChats} statusOf={statusOf} onGo={go} onOpenChat={openChat} />
            </main>
          ) : view === "settings" ? (
            <main className="body" tabIndex={-1}>
              <SettingsPage theme={theme} money={money} onTheme={setTheme} onMoney={setMoney} onGo={go} />
            </main>
          ) : view === "ask" ? (
            <main className="body" tabIndex={-1}>
              <AskPage
                decisions={ask.decisions}
                load={ask.load}
                onReload={ask.reload}
                notice={ask.notice}
                textOf={ask.textOf}
                onDecide={ask.decideOne}
                onApproveMany={ask.approveMany}
                onDecideMany={ask.decideMany}
                onGo={go}
              />
            </main>
          ) : view === "hist" ? (
            <main className="body" tabIndex={-1}>
              <HistoryPage money={money} onGo={go} />
            </main>
          ) : view === "conn" && data.isLive ? (
            <main className="body" tabIndex={-1}>
              <ConnectionsPage onGo={go} />
            </main>
          ) : view === "brain" && data.isLive ? (
            <main className="body" tabIndex={-1}>
              <BrainPage onGo={go} />
            </main>
          ) : view === "files" && data.isLive ? (
            <main className="body" tabIndex={-1}>
              <FilesPage chatId={chatId} onGo={go} />
            </main>
          ) : view === "memory" && data.isLive ? (
            <main className="body" tabIndex={-1}>
              <MemoryPage chatId={chatId} onGo={go} />
            </main>
          ) : view === "safe" && data.isLive ? (
            <main className="body" tabIndex={-1}>
              <SafetyPage onGo={go} />
            </main>
          ) : view === "policy" && data.isLive ? (
            <main className="body" tabIndex={-1}>
              <PolicyPage onGo={go} />
            </main>
          ) : view === "legend" ? (
            <main className="body" tabIndex={-1}>
              <LegendPage onGo={go} />
            </main>
          ) : (
            <main className="body" tabIndex={-1}>
              <PageHead page={view} sub="ยังใช้ไม่ได้ในรุ่นนี้" onGo={go} />
              <div className="col">
                <Empty
                  title="หน้านี้ยังใช้ไม่ได้ในรุ่นนี้"
                  text="ระหว่างนี้สั่งงานและดูผลได้ในแชต"
                  action={{ label: "ไปที่แชต", onAct: () => go("home") }}
                />
              </div>
            </main>
          )}
        </PageBoundary>
      </div>
      {view === "home" && overview !== "closed" && (
        <PageBoundary key={chatId ?? "new"} visit={visit} isPanel onStop={() => data.stopAll?.()}>
          <OverviewPanel
            chatId={chatId ?? ""}
            money={money}
            state={overview}
            hasWork={!data.isLive && chatId === CONVERSATION_CHAT_ID}
            isLive={data.isLive}
            paused={pausedTask}
            shortcut={shortcutLabel("overview", os)}
            onState={(next) => setOverview(() => next)}
            onGo={go}
          />
        </PageBoundary>
      )}
      {overlay === "more" && (
        <MoreMenu
          os={os}
          current={view}
          onPick={go}
          onTheme={(next) => {
            setTheme(next);
            closeOverlay();
          }}
          onClose={closeOverlay}
        />
      )}
      {overlay === "keys" && <KeysDialog os={os} onClose={closeOverlay} />}
    </div>
  );
}
