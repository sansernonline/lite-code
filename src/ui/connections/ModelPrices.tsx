/** What each model of one connection costs, and the user's own price for it (FR-MDL-03). */
import { useRef, useState, type FormEvent } from "react";
import type { ListedModel } from "../../core/providers/connections/place";
import { MAX_PRICE_MICROS, priceOf, type ModelPrice } from "../../core/providers/connections/price";
import type { Connection } from "../../core/providers/connections/types";
import { appLog } from "../app-log";
import { amountText, type MoneySetting } from "../chat/logic/currency";
import { useMoneySetting } from "../settings/money-setting";
import { Dialog } from "./Dialog";
import { parsePrice, priceField, priceText } from "./price-text";

// A provider can list thousands; the search finds the rest.
const MAX_SHOWN = 50;
const NOT_SAVED = "บันทึกราคาไม่สำเร็จ — ลองอีกครั้ง";

type SetPrice = (model: string, price: ModelPrice | null) => Promise<void>;
type RowProps = { connection: Connection; model: ListedModel; money: MoneySetting; onSet: SetPrice };

function PriceForm({ connection, model, money, onSet, onDone }: RowProps & { onDone: () => void }) {
  const { price, source } = priceOf(connection, model.id, model.place);
  const [shown] = useState(() => price && [priceField(price.inMicros, money), priceField(price.outMicros, money)]);
  const [priceIn, setPriceIn] = useState(shown?.[0] ?? "");
  const [priceOut, setPriceOut] = useState(shown?.[1] ?? "");
  const [error, setError] = useState("");
  const unit = `${money.currency === "USD" ? "ดอลลาร์" : "บาท"}ต่อ 1 ล้านโทเค็น`;

  const save = async (next: ModelPrice | null) => {
    try {
      await onSet(model.id, next);
      onDone();
    } catch (failure) {
      appLog.error("model price not saved", { code: String(failure) });
      setError(NOT_SAVED);
    }
  };
  const submit = (event: FormEvent) => {
    event.preventDefault();
    // Saving the provider's own price would stop it from following the provider.
    if (shown?.[0] === priceIn && shown[1] === priceOut) return onDone();
    const inMicros = parsePrice(priceIn, money);
    const outMicros = parsePrice(priceOut, money);
    if (inMicros === null || outMicros === null) {
      const most = amountText(MAX_PRICE_MICROS, money);
      return setError(`ใส่ตัวเลขทั้งสองช่อง ไม่มีจุลภาค ไม่ติดลบ ไม่เกิน ${most} · ใส่ 0 ถ้าฟรี`);
    }
    void save({ inMicros, outMicros });
  };

  return (
    <form className="price-form" onSubmit={submit}>
      <label className="fld">
        <span className="hint">ขาเข้า ({unit})</span>
        <input
          className="inp"
          inputMode="decimal"
          autoFocus
          value={priceIn}
          onChange={(e) => setPriceIn(e.target.value)}
        />
      </label>
      <label className="fld">
        <span className="hint">ขาออก ({unit})</span>
        <input className="inp" inputMode="decimal" value={priceOut} onChange={(e) => setPriceOut(e.target.value)} />
      </label>
      {error && (
        <p className="note warm" role="alert">
          {error}
        </p>
      )}
      <div className="rowactions">
        <button type="submit" className="btn sm pri">
          บันทึกราคา
        </button>
        {source === "user" && (
          <button type="button" className="btn sm" onClick={() => void save(null)}>
            {connection.listedPrices?.has(model.id) ? "กลับไปใช้ราคาจากผู้ให้บริการ" : "ล้างราคา"}
          </button>
        )}
      </div>
    </form>
  );
}

function PriceRow(props: RowProps) {
  const { connection, model, money } = props;
  const [isOpen, setIsOpen] = useState(false);
  const opener = useRef<HTMLButtonElement>(null);
  const known = priceOf(connection, model.id, model.place);
  const close = () => {
    setIsOpen(false);
    opener.current?.focus();
  };
  return (
    <li>
      <div className="price-row">
        <span>
          <span className="mono">{model.id}</span>
          <small>{priceText(known, money)}</small>
        </span>
        {known.source !== "on_device" && (
          <button
            ref={opener}
            type="button"
            className="btn sm"
            aria-expanded={isOpen}
            aria-label={`${known.price ? "แก้ราคา" : "ใส่ราคา"} ${model.id}`}
            onClick={() => setIsOpen(!isOpen)}
          >
            {known.price ? "แก้ราคา" : "ใส่ราคา"}
          </button>
        )}
      </div>
      {isOpen && <PriceForm {...props} onDone={close} />}
    </li>
  );
}

type Props = { connection: Connection; list: readonly ListedModel[]; onSet: SetPrice; onClose: () => void };

export function ModelPrices({ connection, list, onSet, onClose }: Props) {
  const [money] = useMoneySetting();
  const [wanted, setWanted] = useState("");
  const found = list.filter((m) => m.id.toLowerCase().includes(wanted.trim().toLowerCase()));
  const rate =
    money.currency === "THB"
      ? ` · แปลงที่ 1 USD = ${money.fxRate} บาท ตามที่ตั้งไว้ · เก็บเป็นดอลลาร์สหรัฐ ตัวเลขบาทจึงเปลี่ยนตามอัตรานี้`
      : "";
  return (
    <Dialog title={`ราคาโมเดลของ ${connection.name}`} onClose={onClose} isDrawer>
      <div className="fld">
        <p className="hint">
          ราคาต่อ 1 ล้านโทเค็น{rate} · ราคาที่คุณใส่เองใช้แทนราคาจากผู้ให้บริการ · มีผลกับข้อความถัดไป ยอดเก่าไม่เปลี่ยน
        </p>
        <input
          className="inp"
          type="search"
          placeholder="ค้นหาโมเดล…"
          aria-label="ค้นหาโมเดล"
          value={wanted}
          onChange={(e) => setWanted(e.target.value)}
        />
      </div>
      <ul className="price-list">
        {found.slice(0, MAX_SHOWN).map((model) => (
          <PriceRow key={model.id} connection={connection} model={model} money={money} onSet={onSet} />
        ))}
      </ul>
      {found.length === 0 && <p className="hint">ไม่พบโมเดลชื่อนี้</p>}
      {found.length > MAX_SHOWN && (
        <p className="hint">
          แสดง {MAX_SHOWN} จาก {found.length} ตัว — พิมพ์ชื่อเพื่อหาตัวอื่น
        </p>
      )}
    </Dialog>
  );
}
