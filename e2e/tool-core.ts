/** The unit tests' fake core (src/core/chat/fake-core.ts), running in the page, for the tool screens. */
import { type Page } from "@playwright/test";
import { readFileSync } from "node:fs";
import type { FakeRound, fakeCore } from "../src/core/chat/fake-core";
import type { GrantView, PendingRequest, Rule } from "../src/core/tools/commands";
import { openHome } from "./open-home";

export interface ToolSetup {
  /** The model's rounds, in order; afterwards it answers in words. */
  script?: FakeRound[];
  /** Those the connection offers. */
  models?: string[];
  /** Tokens each takes. */
  windows?: Record<string, number>;
  /** Calls of these tools wait for the user; others are done at once with `result`. */
  asks?: string[];
  risk?: number;
  result?: string;
  isCut?: boolean;
  grants?: Partial<GrantView>[];
  rules?: Rule[];
  isSandboxOff?: boolean;
  /** Core's answer about setup, over one where setup helps. */
  setupInfo?: { helps?: boolean; refusal?: string; uninstallRefusal?: string };
  /** Filled here from core's own list. */
  setupChanges?: string[][];
  /** Every call is refused with this text. */
  refusal?: string;
  /** The overview panel gets the traces of the turns, as from core. */
  hasTraces?: boolean;
  /** Requests already waiting when the app opens. */
  pending?: Partial<PendingRequest>[];
  /** The connection is a paid server with these prices, not Ollama on this computer. */
  prices?: { model: string; inMicros: number; outMicros: number }[];
  /** A chat as a restart leaves it: not opened, its queue held. */
  held?: { title: string; texts: string[]; /** Older than the chats core lists. */ isUnlisted?: boolean };
}

export type Fake = ReturnType<typeof fakeCore> & { emit: (event: string, payload: unknown) => void };
declare global {
  interface Window {
    __fake: Fake;
    /** Requests that ran after a yes, one entry a run; a repeat core refuses adds none. */
    __ran: string[];
  }
}

const GRANT = {
  id: "g1",
  workspaceId: "w",
  path: "C:\\work\\erp",
  isDir: true,
  level: "rw_ask",
  expiryKind: "until_revoked",
  expiresAt: null,
  conversationId: null,
  revokedAt: null,
  localOnly: false,
  status: "active",
};

