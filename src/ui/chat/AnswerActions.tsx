/** Under an answer: make it again, and go through the ones there are (FR-CTX-13). */
import type { Branch } from "../../core/chat/history";
import { usePopup, type PickItem } from "./Picker";

export type AgainActions = {
  models: PickItem[];
  /** With the chat's model when `modelId` is left out. */
  onAgain: (questionId: string, modelId?: string) => void;
  onBranch: (questionId: string, side: "previous" | "next") => void;
};
type Props = {
  again: { questionId: string; branch?: Branch };
  canAsk: boolean;
  modelLabel: string;
  /** Asking again means asking the model for the first time. */
  isBrainAnswer?: boolean;
  actions: AgainActions;
};

/** The button on the same side, or the other one at the end of the row. */
export function focusBranch(questionId: string, side: "previous" | "next") {
  const buttons = [...document.querySelectorAll<HTMLButtonElement>(`[data-branch="${CSS.escape(questionId)}"] button`)];
  if (side === "next") buttons.reverse();
  buttons.find((button) => !button.disabled)?.focus();
}

export function AnswerActions({ again, canAsk, modelLabel, isBrainAnswer = false, actions }: Props) {
  const { questionId, branch } = again;
  const { isOpen, setIsOpen, close, box, trigger, onKeyDown } = usePopup();
  if (!canAsk && !branch) return null;
  return (
    <div className="macts">
      {canAsk && (
        <>
          <button
            type="button"
            className={`btn sm ghost${isBrainAnswer ? " askbig" : ""}`}
            onClick={() => actions.onAgain(questionId)}
          >
            {isBrainAnswer ? "ถามโมเดลใหญ่" : "ลองใหม่"}
          </button>
          <div className="cwrap" ref={box} onKeyDown={onKeyDown}>
            <button
              ref={trigger}
              type="button"
              className="btn sm ghost"
              aria-haspopup="menu"
              aria-expanded={isOpen}
              onClick={() => setIsOpen((o) => !o)}
            >
              ลองด้วยโมเดลอื่น
            </button>
            {isOpen && (
              <div className="cpop" role="menu" aria-label="ลองด้วยโมเดลอื่น">
                {actions.models.map((model) => (
                  <button
                    key={model.id}
                    type="button"
                    role="menuitem"
                    className="ag-mi"
                    onClick={() => {
                      close();
                      actions.onAgain(questionId, model.id);
                    }}
                  >
                    <span>
                      <b>{model.label}</b>
                      {model.hint && <small>{model.hint}</small>}
                    </span>
                  </button>
                ))}
              </div>
            )}
          </div>
        </>
      )}
      {branch && (
        <span
          className="r5h-br"
          role="group"
          aria-label={`กิ่งคำตอบ ${branch.index}/${branch.count} · ${modelLabel}`}
          data-branch={questionId}
        >
          <button
            type="button"
            className="btn sm ghost"
            aria-label="กิ่งก่อนหน้า"
            disabled={!branch.previousId}
            onClick={() => actions.onBranch(branch.previousId!, "previous")}
          >
            ‹
          </button>
          <span>
            {branch.index}/{branch.count} · {modelLabel}
          </span>
          <button
            type="button"
            className="btn sm ghost"
            aria-label="กิ่งถัดไป"
            disabled={!branch.nextId}
            onClick={() => actions.onBranch(branch.nextId!, "next")}
          >
            ›
          </button>
        </span>
      )}
    </div>
  );
}
