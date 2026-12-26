/** Rules nobody can change, each with a lock. */
import { Icon } from "../shell/icons";

export const LockList = ({ items }: { items: string[][] }) => (
  <ul className="r14-lst locked">
    {items.map(([name, why]) => (
      <li key={name}>
        <span className="ic">
          <Icon name="lock" />
        </span>
        <div>
          <b className="mono">{name}</b>
          <small>{why}</small>
        </div>
        <span className="chip r">ล็อก</span>
      </li>
    ))}
  </ul>
);
