import type { Registry } from "./registry";
import type { Capability, Route } from "./types";

export const OPTION_NEEDS = {
  reasoningEffort: "reasoning",
  attachImage: "vision",
  tools: "toolCalling",
  jsonSchema: "jsonSchema",
  promptCache: "promptCache",
} as const satisfies Record<string, Capability>;
export type RouteOption = keyof typeof OPTION_NEEDS;

const CAPABILITY_LABEL: Record<Capability, string> = {
  streaming: "สตรีมผลลัพธ์",
  toolCalling: "เรียกเครื่องมือ",
  vision: "รับภาพ",
  reasoning: "ให้เหตุผล",
  jsonSchema: "บังคับผลลัพธ์ตาม JSON schema",
  promptCache: "แคช prompt",
};

/** What the UI greys out for this route, with the reason shown beside it (FR-MDL-05). "unknown" counts as not supported. */
export function routeCapabilityCheck(route: Route, options: RouteOption[]) {
  const disabledOptions = options.flatMap((option) => {
    const state = route.capabilities[OPTION_NEEDS[option]];
    if (state === "supported") return [];
    const label = CAPABILITY_LABEL[OPTION_NEEDS[option]];
    const reason = state === "unsupported" ? `เส้นทางนี้ไม่รองรับ${label}` : `ยังไม่ได้ตรวจว่าเส้นทางนี้รองรับ${label}`;
    return [{ option, reason }];
  });
  return { ok: disabledOptions.length === 0, disabledOptions };
}

export type ProbeRunners = Partial<Record<Capability, () => Promise<boolean>>>;

/** Runs the given probes; stores only the flags that passed and names the ones that did not (FR-CONN-04). */
export async function probeRoute(registry: Registry, routeId: string, runners: ProbeRunners): Promise<string | null> {
  const failed: Capability[] = [];
  for (const [name, run] of Object.entries(runners) as [Capability, () => Promise<boolean>][]) {
    const passed = await run().catch(() => false);
    if (passed) registry.setCapabilities(routeId, { [name]: "supported" });
    else failed.push(name);
  }
  if (failed.length === 0) return null;
  const names = failed.map((c) => CAPABILITY_LABEL[c]).join(", ");
  return `ตรวจความสามารถไม่ครบ: ${names} — ไม่ผ่าน ตัวเลือกที่เกี่ยวข้องจะถูกปิดกับเส้นทางนี้`;
}
