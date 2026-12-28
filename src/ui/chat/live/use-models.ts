import { useEffect, useMemo, useState } from "react";
import type { StoredMessage } from "../../../core/chat/history";
import { modelChoices } from "../../../core/chat/models";
import { appConnections, type Models } from "../../connections/connections-store";
import { useStore } from "../../store";
import { activeModel, chooseModel, createModelMemory, isWrittenHere, missingNote } from "./model-choice";

/** The models of every connection and the one this chat goes to, remembered across starts. */
export function useModels(chatId: string | null, rows: readonly StoredMessage[] | undefined) {
  const connections = appConnections();
  const state = useStore(connections.store);
  const choices = useMemo(() => {
    const lists = Object.entries(state.models).map(([id, m]) => [id, m.status === "ready" ? m.list : []]);
    return modelChoices(state.items, Object.fromEntries(lists));
  }, [state.items, state.models]);
  const memory = useMemo(() => createModelMemory(localStorage), []);
  const [, setPickCount] = useState(0);

  const answered = [...(rows ?? [])].reverse().find((m) => m.role === "assistant" && m.modelLabel);
  const own = chatId ? memory.of(chatId) : undefined;
  const picked = memory.last();
  const hasLocalConnection = state.items.some((c) => c.dataRoute === "on_device");
  const known = {
    own,
    picked,
    lastLabel: answered?.modelLabel ?? undefined,
    isLastLocal: isWrittenHere(answered?.usage?.costUsdMicros, hasLocalConnection),
  };
  const { choice, missing } = chooseModel(choices, known);
  const connectionId = choice?.route.connection.id ?? (own ?? picked)?.id.split("\n")[0];
  useEffect(() => activeModel.set({ connectionId }), [connectionId]);

  const remember = (id: string | null, modelId = choice?.id) => {
    const model = choices.find((c) => c.id === modelId);
    if (!model) return;
    memory.remember(id, model);
    setPickCount((n) => n + 1);
  };
  const having = (status: Models["status"]) => state.items.filter((c) => state.models[c.id]?.status === status);
  return {
    load: state.load,
    hasConnections: state.items.length > 0,
    choices,
    choice,
    missing,
    missingNote: missing && missingNote(choices, known, missing),
    pick: (modelId: string) => remember(chatId, modelId),
    remember,
    searching: having("loading"),
    failed: having("failed"),
    reload: connections.load,
    discover: connections.discover,
  };
}
