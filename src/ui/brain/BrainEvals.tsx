/** Mockup round 23, the results of the evaluation sets on the page "Mini Brain" (FR-BRAIN-14, FR-CTX-19). */
import { useMemo, useState } from "react";
import type { BrainConfig } from "../../core/brain/brain";
import { modelChoices } from "../../core/chat/models";
import { loadDataset, type Suite } from "../../core/eval/datasets";
import type { EvalRun } from "../../core/eval/evals";
import { reportOf, tooFewText, unfinishedText } from "../../core/eval/report";
import { estimateOf } from "../../core/eval/run";
import { appChats } from "../chat/live/chat-store";
import { createModelMemory } from "../chat/live/model-choice";
import { Dialog } from "../connections/Dialog";
import { appConnections } from "../connections/connections-store";
import { useLoad } from "../obs/use-load";
import { useMoneySetting } from "../settings/money-setting";
import { PartlyRead } from "../shell/PageState";
import { useStore } from "../store";
import { findModel } from "./brain-found";
import {
  answerText,
  ASSUMED,
  costText,
  EVAL_TEXT,
  failedText,
  HOW_SCORED,
  isBrainPicking,
  KEEPS_SWITCHES,
  lookedText,
  NO_CAP,
  noBrainText,
  offFunctionsText,
  pickedText,
  PICKING,
  resultText,
  scoreText,
  sideText,
  spentText,
  TOO_LONG,
} from "./eval-text";

function useChoices() {
  const { items, models } = useStore(appConnections().store);
  return useMemo(() => {
    const lists = Object.entries(models).map(([id, m]) => [id, m.status === "ready" ? m.list : []]);
    return modelChoices(items, Object.fromEntries(lists));
  }, [items, models]);
}

const LOOKED: Record<Suite, (count: number, all: number) => string> = { brain: lookedText, context: pickedText };

interface SuitedProps {
  suite: Suite;
  /** Why it may not start. */
  blocked?: string | null;
  /** What is selected holds what Mini Brain adds back. */
  isPicking?: boolean;
}

/** What will be sent and what it costs, before anything is. */
function StartDialog({ suite, blocked = null, isPicking = false, onClose }: SuitedProps & { onClose: () => void }) {
  const choices = useChoices();
  const [money] = useMoneySetting();
  const [picked, setPicked] = useState(() => createModelMemory(localStorage).last()?.id);
  const choice = choices.find((c) => c.id === picked) ?? choices[0];
  const { what, ways } = EVAL_TEXT[suite];
  const plan = useLoad(async () => {
    const dataset = await loadDataset(suite);
    const { route } = choice ?? {};
    return { dataset, route, ...(route && estimateOf({ suite, dataset, route, isBrainPicking: isPicking })) };
  }, choice?.id ?? "");
  const { dataset, route, requestCount, costUsdMicros, isTooLong } = plan.data ?? {};
  // A figure of the model picked before must not be agreed to.
  const isReady = !!route && route === choice?.route;
  const start = () => {
    appChats().evals.start({ suite, dataset: dataset!, route: route!, isBrainPicking: isPicking });
    onClose();
  };

  return (
    <Dialog title={`รัน${what}?`} onClose={onClose}>
      {dataset && (
        <p>
          ถาม {dataset.cases.length} ข้อ ข้อละสองแบบ รวม {requestCount ?? dataset.cases.length * 2} ครั้ง — {ways}
        </p>
      )}
      <div className="fld">
        <label htmlFor="eval-model">โมเดลที่ใช้ตอบทั้งสองแบบ</label>
        <select
          id="eval-model"
          className="inp"
          autoFocus
          value={choice?.id}
          onChange={(e) => setPicked(e.target.value)}
        >
          {choices.map((c) => (
            <option key={c.id} value={c.id}>
              {c.label} · {c.placeLabel}
            </option>
          ))}
        </select>
      </div>
      {!choice && <p role="alert">ยังไม่มีโมเดลให้ใช้ — เพิ่มที่หน้า “การเชื่อมต่อ (API key)” ก่อน</p>}
      {choice && !isReady && <p aria-busy="true">กำลังคำนวณค่าใช้จ่าย…</p>}
      {isReady && <p role="status">{isTooLong ? TOO_LONG : <b>{costText(costUsdMicros!, money)}</b>}</p>}
      {isReady && !isTooLong && <p className="hint">{ASSUMED}</p>}
      {blocked && (
        <p className="note warm" role="alert">
          {blocked}
        </p>
      )}
      {isPicking && <p className="hint">{PICKING}</p>}
      {(suite === "brain" || isPicking) && <p className="hint">{KEEPS_SWITCHES}</p>}
      <p className="hint">{NO_CAP}</p>
      <div className="batch-actions">
        <button type="button" className="btn" onClick={onClose}>
          ยกเลิก
        </button>
        <button type="button" className="btn pri" disabled={!isReady || isTooLong || !!blocked} onClick={start}>
          เริ่มประเมิน
        </button>
      </div>
    </Dialog>
  );
}

