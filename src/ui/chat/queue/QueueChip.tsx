/** The number queued, as the mockup's `r12-qc` (FR-QUEUE-07); nothing at 0. */
import type { QueueCount } from "../../../core/chat/queue";
import { ChatIcon } from "../chat-icons";

export const QueueChip = ({ count }: { count: QueueCount | undefined }) =>
  count ? (
    <span className="chip k r12-qc" title="รายการที่รออยู่ในคิว">
      <ChatIcon name="queue" />
      คิว {count.waiting}
      {count.paused && " · หยุดไว้"}
    </span>
  ) : null;
