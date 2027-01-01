//! Plans of the "plan first" mode (DATA-DICTIONARY 4.4.17, 4.4.18). The web view names a plan and a
//! chat; that they belong together, and which revision counts, is decided here.
use super::branches::BRANCHES;
use super::chat::{check_id, end_of_turn, text_of, turn_of};
use super::raw_log::new_id;
use super::{now_ms, Result, Store, StoreError, TurnStarted};
use rusqlite::{params, OptionalExtension, Row};
use serde::Serialize;
use std::collections::HashMap;

// simple: the newest ones only, as the messages of a chat.
const MAX_PLANS: u32 = 200;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlanComment {
    pub id: String,
    pub quote: String,
    pub text: String,
    pub sent_at: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlanDoc {
    pub id: String,
    /// The message that asked for it.
    pub question_id: String,
    /// The message that started the work, once approved.
    pub run_question_id: Option<String>,
    pub rev: i64,
    pub status: String,
    /// The newest one with a body: the only one that can be commented on, revised or approved.
    pub is_latest: bool,
    /// Empty until the turn's answer reads as a plan.
    pub body_md: String,
    pub created_at: i64,
    pub comments: Vec<PlanComment>,
}

// An approval whose turn is over with neither words nor a tool call started nothing, so the plan is
// still a draft. Worked out at each read, so no crash can leave it wrong.
const PLANS: &str = "SELECT p.id, q.user_message_id, r.user_message_id, p.rev, \
     CASE WHEN r.status <> 'running' AND NOT EXISTS ( \
       SELECT 1 FROM messages m, json_each(m.content_json) b \
       WHERE m.parent_id = r.user_message_id AND m.role = 'assistant' \
       AND b.value ->> 'type' IN ('text', 'tool_use')) \
     THEN 'draft' ELSE p.status END, p.body_md, p.created_at \
     FROM plan_docs p JOIN turns q ON q.id = p.turn_id LEFT JOIN turns r ON r.id = p.run_turn_id \
     WHERE p.conversation_id = ?1 AND p.kind = 'plan' \
     AND q.user_message_id NOT IN (SELECT id FROM hidden) \
     ORDER BY p.created_at DESC, p.rowid DESC LIMIT ?2";

fn read_plan(r: &Row) -> rusqlite::Result<PlanDoc> {
    Ok(PlanDoc {
        id: r.get(0)?,
        question_id: r.get(1)?,
        run_question_id: r.get(2)?,
        rev: r.get(3)?,
        status: r.get(4)?,
        is_latest: false,
        body_md: r.get(5)?,
        created_at: r.get(6)?,
        comments: Vec::new(),
    })
}

impl Store {
    /// Every revision of the chat as it is shown, oldest first.
    pub fn plans(&self, conversation_id: &str) -> Result<Vec<PlanDoc>> {
        check_id(conversation_id)?;
        let mut stmt = self.conn.prepare(&format!("{BRANCHES} {PLANS}"))?;
        let rows = stmt.query_map(params![conversation_id, MAX_PLANS], read_plan)?;
        let mut plans = rows.collect::<rusqlite::Result<Vec<_>>>()?;
        if let Some(latest) = plans.iter_mut().find(|p| !p.body_md.is_empty()) {
            latest.is_latest = true;
        }
        plans.reverse();
        let mut comments = self.plan_comments(conversation_id)?;
        for plan in &mut plans {
            plan.comments = comments.remove(&plan.id).unwrap_or_default();
        }
        Ok(plans)
    }

    /// By plan, in the order they were written.
    fn plan_comments(&self, conversation_id: &str) -> Result<HashMap<String, Vec<PlanComment>>> {
        let mut stmt = self.conn.prepare(
            "SELECT c.plan_doc_id, c.id, c.quote, c.text, c.sent_at FROM plan_comments c \
             JOIN plan_docs p ON p.id = c.plan_doc_id WHERE p.conversation_id = ?1 ORDER BY c.rowid",
        )?;
        let rows = stmt.query_map([conversation_id], |r| {
            let comment = PlanComment {
                id: r.get(1)?,
                quote: r.get(2)?,
                text: r.get(3)?,
                sent_at: r.get(4)?,
            };
            Ok((r.get(0)?, comment))
        })?;
        let mut by_plan: HashMap<String, Vec<PlanComment>> = HashMap::new();
        for row in rows {
            let (plan, comment) = row?;
            by_plan.entry(plan).or_default().push(comment);
        }
        Ok(by_plan)
    }

    /// The chat's plan with this id, when it is the latest and not approved.
    fn open_plan(&self, conversation_id: &str, plan_doc_id: &str) -> Result<PlanDoc> {
        self.plans(conversation_id)?
            .into_iter()
            .find(|p| p.id == plan_doc_id && p.is_latest && p.status == "draft")
            .ok_or(StoreError::InvalidRecord)
    }

    /// The turn was asked for a plan, whatever became of it.
    pub fn is_planning_turn(&self, turn_id: &str) -> Result<bool> {
        let sql = "SELECT EXISTS (SELECT 1 FROM plan_docs WHERE turn_id = ?1)";
        Ok(self.conn.query_row(sql, [turn_id], |r| r.get(0))?)
    }

    fn chat_of_plan(&self, plan_doc_id: &str) -> Result<String> {
        let sql = "SELECT conversation_id FROM plan_docs WHERE id = ?1";
        self.conn
            .query_row(sql, [plan_doc_id], |r| r.get(0))
            .optional()?
            .ok_or(StoreError::InvalidRecord)
    }

    /// Opens a planning turn. It revises the latest plan, unless there is none or that was approved.
    pub(super) fn open_planning_turn(
        &self,
        conversation_id: &str,
        content_json: &str,
    ) -> Result<TurnStarted> {
        let latest = self
            .plans(conversation_id)?
            .into_iter()
            .find(|p| p.is_latest);
        let rev = latest.map_or(1, |p| if p.status == "draft" { p.rev + 1 } else { 1 });
        let turn = self.open_turn(conversation_id, content_json)?;
        // Never before the chat's earlier plans, or a clock set back would leave an old one the latest.
        self.conn.execute(
            "INSERT INTO plan_docs (id, conversation_id, turn_id, rev, created_at) \
             SELECT ?1, ?2, ?3, ?4, max(?5, coalesce(max(created_at), 0)) \
             FROM plan_docs WHERE conversation_id = ?2",
            params![new_id(), conversation_id, turn.turn_id, rev, now_ms()],
        )?;
        Ok(turn)
    }

    pub fn start_plan(&self, conversation_id: &str, content_json: &str) -> Result<TurnStarted> {
        let tx = self.conn.unchecked_transaction()?;
        let turn = self.open_planning_turn(conversation_id, content_json)?;
        tx.commit()?;
        Ok(turn)
    }

    /// A planning turn that carries these comments of the plan.
    pub fn revise_plan(
        &self,
        conversation_id: &str,
        plan_doc_id: &str,
        comment_ids: &[String],
        content_json: &str,
    ) -> Result<TurnStarted> {
        let tx = self.conn.unchecked_transaction()?;
        self.open_plan(conversation_id, plan_doc_id)?;
        if comment_ids.is_empty() {
            return Err(StoreError::InvalidRecord);
        }
        for id in comment_ids {
            let sql = "UPDATE plan_comments SET sent_at = ?3 WHERE id = ?1 AND plan_doc_id = ?2";
            if tx.execute(sql, params![id, plan_doc_id, now_ms()])? == 0 {
                return Err(StoreError::InvalidRecord);
            }
        }
        let turn = self.open_planning_turn(conversation_id, content_json)?;
        tx.commit()?;
        Ok(turn)
    }

    /// Takes the whole last answer of the plan's own turn as its body: the web view does not say what
    /// the plan is. Comments not sent yet move on to it.
    pub fn save_plan(&self, plan_doc_id: &str) -> Result<()> {
        let tx = self.conn.unchecked_transaction()?;
        let conversation_id = self.chat_of_plan(plan_doc_id)?;
        let plans = self.plans(&conversation_id)?;
        if !plans
            .last()
            .is_some_and(|p| p.id == plan_doc_id && p.body_md.is_empty())
        {
            return Err(StoreError::InvalidRecord);
        }
        let sql = "SELECT t.id, t.error_code FROM turns t JOIN plan_docs p ON p.turn_id = t.id \
                   WHERE p.id = ?1";
        let (turn_id, cut): (String, Option<String>) =
            tx.query_row(sql, [plan_doc_id], |r| Ok((r.get(0)?, r.get(1)?)))?;
        let (_, question, turn_status) = turn_of(&tx, &turn_id)?;
        let (answer, role, status) = end_of_turn(&tx, &conversation_id, &question)?;
        let is_whole = turn_status == "done"
            && cut.is_none()
            && (role.as_str(), status.as_str()) == ("assistant", "complete");
        let sql = "SELECT content_json FROM messages WHERE id = ?1";
        let content: String = tx.query_row(sql, [&answer], |r| r.get(0))?;
        let body = text_of(&content)?;
        if !is_whole || body.is_empty() {
            return Err(StoreError::InvalidRecord);
        }
        tx.execute(
            "UPDATE plan_docs SET body_md = ?2 WHERE id = ?1",
            [plan_doc_id, &body],
        )?;
        let sql =
            "UPDATE plan_comments SET plan_doc_id = ?1 WHERE sent_at IS NULL AND plan_doc_id = ?2";
        for earlier in plans.iter().filter(|p| p.status == "draft") {
            tx.execute(sql, [plan_doc_id, &earlier.id])?;
        }
        tx.commit()?;
        Ok(())
    }

    /// The approval and the turn it starts, both or neither. It permits no tool: each call of that
    /// turn goes through the same gate as any other. Refused while the plan has comments: none of them
    /// is in it yet, and the work would start without them.
    pub fn approve_plan(
        &self,
        conversation_id: &str,
        plan_doc_id: &str,
        content_json: &str,
    ) -> Result<TurnStarted> {
        let tx = self.conn.unchecked_transaction()?;
        let plan = self.open_plan(conversation_id, plan_doc_id)?;
        if !plan.comments.is_empty() {
            return Err(StoreError::InvalidRecord);
        }
        let turn = self.open_turn(conversation_id, content_json)?;
        tx.execute(
            "UPDATE plan_docs SET status = 'approved', run_turn_id = ?2 WHERE id = ?1",
            [plan_doc_id, &turn.turn_id],
        )?;
        tx.commit()?;
        Ok(turn)
    }

    pub fn add_plan_comment(
        &self,
        plan_doc_id: &str,
        quote: &str,
        text: &str,
    ) -> Result<PlanComment> {
        let plan = self.open_plan(&self.chat_of_plan(plan_doc_id)?, plan_doc_id)?;
        let comment = PlanComment {
            id: new_id(),
            quote: quote.trim().into(),
            text: text.trim().into(),
            sent_at: None,
        };
        // The lengths are the table's own checks.
        self.conn.execute(
            "INSERT INTO plan_comments (id, plan_doc_id, rev, quote, text) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![comment.id, plan_doc_id, plan.rev, comment.quote, comment.text],
        )?;
        Ok(comment)
    }

    /// Only while its plan can still change; one that is gone already is no error.
    pub fn delete_plan_comment(&self, comment_id: &str) -> Result<()> {
        let sql = "SELECT plan_doc_id FROM plan_comments WHERE id = ?1";
        let plan: Option<String> = self
            .conn
            .query_row(sql, [comment_id], |r| r.get(0))
            .optional()?;
        let Some(plan) = plan else { return Ok(()) };
        self.open_plan(&self.chat_of_plan(&plan)?, &plan)?;
        let sql = "DELETE FROM plan_comments WHERE id = ?1";
        self.conn.execute(sql, [comment_id])?;
        Ok(())
    }
}