function Details({ run, onClose }: { run: EvalRun; onClose: () => void }) {
  const { data } = useLoad(() => loadDataset(run.suite), run.suite);
  const { base, tested } = EVAL_TEXT[run.suite];
  // A question may read otherwise in another version of the set.
  const asked = data?.version === run.datasetVersion ? data.cases : [];
  const questions = new Map(asked.map((c) => [c.id, c.question]));
  return (
    <Dialog title={`ผลประเมินรายข้อ (${run.cases.length} จาก ${run.caseCount})`} onClose={onClose} isDrawer>
      <div className="tbl-scroll" role="region" aria-label="ผลประเมินรายข้อ" tabIndex={0}>
        <table>
          <thead>
            <tr>
              <th>ข้อ</th>
              <th>คำถาม</th>
              <th>{tested}</th>
              <th>{base}</th>
            </tr>
          </thead>
          <tbody>
            {run.cases.map((c, i) => (
              <tr key={c.caseId}>
                <td>{i + 1}</td>
                <td>{questions.get(c.caseId) ?? c.caseId}</td>
                <td>{answerText(c.tested)}</td>
                <td>{answerText(c.base)}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
      <p className="hint">{HOW_SCORED}</p>
    </Dialog>
  );
}

function Result({ run }: { run: EvalRun }) {
  const [money] = useMoneySetting();
  const { suite, caseCount, modelLabel, routeLabel, datasetVersion } = run;
  const { base, tested } = EVAL_TEXT[suite];
  const report = reportOf(run);
  const cards = [
    { label: "ชุดคำถาม", value: `${caseCount} ข้อ`, hint: `${datasetVersion} · ${modelLabel} · ${routeLabel}` },
    { label: `คะแนน${tested}`, value: scoreText(report.tested.score), hint: sideText(report.tested, money) },
    { label: `คะแนน${base}`, value: scoreText(report.base.score), hint: sideText(report.base, money) },
  ];
  return (
    <>
      {run.finishedAt === null && <p className="note warm">{unfinishedText(run)}</p>}
      <div className="grid g3">
        {cards.map((card) => (
          <div key={card.label} className="card">
            <p className="hint">{card.label}</p>
            <p className="stat">{card.value}</p>
            <p className="hint">{card.hint}</p>
          </div>
        ))}
      </div>
      <p>{resultText(suite, report)}</p>
      {!report.isEnough && <p className="note">{tooFewText(run, report.scoredCount)}</p>}
      {report.failedCount > 0 && <p className="note warm">{failedText(report.failedCount)}</p>}
      {report.scoredCount > 0 && <p className="hint">{LOOKED[suite](report.brainCount, report.scoredCount)}</p>}
      <p className="hint">{spentText(report.spent, money)}</p>
    </>
  );
}

function Suited({ suite, blocked, isPicking }: SuitedProps) {
  const { evals } = appChats();
  const { running, notices } = useStore(evals.store);
  const isRunning = running?.suite === suite;
  const latest = useLoad(() => evals.latest(suite), `${suite} ${isRunning}`);
  const [opened, setOpened] = useState<"start" | "details" | null>(null);
  const { what, sub } = EVAL_TEXT[suite];
  const title = `ผล${what}`;
  const close = () => setOpened(null);
  return (
    <section aria-label={title} className="evals">
      <p className="sect">{title}</p>
      <p className="hint">{sub}</p>
      {latest.isFailed && <PartlyRead what={title} onRetry={latest.reload} />}
      {notices[suite] && (
        <p className="note warm" role="alert">
          {notices[suite]}
        </p>
      )}
      {isRunning ? (
        <div className="note" role="status">
          กำลังประเมิน ทำแล้ว {running.count} จาก {running.total} ข้อ{" "}
          <button type="button" className="btn sm" disabled={running.isStopping} onClick={() => void evals.stop()}>
            {running.isStopping ? "กำลังหยุด…" : "หยุด"}
          </button>
        </div>
      ) : (
        latest.data && <Result run={latest.data} />
      )}
      {latest.data === null && !isRunning && <p>ยังไม่เคยรันชุดนี้</p>}
      <div className="row">
        <button type="button" className="btn sm" disabled={!!running} onClick={() => setOpened("start")}>
          {latest.data ? "รันประเมินใหม่" : "รันประเมิน"}
        </button>
        {latest.data && !isRunning && (
          <button type="button" className="btn sm" onClick={() => setOpened("details")}>
            ดูรายข้อ
          </button>
        )}
      </div>
      <p className="hint">{HOW_SCORED}</p>
      {opened === "start" && <StartDialog suite={suite} blocked={blocked} isPicking={isPicking} onClose={close} />}
      {opened === "details" && latest.data && <Details run={latest.data} onClose={close} />}
    </section>
  );
}

export function BrainEvals({ config, isKeyUnreadable }: { config: BrainConfig; isKeyUnreadable: boolean }) {
  const found = findModel(config, useStore(appConnections().store));
  return (
    <>
      <Suited suite="brain" blocked={offFunctionsText(config.functions) ?? noBrainText(found, isKeyUnreadable)} />
      <Suited suite="context" isPicking={isBrainPicking(config)} />
    </>
  );
}
