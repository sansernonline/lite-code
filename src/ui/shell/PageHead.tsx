import { useEffect, useRef, type KeyboardEvent, type ReactNode } from "react";
import { PAGE_CODES, pageLabel, tabsLabel, tabsOf } from "./logic/nav";
import { uiMode } from "../settings/ui-mode";
import { useStore } from "../store";

type Props = {
  page: string;
  sub: string;
  onGo: (id: string) => void;
  /** Buttons at the right of the title. */
  children?: ReactNode;
};

/** The tab that was just chosen: its page draws a new head, which takes the focus back. */
let chosenTab = "";

export function PageHead({ page, sub, onGo, children }: Props) {
  const tabs = tabsOf(page);
  const code = useStore(uiMode).mode === "expert" ? PAGE_CODES[page] : undefined;
  const selected = useRef<HTMLButtonElement>(null);
  useEffect(() => {
    if (chosenTab === page) selected.current?.focus();
    chosenTab = "";
  }, [page]);
  const choose = (id: string) => {
    if (id === page) return;
    chosenTab = id;
    onGo(id);
  };
  const onArrow = (event: KeyboardEvent) => {
    const step = { ArrowLeft: -1, ArrowRight: 1 }[event.key];
    if (!step) return;
    event.preventDefault();
    choose(tabs[(tabs.indexOf(page) + step + tabs.length) % tabs.length]);
  };
  return (
    <div className="pghead">
      <div className="pgrow">
        <div>
          <h2 className="pgtitle">{pageLabel(page)}</h2>
          <p className="crumb">
            {sub}
            {code && (
              <>
                {" "}
                <span className="fr">{code}</span>
              </>
            )}
          </p>
        </div>
        {children && <div className="acts">{children}</div>}
      </div>
      {tabs.length > 0 && (
        <div className="tabs" role="tablist" aria-label={tabsLabel(page)} onKeyDown={onArrow}>
          {tabs.map((id) => (
            <button
              key={id}
              ref={id === page ? selected : undefined}
              type="button"
              role="tab"
              aria-selected={id === page}
              tabIndex={id === page ? 0 : -1}
              onClick={() => choose(id)}
            >
              {pageLabel(id)}
            </button>
          ))}
        </div>
      )}
    </div>
  );
}
