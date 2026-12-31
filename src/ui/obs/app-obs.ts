/** The app reads from the Rust core; the browser preview shows the mockup's sample (round 23, chat c1). */
import { appCore } from "../../core/providers/connections/tauri-client";
import { tauriObs, type ObsReader } from "../../core/obs/store";

const sample = (modelLabel: string, requests: number, costUsdMicros: number) => ({
  modelLabel,
  requests,
  costUsdMicros,
  unknownCost: 0,
});

const preview: ObsReader = {
  costByModel: async (id) => (id === "c1" ? [sample("Claude Sonnet 5", 2, 36_111), sample("GPT-5.2", 1, 22_222)] : []),
  requests: async () => [],
  traces: async () => [],
  items: async () => ({ sent: [], dropped: [] }),
};

export function appObs(): ObsReader {
  const core = appCore();
  return core ? tauriObs(core.invoke) : preview;
}
