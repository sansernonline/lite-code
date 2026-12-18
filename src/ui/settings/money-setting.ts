import { useState } from "react";
import { DEFAULT_FX_RATE, parseFxRate, type Currency, type MoneySetting } from "../chat/logic/currency";

const CURRENCY_KEY = "ui.currency";
const FX_RATE_KEY = "ui.fxRate";

// Stored text is outside input: anything unreadable falls back to the default (THB, 36).
function loadMoney(): MoneySetting {
  const currency: Currency = localStorage.getItem(CURRENCY_KEY) === "USD" ? "USD" : "THB";
  const fxRate = parseFxRate(localStorage.getItem(FX_RATE_KEY) ?? "") ?? DEFAULT_FX_RATE;
  return { currency, fxRate };
}

export function useMoneySetting(): [MoneySetting, (next: MoneySetting) => void] {
  const [money, setMoney] = useState(loadMoney);
  const save = (next: MoneySetting) => {
    localStorage.setItem(CURRENCY_KEY, next.currency);
    localStorage.setItem(FX_RATE_KEY, String(next.fxRate));
    setMoney(next);
  };
  return [money, save];
}
