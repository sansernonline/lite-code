import { useRef, useState } from "react";
import { modelRoute, type ListedModel } from "../../core/providers/connections/place";
import { connectionRow } from "../../core/providers/connections/view";
import type { Connection, ConnectionStatus } from "../../core/providers/connections/types";
import type { ConnectionsState } from "./connections-store";

const DIALECT_LABEL = { anthropic: "Anthropic", google: "Google", openai_compat: "เข้ากันได้กับ OpenAI" };
const CHIP: Record<ConnectionStatus, { tone: string; mark: string }> = {
  ready: { tone: "g", mark: "✓" },
  quota_low: { tone: "w", mark: "!" },
  bad_credentials: { tone: "r", mark: "✕" },
  unreachable: { tone: "r", mark: "✕" },
};

// The mockup shows the address without the usual scheme; a plain http to another machine stays visible.
const USUAL_SCHEME = /^https:\/\/|^http:\/\/(?=(?:localhost|127\.0\.0\.1)(?:[:/]|$))/;

type Props = {
  state: ConnectionsState;
  onTest: (id: string) => void;
  onRemove: (connection: Connection) => void;
  onDiscover: (id: string) => void;
  onPrices: (id: string, list: ListedModel[]) => void;
};

type CountProps = Pick<Props, "state" | "onDiscover" | "onPrices"> & { connection: Connection };

function ModelCount({ state, connection, onDiscover, onPrices }: CountProps) {
  const { id, name } = connection;
  const models = state.models[id];
  /** The button stays while the list is read again, or the focus would have nowhere to go back to. */
  const known = useRef<ListedModel[]>([]);
  if (models?.status === "ready") known.current = models.list;
  if (models?.status !== "failed") {
    // A model on this machine is free, so there is nothing to look up or set.
    const hasPrices = known.current.some((m) => modelRoute(connection, m.place) !== "on_device");
    const isReady = models?.status === "ready";
    return (
      <span className="rowactions">
        {isReady ? `${known.current.length} ตัว` : <span className="hint">กำลังค้นหา…</span>}
        {hasPrices && (
          <button
            type="button"
            className="btn sm"
            aria-label={`ราคาโมเดลของ ${name}`}
            onClick={() => onPrices(id, known.current)}
          >
            ราคา
          </button>
        )}
      </span>
    );
  }
  return (
    <>
      ค้นหาไม่สำเร็จ{" "}
      <button type="button" className="btn sm" onClick={() => onDiscover(id)}>
        ลองอีกครั้ง
      </button>
    </>
  );
}

export function ConnectionTable({ state, onTest, onRemove, onDiscover, onPrices }: Props) {
  const [managedId, setManagedId] = useState<string | null>(null);
  return (
    <div className="tbl-scroll" role="region" aria-label="รายการเชื่อมต่อ" tabIndex={0}>
      <table>
        <thead>
          <tr>
            {["ชื่อ", "ปลายทาง", "กุญแจ", "โมเดล", "สถานะ", ""].map((head) => (
              <th key={head}>{head}</th>
            ))}
          </tr>
        </thead>
        <tbody>
          {state.items.map((connection) => {
            const models = state.models[connection.id];
            const row = connectionRow(connection, models?.status === "ready" ? models.list : []);
            const chip = CHIP[connection.status];
            const isManaged = managedId === connection.id;
            return (
              <tr key={connection.id}>
                <td>
                  {row.name}
                  <small className="mono">{DIALECT_LABEL[row.dialect]}</small>
                </td>
                <td>
                  {row.endpoint.replace(USUAL_SCHEME, "")}
                  <small>{row.dataPathLabel}</small>
                </td>
                <td className="nowrap">{row.keyHint ?? "ไม่ได้ใส่"}</td>
                <td>
                  <ModelCount state={state} connection={connection} onDiscover={onDiscover} onPrices={onPrices} />
                </td>
                <td>
                  <span className={`chip ${chip.tone}`}>
                    <span aria-hidden="true">{chip.mark}&nbsp;</span>
                    {row.statusLabel}
                  </span>
                </td>
                <td>
                  <div className="rowactions">
                    <button
                      type="button"
                      className="btn sm ghost"
                      aria-expanded={isManaged}
                      aria-label={`จัดการ ${row.name}`}
                      onClick={() => setManagedId(isManaged ? null : connection.id)}
                    >
                      จัดการ
                    </button>
                    {isManaged && (
                      <>
                        <button
                          type="button"
                          className="btn sm"
                          aria-label={`ทดสอบ ${row.name}`}
                          disabled={state.testingId === connection.id}
                          onClick={() => onTest(connection.id)}
                        >
                          ทดสอบ
                        </button>
                        <button
                          type="button"
                          className="btn sm danger"
                          aria-label={`เอาออก ${row.name}`}
                          onClick={() => onRemove(connection)}
                        >
                          เอาออก
                        </button>
                      </>
                    )}
                  </div>
                </td>
              </tr>
            );
          })}
        </tbody>
      </table>
    </div>
  );
}
