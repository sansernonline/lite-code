/** Once per outage (TC-NFR-048); it leaves by itself when Mini Brain works again. */
import { useStore } from "../store";
import { NOTICE_DOWN, NOTICE_KEY } from "./brain-text";
import type { createBrainStore } from "./brain-store";

type Props = { brain: ReturnType<typeof createBrainStore>; chatId: string | null; onGo: (page: string) => void };

export function BrainNotice({ brain, chatId, onGo }: Props) {
  const { notice, chats, config } = useStore(brain.store);
  const isOffHere = config?.enabled === false || chats[chatId ?? "new"] === false;
  if (!notice || isOffHere) return null;
  return (
    <div className="note warm cnote brainnote" role="status">
      <span>{notice === "key" ? NOTICE_KEY : NOTICE_DOWN}</span>
      <button type="button" className="btn sm" onClick={() => onGo("brain")}>
        เปิดหน้า “Mini Brain”
      </button>
    </div>
  );
}
