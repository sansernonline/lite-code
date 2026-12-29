/** Time and cost before a job starts, from the turns this machine has already seen (D182). */
import type { ChatRoute } from "../../core/chat/turn";
import type { UsageRow } from "../../core/obs/store";
import type { StyleId } from "./styles";

/** The requests of each answered turn of this model on this account. */
function pastTurns(rows: readonly UsageRow[], { modelLabel, connection }: ChatRoute) {
  const turns = new Map<string, UsageRow[]>();
  for (const row of rows) {
    if (!row.turnId || row.modelLabel !== modelLabel || row.routeLabel !== connection.name) continue;
    turns.set(row.turnId, [...(turns.get(row.turnId) ?? []), row]);
  }
  // A figure that was not recorded would count as nothing and pull the estimate down.
  const isWhole = (r: UsageRow) =>
    r.status === "ok" && r.tokensIn !== null && r.tokensOut !== null && r.totalMs !== null;
  return [...turns.values()].filter((requests) => requests.every(isWhole));
}

/** The value that `share` of them do not exceed; `null` for none. */
function quantile(values: number[], share: number) {
  const sorted = [...values].sort((a, b) => a - b);
  return sorted[Math.ceil(sorted.length * share) - 1] ?? null;
}

const total = (requests: UsageRow[], of: (row: UsageRow) => number) => requests.reduce((n, r) => n + of(r), 0);

export function estimate(rows: readonly UsageRow[], route: ChatRoute, style: StyleId) {
  const all = pastTurns(rows, route);
  // The fast style has no tools, so it takes one request; the detailed one adds work to a usual turn.
  const turns = style === "fast" ? all.filter((requests) => requests.length === 1) : all;
  const share = style === "deep" ? 0.75 : 0.5;
  const { priceInMicros: priceIn, priceOutMicros: priceOut, dataRoute } = route;
  const cost = () => {
    if (dataRoute === "on_device") return 0;
    if (priceIn === null || priceOut === null) return null;
    const costs = turns.map(
      (requests) => total(requests, (r) => r.tokensIn! * priceIn + r.tokensOut! * priceOut) / 1_000_000,
    );
    return quantile(costs, share);
  };
  return {
    timeMs: quantile(
      turns.map((requests) => total(requests, (r) => r.totalMs!)),
      share,
    ),
    costUsdMicros: cost(),
    turns: turns.length,
  };
}

export function timeText(ms: number) {
  const seconds = Math.max(1, Math.round(ms / 1000));
  return seconds < 60 ? `${seconds} วินาที` : `${Math.round(seconds / 60)} นาที`;
}