function install(setup: ToolSetup & { grantShape: object }) {
  const CHANGES = ["fs_write", "shell", "code"];
  const groups: [string, number, string[]][] = [
    ["builtin:fs", 640, ["fs_read", "fs_write", "fs_list", "fs_search"]],
    ["builtin:shell", 380, ["shell"]],
    ["builtin:web", 520, ["web"]],
    ["builtin:code", 300, ["code"]],
  ];
  const policies: Record<string, string> = {};
  for (const name of ["fs_read", "fs_list", "fs_search"]) policies[`builtin:${name}`] = "allow_always";
  const off: Record<string, string[]> = {};
  const toolList = (chat = "new") => {
    const tools = groups.map(([toolKey, schemaTokens, names]) => ({
      toolKey,
      schemaTokens,
      enabled: !off[chat]?.includes(toolKey),
      functions: names.map((name) => ({
        name,
        description: name,
        parameters: { type: "object" },
        toolKey: `builtin:${name}`,
        policy: policies[`builtin:${name}`] ?? "ask_every",
        changes: CHANGES.includes(name),
      })),
    }));
    return {
      tools,
      toolSchemaTokens: tools.reduce((n, g) => n + (g.enabled ? g.schemaTokens : 0), 0),
      sandbox: setup.isSandboxOff
        ? { state: "unavailable", reason: "ไม่พบกล่องจำกัดสิทธิ์", remedy: "อัปเดต Lite Code แล้วเปิดแอปใหม่" }
        : { state: "available" },
    };
  };

  const ready = import(/* @vite-ignore */ "/src/core/chat/fake-core.ts" as string).then(async (module) => {
    const fake = module.fakeCore();
    fake.connections.push({
      id: "conn-1",
      name: "Ollama",
      dialect: "openai_compat",
      baseUrl: "http://localhost:11434/v1",
      presetId: "ollama",
      dataRoute: "on_device",
      status: "ready",
      hasSecret: false,
      secretHint: null,
      ...(setup.prices && {
        name: "คลาวด์",
        baseUrl: "https://llm.example.com/v1",
        presetId: null,
        dataRoute: "direct",
        modelPrices: setup.prices,
      }),
    });
    if (setup.held) {
      const { title, texts } = setup.held;
      await fake.core.invoke("conversation_create", { title });
      const conversationId = fake.conversations[0].id;
      const item = { conversationId, modelChoiceId: "conn-1\nllama3", modelLabel: "llama3", mode: "chat" };
      for (const text of texts) await fake.core.invoke("queue_add", { item: { ...item, text } });
      await fake.core.invoke("queue_pause", { conversationId, reason: "app_restarted" });
    }
    fake.provider.script = setup.script ?? [];
    if (setup.models) fake.provider.models = setup.models;
    if (setup.windows) fake.provider.windows = setup.windows;
    fake.tools.grants = (setup.grants ?? [{}]).map((grant) => ({ ...setup.grantShape, ...grant }));
    fake.tools.rules = setup.rules ?? [];
    fake.tools.pending = setup.pending ?? [];
    fake.tools.call = (call: any) => {
      if (setup.refusal) return { state: "denied", message: setup.refusal, page: "safe" };
      if (!setup.asks?.includes(call.name)) {
        const content = setup.result ?? "ผลของเครื่องมือ";
        return { state: "done", result: { origin: "tool_result", content, truncated: !!setup.isCut } };
      }
      const pendingId = `p-${call.callId}`;
      fake.tools.pending.push({
        pendingId,
        conversationId: call.conversationId,
        runId: call.runId,
        callId: call.callId,
        toolKey: `builtin:${call.name}`,
        args: call.args,
        title: `${call.name} ${call.args.path ?? call.args.command ?? ""}`,
        target: call.args.path ?? call.args.cwd ?? call.args.url ?? "",
        outside: false,
        advice: null,
        asksEveryTime: false,
        risk: setup.risk ?? 1,
        waitingSince: Date.now(),
      });
      fake.emit("pending:created", { pendingId });
      return { state: "awaiting_approval", pendingId };
    };
    window.__fake = fake;
    return fake;
  });

  window.__ran = [];
  const invoke = async (command: string, args: any = {}) => {
    const fake = await ready;
    if (command === "command_simulate") {
      fake.calls.push([command, args]);
      return {
        parse: { ok: true, commands: [args.commandLine], opaque: [] },
        deterministicRisk: "read_only",
        layerVerdicts: [],
        wouldAsk: true,
        verdict: "ask",
        message: null,
        securityBoundary: "os_sandbox",
        disclaimer: "ผลนี้มาจากการอ่านข้อความคำสั่ง ซึ่งไม่ใช่ขอบเขตความปลอดภัย",
      };
    }
    if (command === "turn_trace_list" && setup.hasTraces)
      return fake.calls
        .filter(([name]: [string]) => name === "turn_trace_save")
        .map(([, { turnId, trace }]: [string, any]) => ({ ...trace, turnId, requests: [] }))
        .reverse();
    if (command === "queue_counts" && (window as any).isCountsBroken) throw "db_failed";
    const answer = await fake.core.invoke(command, args);
    if (command === "conversation_list" && setup.held?.isUnlisted)
      return answer.filter((c: { title: string }) => c.title !== setup.held!.title);
    if (command === "pending_decide" && args.decision === "approve") window.__ran.push(args.pendingId);
    // Only the side panel adds up the schema tokens of the list.
    if (command === "tool_list" && (window as any).isToolListBroken) {
      const list = toolList(args.conversationId);
      const tools = new Proxy(list.tools, {
        get(all, key) {
          if (key === "filter" || key === "reduce") throw new TypeError("broken");
          return Reflect.get(all, key);
        },
      });
      return { ...list, tools };
    }
    if (command === "tool_list") return toolList(args.conversationId);
    if (command === "sandbox_setup_info")
      return {
        helps: true,
        refusal: null,
        uninstallRefusal: null,
        changes: setup.setupChanges,
        commands: setup.setupInfo?.refusal
          ? null
          : {
              setup: "& 'C:\\Apps\\lite-code.exe' sandbox setup",
              uninstall: "& 'C:\\Apps\\lite-code.exe' sandbox uninstall",
            },
        ...setup.setupInfo,
      };
    if (command === "sandbox_setup") setup.isSandboxOff = false;
    // Grants no page can draw, for as long as the flag stays up: the same list draws once it is down.
    if (command === "grant_list" && (window as any).isGrantListBroken)
      return new Proxy(answer as object[], {
        get(list, key) {
          if ((window as any).isGrantListBroken && (key === "map" || key === "filter")) throw new TypeError("broken");
          return Reflect.get(list, key);
        },
      });
    // The unit fake makes a bare grant; the folder page needs a whole one.
    if (command === "grant_create")
      Object.assign(fake.tools.grants.at(-1)!, { ...setup.grantShape, ...fake.tools.grants.at(-1) });
    if (command === "tool_policy_set") policies[args.toolKey] = args.policy;
    if (command === "thread_tool_set") {
      const rest = (off[args.conversationId] ?? []).filter((key) => key !== args.toolKey);
      off[args.conversationId] = args.enabled ? rest : [...rest, args.toolKey];
    }
    return answer;
  };
  const listen = async (event: string, handler: (e: unknown) => void) => (await ready).core.listen!(event, handler);
  Object.assign(window, {
    __TAURI__: {
      core: {
        invoke,
        Channel: class {
          onmessage() {}
        },
      },
      event: { listen },
    },
  });
}

/** Longer than a screen ignores presses after the request under a button changes. */
export const settle = (page: Page) => page.waitForTimeout(700);

// The real words, so what is shot and tested is what core says.
const CHANGES = [
  ...readFileSync("src-tauri/src/sandbox_setup.rs", "utf8")
    .split("pub const CHANGES")[1]
    .split("\n];")[0]
    .matchAll(/\("((?:[^"\\]|\\.)*)",\s*"((?:[^"\\]|\\.)*)"\s*,?\s*\)/g),
].map(([, what, how]) => [what, how].map((text) => text.replaceAll("\\\\", "\\")));

export async function toolCore(page: Page, setup: ToolSetup = {}) {
  await page.addInitScript(install, { setupChanges: CHANGES, ...setup, grantShape: GRANT });
  await openHome(page);
}

/** What the screens asked core to do, by command. */
export const asked = (page: Page, command: string) =>
  page.evaluate((name) => window.__fake.named(name), command) as Promise<Record<string, any>[]>;

export const write = (id: string, path = "C:\\work\\erp\\note.txt", content = "hello"): [string, string, string] => [
  id,
  "fs_write",
  JSON.stringify({ path, content }),
];
