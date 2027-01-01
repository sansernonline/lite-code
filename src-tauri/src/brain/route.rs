//! PR-BRAIN-ROUTE-001 (FR-BRAIN-13): whether what is remembered already answers a question. The model only
//! points at one fact and says how sure it is; the answer is that fact, word for word, so nothing in it
//! can be made up. Which model gets the question otherwise stays the user's choice.
use super::endpoint::Call;
use super::{
    ask_model, count_timeouts, db_failed, hold_of, is_still_on, locked, settings, side_usage,
    Asked, Brain, Caller, Hold, Reason, Settings, MAX_TIMEOUTS,
};
use crate::attachments::tokens_in;
use crate::keychain::SecretStore;
use crate::memory::{is_sensitive, order_in};
use crate::store::{
    cost_of, BrainDecision, BrainReply, BrainRoute, Priced, Store, StoreError, MAX_FIGURE,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::sync::atomic::Ordering;
use std::sync::Mutex;
use tokio::time::Instant;

pub const PROMPT_ID: &str = "PR-BRAIN-ROUTE-001 v1";
const PROMPT: &str = include_str!("../../../prompts/brain/route/PR-BRAIN-ROUTE-001/v1.md");
const SCHEMA: &str = include_str!("../../../prompts/schemas/brain-route-v1.schema.json");
const MAX_CHARS: usize = 120;
const MAX_ANSWER_TOKENS: u32 = 48;
const MAX_ANSWER_BYTES: usize = 4096;
/// They ask for a reason, a way, an opinion, a sum or how things are now, which no stored line holds. A
/// small model misses some of them (60-question set, 2026-12-30).
const THAI_BEYOND: [&str; 24] = [
    "ทำไม",
    "เพราะอะไร",
    "อย่างไร",
    "ยังไง",
    "เหลือ",
    "แล้วหรือยัง",
    "หรือยัง",
    "ไปแล้ว",
    "ตอนนี้",
    "วันนี้",
    "เมื่อวาน",
    "พรุ่งนี้",
    "ล่าสุด",
    "ครั้งก่อน",
    "ควร",
    "แนะนำ",
    "ต่างกัน",
    "เปรียบเทียบ",
    "เทียบ",
    "ดีกว่า",
    "ไหม",
    "มั้ย",
    "หรือเปล่า",
    "ทั้งหมดกี่",
];
const ENGLISH_BEYOND: [&str; 25] = [
    "why",
    "should",
    "could",
    "would",
    "recommend",
    "suggest",
    "compare",
    "difference",
    "better",
    "best",
    "left",
    "remaining",
    "remain",
    "now",
    "currently",
    "today",
    "yesterday",
    "tomorrow",
    "latest",
    "last",
    "is",
    "are",
    "do",
    "does",
    "can",
];
/// "how long" and "how many" can be answered by a line; a way to do something cannot.
const HOW_TO: [&str; 6] = [
    "how do",
    "how to",
    "how can",
    "how should",
    "how would",
    "how does",
];

/// Of a question, the words that only ask: every other word must stand in the fact.
const THAI_ASKING: [&str; 57] = [
    "โปรเจกต์นี้",
    "โปรเจกต์",
    "โครงการนี้",
    "โครงการ",
    "อะไรบ้าง",
    "อะไร",
    "เท่าไร",
    "เท่าไหร่",
    "เมื่อไร",
    "เมื่อไหร่",
    "ที่ไหน",
    "ไหน",
    "ใคร",
    "กี่",
    "โมง",
    "ชื่อ",
    "ของ",
    "เรา",
    "คือ",
    "เป็น",
    "อยู่",
    "ใช้",
    "ด้วย",
    "จาก",
    "ให้",
    "ได้",
    "มี",
    "ต้อง",
    "จะ",
    "ที่",
    "และ",
    "กับ",
    "ใน",
    "นี้",
    "ละ",
    "คน",
    "วัน",
    "ครั้ง",
    "เลข",
    "ถูก",
    "ทุก",
    "โดย",
    "มา",
    "ว่า",
    "ตกลง",
    "ตอน",
    "เวลา",
    "กำหนด",
    "นะ",
    "ครับ",
    "ค่ะ",
    "คะ",
    "ทาง",
    "ตัว",
    "อัน",
    "แบบ",
    "เรื่อง",
];
const ENGLISH_ASKING: [&str; 53] = [
    "what", "which", "who", "where", "when", "how", "much", "many", "long", "is", "are", "was",
    "the", "a", "an", "of", "in", "on", "at", "to", "for", "with", "by", "from", "do", "does",
    "did", "we", "our", "us", "i", "my", "it", "its", "this", "that", "project", "named", "called",
    "use", "used", "uses", "go", "goes", "out", "get", "have", "has", "kept", "stored", "please",
    "tell", "me",
];
/// The kind of thing that is asked for ("what colour", "สีอะไร"). Elsewhere in a question they name something.
const THAI_KINDS: [&str; 11] = [
    "ราคา",
    "สี",
    "ภาษา",
    "ฐานข้อมูล",
    "เฟรมเวิร์ก",
    "เครื่องมือ",
    "เวอร์ชัน",
    "รุ่น",
    "หน้า",
    "งบ",
    "บาท",
];
const ENGLISH_KINDS: [&str; 8] = [
    "name",
    "version",
    "language",
    "framework",
    "database",
    "tool",
    "colour",
    "color",
];
/// What stands right after a kind that is asked for.
const THAI_WHICH: [&str; 6] = ["อะไร", "ไหน", "เท่าไร", "เท่าไหร่", "กี่", "ตัวไหน"];
/// The shortest piece of Thai, which is written without spaces, that counts as found in the fact.
const MIN_THAI_PIECE: usize = 3;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalAnswer {
    pub text: String,
    pub confidence: f64,
    /// The least the user had set.
    pub min: f64,
}

/// The model that is asked unless Mini Brain answers, and the tokens it would be sent.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LargeModel {
    pub tokens_in: i64,
    /// Per million tokens; `None` when unknown.
    pub price_in_micros: Option<i64>,
    pub price_out_micros: Option<i64>,
}

