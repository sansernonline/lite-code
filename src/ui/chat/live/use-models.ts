import { useEffect, useMemo, useState } from "react";
import type { StoredMessage } from "../../../core/chat/history";
import { modelChoices, type ModelChoice } from "../../../core/chat/models";
import { switchRefusal } from "../../../core/context/switch/refusal";
import { appConnections, type Models } from "../../connections/connections-store";
import { useStore } from "../../store";
import {
  activeModel,
  checkingPicks,
  chooseModel,
  chooserOf,
  createModelMemory,
  isWrittenHere,
  lastOfModel,
  missingNote,
  summarizerOf,
} from "./model-choice";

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

  const answered = lastOfModel(rows ?? []);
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
  const summarizer = summarizerOf(rows ?? [], choices) ?? choice;
  const route = choice?.route;
  useEffect(() => activeModel.set({ connectionId, route, summarizer }), [connectionId, route, summarizer]);

  const found = (modelId: string | undefined) => choices.find((c) => c.id === modelId);
  const chatKey = chatId ?? "new";
  const checking = useStore(checkingPicks).byChat[chatKey];
  const setChecking = (id: string | undefined) =>
    checkingPicks.set((s) => ({ byChat: { ...s.byChat, [chatKey]: id } }));
  /** Resolves to why the chat stays on the model it has; `null` when the pick holds, `undefined` when it was overtaken. */
  const pick = async (modelId: string) => {
    const model = found(modelId);
    if (!model) return undefined;
    if (answered && model.id !== choice?.id) {
      const isSameName = model.route.modelLabel === choice?.route.modelLabel;
      const side = ({ label, route }: ModelChoice) => ({
        name: isSameName ? label : route.modelLabel,
        connection: route.connection,
      });
      setChecking(modelId);
      const refusal = await switchRefusal(choice && side(choice), side(model), connections.recheck);
      // Another one was picked while this one was being asked about.
      if (checkingPicks.get().byChat[chatKey] !== modelId) return undefined;
      if (refusal) {
        setChecking(undefined);
        return refusal;
      }
    }
    setChecking(undefined);
    memory.remember(chatId, model, "user");
    setPickCount((n) => n + 1);
    return null;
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
    /** The name of the model a pick is waiting for. */
    checking: found(checking)?.route.modelLabel,
    remember,
    searching: having("loading"),
    failed: having("failed"),
    reload: connections.load,
    discover: connections.discover,
  };
}
