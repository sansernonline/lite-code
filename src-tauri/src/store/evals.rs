//! Runs of the evaluation sets (FR-BRAIN-14, FR-CTX-19), and the database in memory their questions live in.
use super::raw_log::new_id;
use super::usage::is_bounded;
use super::{
    key, migrations, now_ms, Category, NewMemory, Result, Store, StoreError, Tier, IMPORTED,
};
use rusqlite::types::Value as Sql;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::path::Path;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewEvalRun {
    pub suite: String,
    pub dataset_version: String,
    pub case_count: i64,
    pub route_label: String,
    pub model_label: String,
}

/// One side of a case. `score` is `None` when the question failed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EvalAnswer {
    pub score: Option<f64>,
    pub error_code: Option<String>,
    pub tokens_in: i64,
    pub tokens_out: i64,
    pub cost_usd_micros: Option<i64>,
    pub total_ms: i64,
    pub is_brain_used: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EvalCase {
    pub case_id: String,
    pub base: EvalAnswer,
    pub tested: EvalAnswer,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EvalRun {
    pub id: String,
    pub suite: String,
    pub dataset_version: String,
    pub case_count: i64,
    pub route_label: String,
    pub model_label: String,
    pub started_at: i64,
    /// `None`: it did not get to the last question.
    pub finished_at: Option<i64>,
    /// In the order they were asked.
    pub cases: Vec<EvalCase>,
}

/// A question of a set, with what the chat before it said and what is remembered.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TrialQuestion {
    pub memory: Vec<String>,
    /// Questions and their answers, oldest first.
    pub before: Vec<(String, String)>,
    pub text: String,
}

fn text_json(text: &str) -> String {
    json!([{ "type": "text", "text": text }]).to_string()
}

fn check_texts(texts: &[&str]) -> Result<()> {
    let is_sound = texts.iter().all(|t| is_bounded(&Sql::Text((*t).into())));
    is_sound.then_some(()).ok_or(StoreError::InvalidRecord)
}

