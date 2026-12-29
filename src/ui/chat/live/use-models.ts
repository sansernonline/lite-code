import { useEffect, useMemo, useState } from "react";
import type { StoredMessage } from "../../../core/chat/history";
import { modelChoices } from "../../../core/chat/models";
import { appConnections, type Models } from "../../connections/connections-store";
import { useStore } from "../../store";
import { activeModel, chooseModel, chooserOf, createModelMemory, isWrittenHere, missingNote } from "./model-choice";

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
  const known = {
    own,
    picked,
    lastLabel: answered?.modelLabel ?? undefined,
    isLastLocal: isWrittenHere(answered?.usage?.costUsdMicros),
  };
  const { choice, missing } = chooseModel(choices, known);
  const chosenBy = chooserOf(known, !chatId);
  const connectionId = choice?.route.connection.id ?? (own ?? picked)?.id.split("\n")[0];
  useEffect(() => activeModel.set({ connectionId }), [connectionId]);

  const found = (modelId: string | undefined) => choices.find((c) => c.id === modelId);
  const pick = (modelId: string) => {
    const model = found(modelId);
    if (!model) return;
    memory.remember(chatId, model, "user");
    setPickCount((n) => n + 1);
  };
  /** At each send, for the chat it goes to; `chatId` is still `null` on the first one of a new chat. */
  const remember = (id: string | null) => {
    const model = found(choice?.id);
    if (!id || !model) return;
    memory.sent(id, model, chosenBy);
    if (!chatId) memory.used();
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
    chosenBy,
    pick,
    remember,
    searching: having("loading"),
    failed: having("failed"),
    reload: connections.load,
    discover: connections.discover,
  };
}
