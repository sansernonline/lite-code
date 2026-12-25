import { connectionRow } from "../../core/providers/connections/view";
import type { Connection } from "../../core/providers/connections/types";
import type { ConnectionsState } from "./connections-store";

const DIALECT_LABEL = { anthropic: "Anthropic", google: "Google", openai_compat: "เข้ากันได้กับ OpenAI" };

type Props = {
  state: ConnectionsState;
  onTest: (id: string) => void;
  onRemove: (connection: Connection) => void;
  onDiscover: (id: string) => void;
};

function ModelCount({ state, id, onDiscover }: Pick<Props, "state" | "onDiscover"> & { id: string }) {
  const models = state.models[id];
  if (models?.status === "ready") return <>{models.ids.length} ตัว</>;
  if (models?.status !== "failed") return <span className="hint">กำลังค้นหา…</span>;
  return (
    <>
      ค้นหาไม่สำเร็จ{" "}
      <button type="button" className="btn sm" onClick={() => onDiscover(id)}>
        ลองอีกครั้ง
      </button>
    </>
  );
}

export function ConnectionTable({ state, onTest, onRemove, onDiscover }: Props) {
  return (
    <div className="tbl-scroll" role="region" aria-label="รายการเชื่อมต่อ" tabIndex={0}>
      <table>
        <thead>
          <tr>
            {["ชื่อ", "ภาษา API", "ปลายทาง", "กุญแจ", "โมเดล", "สถานะ", ""].map((head) => (
              <th key={head}>{head}</th>
            ))}
          </tr>
        </thead>
        <tbody>
          {state.items.map((connection) => {
            const row = connectionRow(connection);
            return (
              <tr key={connection.id}>
                <td>{row.name}</td>
                <td>{DIALECT_LABEL[row.dialect]}</td>
                <td>
                  <span className="mono">{row.endpoint}</span>
                  <p className="hint">{row.dataPathLabel}</p>
                </td>
                <td>{row.keyHint ?? "ไม่ได้ใส่"}</td>
                <td>
                  <ModelCount state={state} id={connection.id} onDiscover={onDiscover} />
                </td>
                <td>{row.statusLabel}</td>
                <td>
                  <button
                    type="button"
                    className="btn sm"
                    aria-label={`ทดสอบ ${row.name}`}
                    disabled={state.testingId === connection.id}
                    onClick={() => onTest(connection.id)}
                  >
                    ทดสอบ
                  </button>{" "}
                  <button
                    type="button"
                    className="btn sm danger"
                    aria-label={`เอาออก ${row.name}`}
                    onClick={() => onRemove(connection)}
                  >
                    เอาออก
                  </button>
                </td>
              </tr>
            );
          })}
        </tbody>
      </table>
    </div>
  );
}
