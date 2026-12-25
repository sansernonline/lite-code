import { useEffect, useState } from "react";
import { pendingList } from "../../core/status/pending";
import { PAGE_GROUPS, type Os } from "./logic/nav";
import { shortcutForEvent, shortcutLabel } from "./logic/shortcuts";
import { Icon } from "./icons";
import { OPEN_CHAT_TITLE } from "./mock-data";
import { ChatPage } from "../chat/ChatPage";
import { CONVERSATION_CHAT_ID } from "../chat/PreviewChat";
import { ConnectionsPage } from "../connections/ConnectionsPage";
import { OverviewPanel, useOverviewState, type OverviewState } from "../chat/OverviewPanel";
import { HistoryPage } from "../obs/HistoryPage";
import { useMoneySetting } from "../settings/money-setting";
import { SettingsPage } from "../settings/SettingsPage";
import { AskPage } from "../status/AskPage";
import { useAsk } from "../status/ask-store";
import { LegendPage } from "../status/LegendPage";
import { useWork } from "../status/work-store";
import type { Theme, ThemeController } from "../theme/theme";
import { KeysDialog } from "./KeysDialog";
import { MoreMenu } from "./MoreMenu";
import { Rail } from "./Rail";
import { useShellData } from "./shell-data";

type Overlay = "none" | "more" | "keys";

const detectOs = (): Os => {
  if (/Mac/.test(navigator.platform)) return "mac";
  return /Win/.test(navigator.platform) ? "windows" : "linux";
};

const toggleOverview = (s: OverviewState): OverviewState => (s === "open" ? "closed" : "open");
const labelOf = (id: string) => PAGE_GROUPS.flatMap((g) => g.pages).find((p) => p.id === id)?.label ?? id;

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
  const { view: viewChat } = work;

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
  const go = (id: string) => {
    setView(id);
    setOverlay("none");
  };
  const openChat = (id: string) => {
    setChatId(id || null);
    go("home");
  };
  const pausedTask =
    chatId && statusOf(chatId) === "paused"
      ? { notice: work.notices[chatId], onResume: () => work.resume(chatId) }
      : undefined;
  const isOverviewShown = view === "home" && overview !== "closed";
  const allChats = [...data.projects.flatMap((p) => p.chats), ...data.others];
  const title = view === "home" ? (allChats.find((c) => c.id === chatId)?.title ?? OPEN_CHAT_TITLE) : labelOf(view);

  return (
    <div
      className={["app", isRailMini && "railmini", isOverviewShown && `ins ins-${overview}`].filter(Boolean).join(" ")}
    >
      <Rail
        os={os}
        view={view}
        chatId={chatId}
        decisions={ask.decisions}
        statusOf={statusOf}
        data={data}
        onGo={go}
        onOpenChat={openChat}
        onMore={() => setOverlay("more")}
        onToggleRail={() => setIsRailMini((m) => !m)}
      />
      <div className="main">
        {view !== "settings" && view !== "ask" && (
          <header className="hhead">
            <div className="ht">
              <b>{title}</b>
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
                <Icon name="chev" />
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
        {view === "home" ? (
          <main className="body chatbody" tabIndex={-1}>
            <ChatPage
              key={chatId ?? "new"}
              chatId={chatId}
              money={money}
              requests={pendingList(ask.decisions).filter((p) => p.workItemId === chatId)}
              onDecide={ask.decideOne}
              onGo={go}
              onOpenChat={openChat}
            />
          </main>
        ) : view === "settings" ? (
          <main className="body" tabIndex={-1}>
            <SettingsPage theme={theme} money={money} onTheme={setTheme} onMoney={setMoney} />
          </main>
        ) : view === "ask" ? (
          <main className="body" tabIndex={-1}>
            <AskPage
              decisions={ask.decisions}
              notice={ask.notice}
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
            <ConnectionsPage />
          </main>
        ) : view === "legend" ? (
          <main className="body" tabIndex={-1}>
            <LegendPage />
          </main>
        ) : (
          <main className="body" tabIndex={-1}>
            <h2 className="pgtitle">{labelOf(view)}</h2>
            <p className="crumb">หน้านี้ยังไม่เปิดในชิ้นงานนี้</p>
          </main>
        )}
      </div>
      {view === "home" && overview !== "closed" && (
        <OverviewPanel
          key={chatId ?? "new"}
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
