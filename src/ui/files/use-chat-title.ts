import { useCallback } from "react";
import { appChats } from "../chat/live/chat-store";
import { useStore } from "../store";
import { quotedTitle } from "../tools/request-view";

/** The title of a chat, ready to stand in quotes; `undefined` without a chat. */
export function useChatTitle() {
  const { list } = useStore(appChats().store);
  return useCallback(
    (chatId: string | null) => {
      if (!chatId) return undefined;
      const chat = list.items.find((c) => c.id === chatId);
      if (chat) return quotedTitle(chat.title);
      return list.load === "ready" ? "แชตที่ลบแล้ว" : "แชต";
    },
    [list],
  );
}
