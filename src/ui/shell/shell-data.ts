/** What the shell shows around the pages: in the app what is stored, in the preview the mockup's sample. */
import { useEffect } from "react";
import { DATA_IMPORTED } from "../../core/data/export/archive";
import type { QueueCount } from "../../core/chat/queue";
import type { WorkStatus } from "../../core/status/models";
import { liveCore } from "../app-source";
import { appChats } from "../chat/live/chat-store";
import { appConnections } from "../connections/connections-store";
import { activeModel } from "../chat/live/model-choice";
import { statusOfRound } from "../home/run-view";
import { useStore } from "../store";
import { chipOf, type Chip } from "./chip";
import {
  MOCK_AGENTS,
  MOCK_CONNECTION,
  OPEN_PROJECT,
  PINNED_AND_OTHER,
  PROJECTS,
  type ChatRow,
  type Project,
} from "./mock-data";

export type ShellData = {
  isLive: boolean;
  projects: Project[];
  /** Pinned chats and those of no project. */
  others: ChatRow[];
  openProject?: Project;
  chip: Chip;
  /** Chats that sum up the status of their agents. */
  parentIds: ReadonlySet<string>;
  /** The stored chats could not be, or are not yet, read. */
  chatList?: { load: "loading" | "ready" | "failed"; retry: () => void };
  /** In the app the status comes from the answers that are running. */
  statusOf?: (chatId: string) => WorkStatus;
  /** Tells the app which chat is on screen. */
  viewChat?: (chatId: string | null) => void;
  stopAll?: () => void;
  /** Of every chat with messages waiting. */
  queueCounts?: Readonly<Record<string, QueueCount>>;
  /** Of chats with a queue, which may be older than the list. */
  queueTitles?: Readonly<Record<string, string>>;
};

const PREVIEW: ShellData = {
  isLive: false,
  projects: PROJECTS,
  others: PINNED_AND_OTHER,
  openProject: OPEN_PROJECT,
  chip: MOCK_CONNECTION,
  parentIds: new Set(MOCK_AGENTS.map((a) => a.chatId)),
};

function useLiveShell(onImported: (chatIds: Set<string>) => void): ShellData {
  const chats = appChats();
  const connections = appConnections();
  const { list, rounds } = useStore(chats.store);
  const connectionState = useStore(connections.store);
  const { connectionId } = useStore(activeModel);
  const { pending } = useStore(chats.tools.store);
  const { counts, titles } = useStore(chats.queue.store);

  useEffect(() => {
    void chats.loadList();
    void chats.queue.loadCounts();
    void connections.load();
    const reload = () => {
      void chats.reload().then(onImported);
      void connections.load();
    };
    window.addEventListener(DATA_IMPORTED, reload);
    return () => window.removeEventListener(DATA_IMPORTED, reload);
  }, []);

  const statusOf = (id: string) =>
    statusOfRound(
      pending.some((p) => p.conversationId === id),
      rounds[id],
    );
  return {
    isLive: true,
    projects: [],
    others: list.items.map(({ id, title }) => ({ id, title, pinned: false, status: statusOf(id) })),
    chip: chipOf(connectionState, connectionId),
    parentIds: new Set(),
    chatList: { load: list.load, retry: () => void chats.loadList() },
    statusOf,
    viewChat: chats.view,
    stopAll: chats.stopEverything,
    queueCounts: counts,
    queueTitles: titles,
  };
}

export const useShellData: typeof useLiveShell = liveCore() ? useLiveShell : () => PREVIEW;
