export type SectionId = "overview" | "projects";
export type SectionState = Record<SectionId, boolean>;
export type ChatRef = { id: string; title: string; pinned: boolean };

export const defaultSections = (): SectionState => ({ overview: false, projects: true });

export const toggleSection = (state: SectionState, id: SectionId): SectionState => ({
  ...state,
  [id]: !state[id],
});

export const splitPinned = (chats: ChatRef[]): { pinned: ChatRef[]; rest: ChatRef[] } => ({
  pinned: chats.filter((c) => c.pinned),
  rest: chats.filter((c) => !c.pinned),
});
