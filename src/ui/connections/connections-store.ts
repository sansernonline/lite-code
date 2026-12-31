/** The connections of the app and the models each one lists (FR-CONN-01, 03, 12). */
import { bundledPresets } from "../../core/providers/connections/bundled";
import { addConnection, createConnectionStore } from "../../core/providers/connections/connection";
import type { AddInput, AddResult } from "../../core/providers/connections/connection";
import { discoverModels } from "../../core/providers/connections/discovery";
import { testConnection } from "../../core/providers/connections/status";
import { storedConnection, type ConnectionSummary } from "../../core/providers/connections/stored";
import { tauriClient, type TauriCore } from "../../core/providers/connections/tauri-client";
import { askPlaces, type ListedModel } from "../../core/providers/connections/place";
import type { ModelPrice } from "../../core/providers/connections/price";
import type { Connection } from "../../core/providers/connections/types";
import type { Invoke } from "../../core/secrets";
import { appLog } from "../app-log";
import { liveCore } from "../app-source";
import { createStore } from "../store";

export type Models = { status: "loading" | "failed" } | { status: "ready"; list: ListedModel[] };
export interface ConnectionsState {
  load: "loading" | "ready" | "failed";
  items: Connection[];
  models: Record<string, Models>;
  isAdding: boolean;
  testingId: string | null;
}

const ADD_FAILED = "เพิ่มการเชื่อมต่อไม่สำเร็จ จึงยังไม่ได้บันทึกอะไร — ลองอีกครั้ง ถ้ายังไม่ได้ ให้ปิดแล้วเปิดแอปใหม่";
const KEY_FAILED = "เก็บกุญแจไม่สำเร็จ จึงยังไม่ได้บันทึกอะไร — ตรวจว่าคัดลอกกุญแจมาถูกและไม่ยาวเกินไป แล้วลองใหม่";

export function createConnections(core: TauriCore) {
  const store = createStore<ConnectionsState>({
    load: "loading",
    items: [],
    models: {},
    isAdding: false,
    testingId: null,
  });
  const client = tauriClient(core);
  const byId = (id: string) => store.get().items.find((c) => c.id === id);
  const setModels = (id: string, models: Models) => store.set((s) => ({ models: { ...s.models, [id]: models } }));

  async function discover(id: string) {
    const connection = byId(id);
    if (!connection) return;
    setModels(id, { status: "loading" });
    try {
      const ids = await discoverModels(connection, client);
      connection.discoveredModelCount = ids.length;
      const places = await askPlaces(core.invoke, connection, ids, appLog);
      setModels(id, { status: "ready", list: ids.map((model, i) => ({ id: model, place: places[i] })) });
    } catch (error) {
      appLog.warn("model discovery failed", { name: connection.name, cause: String(error) });
      setModels(id, { status: "failed" });
    }
  }

  async function load() {
    store.set({ load: "loading" });
    try {
      const summaries = (await core.invoke("connection_list", {})) as ConnectionSummary[];
      const presets = bundledPresets();
      store.set({ load: "ready", items: summaries.map((s) => storedConnection(s, presets)), models: {} });
    } catch (error) {
      appLog.error("connections not read", { code: String(error) });
      return store.set({ load: "failed" });
    }
    await Promise.all(store.get().items.map((c) => discover(c.id)));
  }

  let adding: AbortController | undefined;

  /** `null` when a test is already running, so a double press adds one. */
  async function add(input: AddInput): Promise<AddResult | null> {
    if (store.get().isAdding) return null;
    store.set({ isAdding: true });
    adding = new AbortController();
    let failedCommand = "";
    const invoke: Invoke = (command, args) =>
      core.invoke(command, args).catch((error) => {
        failedCommand = command;
        throw error;
      });
    try {
      const existing = createConnectionStore();
      store.get().items.forEach(existing.add);
      const deps = { invoke, client, log: appLog, signal: adding.signal };
      const result = await addConnection(existing, input, deps);
      if (!result.ok) return result;
      store.set((s) => ({ items: [...s.items, result.connection] }));
      void discover(result.connection.id);
      return result;
    } catch (error) {
      appLog.error("connection not added", { code: String(error) });
      const message = failedCommand === "connection_set_secret" ? KEY_FAILED : ADD_FAILED;
      return { ok: false, status: "invalid", message };
    } finally {
      store.set({ isAdding: false });
    }
  }

  /** Nothing of the connection being tested is kept, its key included. */
  const cancelAdd = () => adding?.abort();

  /** A connection's status changed outside this store. */
  const refresh = () => store.set((s) => ({ items: [...s.items] }));

  /** Only the status: the models stay as they are listed. */
  async function recheck(connection: Connection) {
    const { status, detail } = await testConnection(connection, { client });
    connection.status = status;
    refresh();
    return { status, detail };
  }

  async function retest(id: string) {
    const connection = byId(id)!;
    store.set({ testingId: id });
    try {
      const { status, detail } = await recheck(connection);
      const isOk = status === "ready" || status === "quota_low";
      if (isOk) await core.invoke("connection_confirm", { connectionId: id, status });
      if (isOk) void discover(id);
      return { isOk, message: isOk ? `${connection.name} ต่อได้` : `${connection.name}: ${detail}` };
    } catch (error) {
      appLog.error("connection not tested", { code: String(error) });
      return { isOk: false, message: "ทดสอบไม่สำเร็จ — ลองอีกครั้ง" };
    } finally {
      store.set({ testingId: null });
    }
  }

  /** `null` goes back to the provider's price. Rejects when the core could not keep it. */
  async function setPrice(id: string, model: string, price: ModelPrice | null) {
    await core.invoke("model_price_set", { connectionId: id, model, price });
    const connection = byId(id);
    if (!connection) return;
    const prices = new Map(connection.userPrices);
    if (price) prices.set(model, price);
    else prices.delete(model);
    connection.userPrices = prices;
    refresh();
  }

  /** Rejects when the core could not remove it. */
  async function remove(id: string) {
    await core.invoke("connection_remove", { connectionId: id });
    store.set((s) => ({ items: s.items.filter((c) => c.id !== id) }));
  }

  return { store, load, add, cancelAdd, discover, recheck, refresh, retest, setPrice, remove };
}

let app: ReturnType<typeof createConnections> | undefined;
/** Only for the app (`liveCore()` not null). */
export const appConnections = () => (app ??= createConnections(liveCore()!));
