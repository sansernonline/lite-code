export type MeterModel = { name: string; contextTokens: number; inputUsdMicrosPerM: number };
type Ledger = { sentTokens: number; entriesTotal: number };
type MeterInput = {
  draft: string;
  usedTokens: number;
  model: MeterModel;
  ledger?: Ledger;
  warn?: (message: string) => void;
};

export const CONTEXT_MAY_BE_OFF =
  "ตัวเลขบริบทอาจคลาดเคลื่อน — ระบบจะใช้ตัวนับของผู้ให้บริการเมื่อมี และทำเครื่องหมายว่าเป็นค่าประมาณ";
const CHARS_PER_TOKEN = 4;

// Rough count before send; the provider's own counter replaces it once it reports.
export function sendMeter({ draft, usedTokens, model, ledger, warn }: MeterInput) {
  const tokens = Math.ceil(draft.length / CHARS_PER_TOKEN);
  const isMismatch = ledger !== undefined && ledger.sentTokens !== ledger.entriesTotal;
  if (isMismatch) warn?.(CONTEXT_MAY_BE_OFF);
  return {
    tokens,
    contextPct: ((usedTokens + tokens) / model.contextTokens) * 100,
    costUsdMicros: Math.round(((usedTokens + tokens) * model.inputUsdMicrosPerM) / 1_000_000),
    isEstimate: true,
    isMismatch,
    warning: isMismatch ? CONTEXT_MAY_BE_OFF : undefined,
    canSend: true,
  };
}