impl Store {
    pub fn begin_eval(&self, run: &NewEvalRun) -> Result<String> {
        check_texts(&[&run.dataset_version, &run.route_label, &run.model_label])?;
        let id = new_id();
        self.conn.execute(
            "INSERT INTO eval_runs (id, suite, dataset_version, case_count, route_label, model_label, \
             started_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                id,
                run.suite,
                run.dataset_version,
                run.case_count,
                run.route_label,
                run.model_label,
                now_ms()
            ],
        )?;
        Ok(id)
    }

    /// Both sides or neither.
    pub fn save_eval_case(&self, run_id: &str, case: &EvalCase) -> Result<()> {
        let codes = [&case.base, &case.tested].map(|a| a.error_code.as_deref().unwrap_or(""));
        check_texts(&[&case.case_id, codes[0], codes[1]])?;
        let tx = self.conn.unchecked_transaction()?;
        for (side, a) in [("base", &case.base), ("tested", &case.tested)] {
            tx.execute(
                "INSERT INTO eval_answers (run_id, case_id, side, score, error_code, tokens_in, \
                 tokens_out, cost_usd_micros, total_ms, is_brain_used) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                params![
                    run_id,
                    case.case_id,
                    side,
                    a.score,
                    a.error_code,
                    a.tokens_in,
                    a.tokens_out,
                    a.cost_usd_micros,
                    a.total_ms,
                    a.is_brain_used
                ],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Only a run whose every case is stored is finished; another stays as it is.
    pub fn finish_eval(&self, run_id: &str) -> Result<()> {
        self.conn.execute(
            "UPDATE eval_runs SET finished_at = ?2 WHERE id = ?1 AND case_count = \
             (SELECT count(*) FROM eval_answers WHERE run_id = ?1 AND side = 'tested')",
            params![run_id, now_ms()],
        )?;
        Ok(())
    }

    /// The newest run of the set that has a result.
    pub fn latest_eval(&self, suite: &str) -> Result<Option<EvalRun>> {
        let sql =
            "SELECT id, suite, dataset_version, case_count, route_label, model_label, started_at, \
                   finished_at FROM eval_runs r WHERE suite = ?1 \
                   AND EXISTS (SELECT 1 FROM eval_answers WHERE run_id = r.id) \
                   ORDER BY started_at DESC, rowid DESC LIMIT 1";
        let run = self.conn.query_row(sql, [suite], |r| {
            Ok(EvalRun {
                id: r.get(0)?,
                suite: r.get(1)?,
                dataset_version: r.get(2)?,
                case_count: r.get(3)?,
                route_label: r.get(4)?,
                model_label: r.get(5)?,
                started_at: r.get(6)?,
                finished_at: r.get(7)?,
                cases: Vec::new(),
            })
        });
        let Some(mut run) = run.optional()? else {
            return Ok(None);
        };
        run.cases = self.eval_cases(&run.id)?;
        Ok(Some(run))
    }

    fn eval_cases(&self, run_id: &str) -> Result<Vec<EvalCase>> {
        const SIDE: [&str; 2] = ["b", "t"];
        let columns = SIDE.map(|s| {
            format!(
                "{s}.score, {s}.error_code, {s}.tokens_in, {s}.tokens_out, {s}.cost_usd_micros, \
                 {s}.total_ms, {s}.is_brain_used"
            )
        });
        let mut stmt = self.conn.prepare(&format!(
            "SELECT b.case_id, {} FROM eval_answers b JOIN eval_answers t \
             ON t.run_id = b.run_id AND t.case_id = b.case_id AND t.side = 'tested' \
             WHERE b.run_id = ?1 AND b.side = 'base' ORDER BY b.rowid",
            columns.join(", ")
        ))?;
        let rows = stmt.query_map([run_id], |r| {
            let answer = |at: usize| -> rusqlite::Result<EvalAnswer> {
                Ok(EvalAnswer {
                    score: r.get(at)?,
                    error_code: r.get(at + 1)?,
                    tokens_in: r.get(at + 2)?,
                    tokens_out: r.get(at + 3)?,
                    cost_usd_micros: r.get(at + 4)?,
                    total_ms: r.get(at + 5)?,
                    is_brain_used: r.get(at + 6)?,
                })
            };
            Ok(EvalCase {
                case_id: r.get(0)?,
                base: answer(1)?,
                tested: answer(8)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// A database in memory with only what Mini Brain needs to be asked: the connections and its own
    /// settings. Nothing of a run is ever in the user's chats, memory or figures, also after a crash.
    pub fn for_trial(&self) -> Result<Store> {
        let mut conn = Connection::open_in_memory()?;
        conn.execute_batch("PRAGMA foreign_keys = ON;")?;
        migrations::migrate(&mut conn, Path::new(""), migrations::MIGRATIONS, now_ms())?;
        let trial = Store {
            conn,
            audit_key: key::generate()?,
        };
        for row in self.connections()? {
            trial.insert_connection(&row)?;
            if row.status_checked_at.is_some() {
                trial.confirm_connection(&row.id, &row.status)?;
            }
        }
        let names = [
            "brain.timeoutMs",
            "brain.idleUnloadMin",
            "brain.answerMin",
            "brain.connectionId",
            "brain.model",
            // One that is off is not called there either.
            "brain.functions.intent",
            "brain.functions.rewrite",
            "brain.functions.route",
            "brain.functions.memory",
            "brain.functions.risk",
            "brain.functions.context",
            IMPORTED,
        ];
        for name in names {
            if let Some(value) = self.setting(name)? {
                trial.save_setting(name, &value)?;
            }
        }
        Ok(trial)
    }

    /// Opens the turn of a question, in a chat of its own.
    pub fn begin_trial_question(&self, question: &TrialQuestion) -> Result<String> {
        let chat = self.new_conversation("eval")?;
        for text in &question.memory {
            let fact = NewMemory {
                tier: Tier::Session,
                category: Category::Other,
                text: text.clone(),
            };
            self.add_memory(Some(&chat), &fact)?;
        }
        for (asked, answered) in &question.before {
            let turn = self.start_turn(&chat, &text_json(asked))?;
            self.save_answer(&turn.turn_id, &text_json(answered), "complete", "eval")?;
        }
        Ok(self.start_turn(&chat, &text_json(&question.text))?.turn_id)
    }
}