impl LargeModel {
    fn is_sound(&self) -> bool {
        let figures = [
            Some(self.tokens_in),
            self.price_in_micros,
            self.price_out_micros,
        ];
        let mut known = figures.into_iter().flatten();
        known.all(|figure| (0..=MAX_FIGURE).contains(&figure))
    }

    /// Mini Brain's reply with `fact`, and the cost of the request that it makes needless.
    fn spared(&self, fact: &str, question: &str) -> BrainReply {
        let saved = cost_of(&Priced {
            tokens_in: Some(self.tokens_in),
            tokens_out: Some(tokens_in(fact)),
            price_in_micros: self.price_in_micros,
            price_out_micros: self.price_out_micros,
        });
        BrainReply {
            text: words_of(fact, question),
            // The figures are checked, so an error is a sum that is too large, as one above the limit.
            saved_micros: saved.ok().flatten().filter(|saved| *saved <= MAX_FIGURE),
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Answer {
    covered: bool,
    refs: Vec<usize>,
    /// Last by name too: the schema goes out with its fields in alphabetical order, the model fills them in
    /// that order, and one that is asked how sure it is first says "not at all".
    sure: f64,
}

/// Asks for something that a line of memory can hold.
pub(super) fn is_worth_asking(text: &str) -> bool {
    let text = text.trim();
    let lower = text.to_lowercase();
    let words: Vec<&str> = lower
        .split(|c: char| !c.is_alphanumeric() && c != '\'')
        .filter(|word| !word.is_empty())
        .collect();
    // "Is it …?" and "Can we …?" want a judgement; the same words later in a sentence do not.
    let opens_with = |word: &str| words.first() == Some(&word);
    let is_beyond = ENGLISH_BEYOND.iter().any(|word| match *word {
        "is" | "are" | "do" | "does" | "can" => opens_with(word),
        _ => words.contains(word),
    });
    !text.is_empty()
        && text.chars().count() <= MAX_CHARS
        && !text.contains(['\n', '`'])
        && !is_beyond
        && !HOW_TO.iter().any(|way| words.join(" ").contains(way))
        && !THAI_BEYOND.iter().any(|word| text.contains(word))
        && order_in(text).is_none()
        && !is_sensitive(text)
}

pub(super) fn request(model: &str, text: &str, facts: &[String]) -> Value {
    let schema: Value = serde_json::from_str(SCHEMA).unwrap_or_default();
    let system = PROMPT.splitn(3, "---").nth(2).unwrap_or(PROMPT).trim();
    let known: Vec<Value> = facts
        .iter()
        .enumerate()
        .map(|(i, text)| json!({ "ref": i + 1, "text": text }))
        .collect();
    let input = json!({ "known_facts": known, "user_message": text });
    json!({
        "model": model,
        "stream": false,
        "temperature": 0,
        "max_tokens": MAX_ANSWER_TOKENS,
        "response_format": {
            "type": "json_schema",
            "json_schema": { "name": "brain_route", "strict": true, "schema": schema },
        },
        "messages": [
            { "role": "system", "content": system },
            { "role": "user", "content": input.to_string() },
        ],
    })
}

/// The one fact that is the answer, and how sure the model is; no fact when it says there is none.
pub(super) fn found<'a>(
    content: &str,
    facts: &'a [String],
) -> Result<(Option<&'a str>, f64), Reason> {
    let content = content.trim();
    if content.len() > MAX_ANSWER_BYTES || !content.starts_with('{') {
        return Err(Reason::OffSchema);
    }
    let answer: Answer = serde_json::from_str(content).map_err(|_| Reason::OffSchema)?;
    if !(0.0..=1.0).contains(&answer.sure) {
        return Err(Reason::OffSchema);
    }
    if !answer.covered {
        return Ok((None, answer.sure));
    }
    // Two facts would have to be put together, which is for the large model.
    let [number] = answer.refs[..] else {
        return Ok((None, answer.sure));
    };
    let fact = number.checked_sub(1).and_then(|at| facts.get(at));
    let fact = fact.ok_or(Reason::OffSchema)?;
    Ok((Some(fact), answer.sure))
}

fn is_thai(c: char) -> bool {
    ('\u{0E00}'..='\u{0E7F}').contains(&c)
}

/// Whether all that the question names stands in the fact. "What colour is the cancel button?" is close to
/// "the confirm button is blue", and a small model takes one for the other (3 of 20 unseen questions,
/// 2026-12-31). A fact in another language cannot be compared, so it is no answer.
pub(super) fn is_about(question: &str, fact: &str) -> bool {
    let (question, fact) = (question.to_lowercase(), fact.to_lowercase());
    let is_known_script = |c: char| c.is_ascii() || is_thai(c) || !c.is_alphanumeric();
    question.chars().all(is_known_script)
        && question.contains(is_thai) == fact.contains(is_thai)
        && has_english_words(&question, &fact)
        && has_thai_words(&question, &fact)
}

fn has_english_words(question: &str, fact: &str) -> bool {
    let words = |text: &str| -> Vec<String> {
        let split = text.split(|c: char| !c.is_ascii_alphanumeric());
        split
            .filter(|word| !word.is_empty())
            .map(String::from)
            .collect()
    };
    let known = words(fact);
    let question = words(question);
    let only_asks = |word: &String| ENGLISH_ASKING.contains(&word.as_str());
    let mut is_opening = true;
    question.iter().enumerate().all(|(at, asked)| {
        let is_asking = only_asks(asked);
        // Not in "the database port", where it names the subject.
        let is_kind = is_opening
            && ENGLISH_KINDS.contains(&asked.as_str())
            && question.get(at + 1).is_none_or(only_asks);
        is_opening &= is_asking;
        is_asking || is_kind || known.iter().any(|word| stem(word) == stem(asked))
    })
}

/// "receipts" and "receipt", "printed" and "prints"; "report" and "repo" stay apart.
fn stem(word: &str) -> &str {
    ["ing", "ed", "es", "s", "e"]
        .iter()
        .filter_map(|end| word.strip_suffix(end))
        .find(|rest| rest.len() >= 3)
        .unwrap_or(word)
}

/// Takes the longest piece that the fact has or that only asks, again and again; a letter left over is of
/// something the fact does not speak of.
fn has_thai_words(question: &str, fact: &str) -> bool {
    question.split(|c| !is_thai(c)).all(|run| {
        let letters: Vec<char> = run.chars().collect();
        let mut at = 0;
        while at < letters.len() {
            match covered(&letters, at, fact) {
                Some(length) => at += length,
                // A vowel or tone sign belongs to the letter before it.
                None if is_thai_sign(letters[at]) => at += 1,
                None => return false,
            }
        }
        true
    })
}

/// How many letters from `at` the fact or the asking words cover.
fn covered(letters: &[char], at: usize, fact: &str) -> Option<usize> {
    let rest: String = letters[at..].iter().collect();
    let before: String = letters[..at].iter().collect();
    let in_fact = (MIN_THAI_PIECE..=letters.len() - at)
        .take_while(|end| has_piece(fact, &letters[at..at + end].iter().collect::<String>()))
        .last();
    let is_asked_for = |kind: &str| {
        let after = &rest[kind.len()..];
        before.ends_with("กี่") || THAI_WHICH.iter().any(|which| after.starts_with(which))
    };
    let kinds = THAI_KINDS
        .iter()
        .filter(|kind| rest.starts_with(**kind))
        .filter(|kind| is_asked_for(kind) || fact.contains(**kind));
    let asking = THAI_ASKING
        .iter()
        .filter(|word| rest.starts_with(**word))
        .chain(kinds)
        .map(|word| word.chars().count())
        .max();
    in_fact.max(asking)
}

/// Not from inside a word whose first vowel is cut off: "ปิด" (closed) stands in "เปิด" (open).
fn has_piece(fact: &str, piece: &str) -> bool {
    fact.match_indices(piece)
        .any(|(at, _)| !fact[..at].ends_with(|c| matches!(c, '\u{0E40}'..='\u{0E44}')))
}

fn is_thai_sign(c: char) -> bool {
    matches!(c, '\u{0E30}'..='\u{0E3A}' | '\u{0E47}'..='\u{0E4E}')
}

fn words_of(fact: &str, question: &str) -> String {
    if question.contains(is_thai) {
        format!("ตอบเองโดยไม่เรียกโมเดลใหญ่ จากความจำที่บันทึกไว้: “{fact}”")
    } else {
        format!("Answered from saved memory, without the large model: “{fact}”")
    }
}

/// After the intent step of a turn: the answer, stored with its label, or `None`, and then the question
/// goes to the model the user chose. Any trouble is `None`.
pub async fn answer_here(
    store: &Mutex<Store>,
    secrets: &(dyn SecretStore + Sync),
    brain: &Brain,
    turn_id: &str,
    large: &LargeModel,
) -> Result<(Option<LocalAnswer>, Option<Hold>), String> {
    let started = Instant::now();
    let nothing = Ok((None, None));
    if !large.is_sound() {
        return Err(StoreError::InvalidRecord.code().into());
    }
    let Some(running) = brain.begin(turn_id) else {
        return nothing;
    };
    let (turn, config, facts) = {
        let store = locked(store);
        let turn = store.brain_turn(turn_id).map_err(db_failed)?;
        let decision = store.brain_decision(turn_id).map_err(db_failed)?;
        let config = settings::load(&store).map_err(db_failed)?;
        // Words the user chose instead of the typed ones are not what is read here.
        let is_question = |d: BrainDecision| {
            d.intent.as_deref() == Some("question")
                && !matches!(d.rewrite_result.as_str(), "accepted" | "edited")
                && d.reason.is_none()
                && d.route.took_ms.is_none()
        };
        let is_open = turn.is_running
            && config.is_routing(turn.is_chat_enabled)
            && is_worth_asking(&turn.text)
            && decision.is_some_and(is_question);
        if !is_open || brain.route_timeouts.load(Ordering::Relaxed) >= MAX_TIMEOUTS {
            return nothing;
        }
        let facts = store.facts_for(&turn.conversation_id).map_err(db_failed)?;
        if facts.is_empty() {
            return nothing;
        }
        (turn, config, facts)
    };
    let call = Call {
        providers: &brain.providers,
        deadline: started + config.step_limit(),
        cancel: &running.cancel,
    };
    let mut asked = Asked::default();
    let body = |model: &str| request(model, &turn.text, &facts);
    let content = ask_model(brain, store, secrets, &config, &body, &call, &mut asked).await;
    let result = content.and_then(|content| {
        let (fact, confidence) = found(&content, &facts)?;
        let fact = fact.filter(|fact| is_about(&turn.text, fact));
        Ok((fact.map(String::from), confidence))
    });
    let took = started.elapsed().as_millis() as i64;
    // A stop that came as the answer did: the user wants none.
    let result = result.and_then(|kept| match running.cancel.is_cancelled() {
        true => Err(Reason::Cancelled),
        false => Ok(kept),
    });
    let reason = result.as_ref().err().copied();
    count_timeouts(&brain.route_timeouts, reason);
    let usage = side_usage(&turn.conversation_id, &asked, took, reason);
    let caller: Caller = (&turn.conversation_id, Settings::is_routing);
    if !is_still_on(store, caller) {
        // As if it had not been asked, except for the call.
        let _ = usage.map(|usage| locked(store).add_usage(&usage));
        return nothing;
    }
    let confidence = result.as_ref().ok().map(|(_, confidence)| *confidence);
    // The code decides, not the model: below what the user set, the large model is asked.
    let is_sure = confidence.is_some_and(|confidence| confidence >= config.answer_min);
    let fact = result.ok().and_then(|(fact, _)| fact).filter(|_| is_sure);
    let reply = fact.map(|fact| large.spared(&fact, &turn.text));
    let route = BrainRoute {
        is_answered: reply.is_some(),
        reason: reason.map(|r| r.code().into()),
        took_ms: Some(took),
        confidence,
        min: Some(config.answer_min),
        tokens: usage
            .as_ref()
            .map(|u| u.tokens_in.unwrap_or(0) + u.tokens_out.unwrap_or(0)),
    };
    let version = asked.is_sent.then_some(PROMPT_ID);
    locked(store)
        .save_route(turn_id, &route, version, reply.as_ref(), usage.as_ref())
        .map_err(db_failed)?;
    let answer = reply.map(|reply| LocalAnswer {
        text: reply.text,
        confidence: confidence.unwrap_or_default(),
        min: config.answer_min,
    });
    Ok((answer, hold_of(&config, &asked, reason, caller)))
}

#[cfg(test)]
mod tests;
