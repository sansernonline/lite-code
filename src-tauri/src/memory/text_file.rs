//! Memory as a text file: the one a person opens in their own editor (FR-MEM-04, TC-MEM-006), and the
//! one they bring in (TC-MEM-012). One line, one item: `- ประเภท: ข้อความ`.
use crate::store::{Category, MemoryItem, NewMemory, Store, StoreError, Tier, MAX_ITEM_CHARS};
use serde::Serialize;
use std::path::PathBuf;

const TITLE: &str = "# ความจำของ Lite Code";
const HELP: &str = "# แก้ข้อความหลังประเภทได้ ลบทั้งบรรทัดเพื่อลบรายการ เพิ่มบรรทัดใหม่ใต้หัวข้อเพื่อเพิ่มรายการ\r\n\
    # อย่าแก้เลขใน [ ] และบรรทัดแรก · บันทึกแล้วกลับไปที่ Lite Code\r\n\
    # ไฟล์นี้ไม่ได้เข้ารหัส และถูกลบเมื่อปิดการแก้ในแอป";
const TIERS: [(Tier, &str); 3] = [
    (Tier::Session, "## ชั้นแชต"),
    (Tier::Project, "## ชั้นโครงการ"),
    (Tier::User, "## ชั้นผู้ใช้"),
];
const CATEGORIES: [(Category, &str); 6] = [
    (Category::Goal, "เป้าหมาย"),
    (Category::Constraint, "ข้อจำกัด"),
    (Category::PendingTask, "ของค้าง"),
    (Category::RelatedPath, "ไฟล์/path"),
    (Category::Decision, "การตัดสินใจ"),
    (Category::Other, "อื่น ๆ"),
];
pub const MAX_IMPORT_BYTES: u64 = 256 * 1024;
const MAX_IMPORT_ITEMS: usize = 200;

fn label(category: Category) -> &'static str {
    let found = CATEGORIES.iter().find(|(c, _)| *c == category);
    found.map_or("อื่น ๆ", |(_, label)| label)
}

/// `ประเภท: ข้อความ`; a type of the user's own stays in the text.
fn typed(line: &str) -> (Category, String) {
    if let Some((name, text)) = line.split_once(':') {
        let squeezed: String = name.split_whitespace().collect();
        let known = CATEGORIES
            .iter()
            .find(|(_, label)| label.split_whitespace().collect::<String>() == squeezed);
        if let Some((category, _)) = known {
            return (*category, text.trim().into());
        }
    }
    (Category::Other, line.trim().into())
}

fn is_text(text: &str) -> bool {
    !text
        .chars()
        .any(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t'))
}

/// The items of a file the user picked; `None` for one that is not such a text (E2).
pub fn read_import(bytes: &[u8]) -> Option<Vec<(Category, String)>> {
    let text = std::str::from_utf8(bytes).ok()?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    if !is_text(text) {
        return None;
    }
    // Only headings and items: a text with anything else, such as a README, was not written as memory.
    let mut is_project = true;
    let mut items = Vec::new();
    for line in text.lines().map(str::trim).filter(|line| !line.is_empty()) {
        if line.starts_with('#') {
            // Of the app's own file, what belongs to a chat or to the user stays out of the project.
            if let Some((tier, _)) = TIERS.iter().find(|(_, heading)| *heading == line) {
                is_project = *tier == Tier::Project;
            }
            continue;
        }
        let item = line.strip_prefix("- ")?;
        if is_project {
            items.push(typed(tagged(item).1));
        }
    }
    let is_sound = !items.is_empty()
        && items.len() <= MAX_IMPORT_ITEMS
        && items
            .iter()
            .all(|(_, text)| !text.is_empty() && text.chars().count() <= MAX_ITEM_CHARS);
    is_sound.then_some(items)
}

/// `[12] text` as the number and the text.
fn tagged(line: &str) -> (Option<usize>, &str) {
    let found = line.strip_prefix('[').and_then(|rest| rest.split_once(']'));
    match found.map(|(number, rest)| (number.parse().ok(), rest.trim())) {
        Some((Some(number), rest)) => (Some(number), rest),
        _ => (None, line),
    }
}

/// What the file says about one item.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Line {
    tag: Option<usize>,
    tier: Tier,
    category: Category,
    text: String,
}

#[derive(Clone)]
struct Known {
    tag: Option<usize>,
    id: String,
    revision: i64,
    tier: Tier,
    category: Category,
    text: String,
}

/// The file being edited outside, and the items as it last had them.
pub struct EditFile {
    pub path: PathBuf,
    conversation_id: Option<String>,
    known: Vec<Known>,
}

#[derive(Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Edited {
    pub changed: usize,
    /// Changed in the app meanwhile, or not something that can be kept: left as the app has them.
    pub refused: usize,
}

impl EditFile {
    /// The file's text, and what is needed to read it back.
    pub fn new(
        path: PathBuf,
        conversation_id: Option<String>,
        items: &[MemoryItem],
    ) -> (Self, String) {
        let mut text = format!("{TITLE}\r\n{HELP}\r\n");
        let mut known = Vec::new();
        for (tier, heading) in TIERS {
            if tier == Tier::Session && conversation_id.is_none() {
                continue;
            }
            text += &format!("\r\n{heading}\r\n");
            for item in items.iter().filter(|item| item.tier == tier) {
                let tag = known.len() + 1;
                text += &format!("- [{tag}] {}: {}\r\n", label(item.category), item.text);
                known.push(Known {
                    tag: Some(tag),
                    id: item.id.clone(),
                    revision: item.revision,
                    tier,
                    category: item.category,
                    text: item.text.clone(),
                });
            }
        }
        let file = Self {
            path,
            conversation_id,
            known,
        };
        (file, text)
    }

    /// `None` for a file that is no longer this one, such as one saved empty: nothing is deleted then.
    fn lines(text: &str) -> Option<Vec<Line>> {
        let text = text.strip_prefix('\u{feff}').unwrap_or(text);
        let mut lines = text.lines().map(str::trim);
        if lines.next()? != TITLE || !is_text(text) {
            return None;
        }
        let mut tier = None;
        let mut found = Vec::new();
        for line in lines {
            if line.starts_with("##") {
                // Under a heading nobody knows, a line has no place to go.
                tier = Some(TIERS.iter().find(|(_, heading)| *heading == line)?.0);
            } else if let Some(line) = line.strip_prefix("- ") {
                let (tag, rest) = tagged(line);
                let (category, text) = typed(rest);
                found.push(Line {
                    tag,
                    tier: tier?,
                    category,
                    text: text.split_whitespace().collect::<Vec<_>>().join(" "),
                });
            }
        }
        Some(found)
    }

    /// Carries what changed in the file since it was last read over to the store.
    pub fn apply(&mut self, text: &str, store: &Store) -> Result<Edited, StoreError> {
        let lines = Self::lines(text).ok_or(StoreError::InvalidArchive)?;
        let old = std::mem::take(&mut self.known);
        let mut done = 0;
        let result = self.carry_over(lines, &old, &mut done, store);
        // Cut short: what was not reached is looked at again next time.
        if result.is_err() {
            self.known.extend_from_slice(&old[done..]);
        }
        result
    }

    /// Fills `self.known` again; `done` counts the ones of `old` it has carried over.
    fn carry_over(
        &mut self,
        mut lines: Vec<Line>,
        old: &[Known],
        done: &mut usize,
        store: &Store,
    ) -> Result<Edited, StoreError> {
        let mut edited = Edited::default();
        for mut known in old.iter().cloned() {
            let place = lines.iter().position(|line| match known.tag {
                Some(_) => line.tag == known.tag,
                None => line.tag.is_none() && line.tier == known.tier && line.text == known.text,
            });
            if known.id.is_empty() {
                // Refused before: skipped as long as it says the same.
                let is_same = |place: &usize| lines[*place].text == known.text;
                if let Some(place) = place.filter(is_same) {
                    lines.remove(place);
                    self.known.push(known);
                }
                *done += 1;
                continue;
            }
            let Some(place) = place else {
                let is_current = store
                    .memories(self.conversation_id.as_deref())?
                    .iter()
                    .any(|item| item.id == known.id && item.revision == known.revision);
                if is_current {
                    store.delete_memory(&known.id)?;
                    edited.changed += 1;
                } else {
                    edited.refused += 1;
                }
                *done += 1;
                continue;
            };
            let line = lines.remove(place);
            if line.tier != known.tier {
                self.move_to(&line, &mut known, store, &mut edited)?;
                self.known.push(known);
                *done += 1;
                continue;
            }
            if (line.category, &line.text) != (known.category, &known.text) {
                match store.update_memory(&known.id, known.revision, line.category, &line.text) {
                    Ok(item) => {
                        edited.changed += 1;
                        known.revision = item.revision;
                    }
                    Err(error) => {
                        edited.refuse(error)?;
                        // The user is told; what they write after that wins, as on the page.
                        if let Some(revision) = store.memory_revision(&known.id)? {
                            known.revision = revision;
                        }
                    }
                }
                // Also after a refusal: the same words are not tried again at every look.
                known.category = line.category;
                known.text = line.text;
            }
            self.known.push(known);
            *done += 1;
        }
        for line in lines {
            // The same words twice are one item, and the line that is known stands for it. Not known, the
            // second is looked at again each time, so it keeps the item when only the first one goes.
            let is_twice = self
                .known
                .iter()
                .any(|known| known.tier == line.tier && known.text == line.text);
            if is_twice {
                continue;
            }
            let new = NewMemory {
                tier: line.tier,
                category: line.category,
                text: line.text.clone(),
            };
            // A line that cannot be kept is known all the same, so it is refused once.
            let mut known = Known {
                tag: line.tag,
                id: String::new(),
                revision: 0,
                tier: line.tier,
                category: line.category,
                text: line.text,
            };
            match store.add_memory(self.conversation_id.as_deref(), &new) {
                // The same words but for the spaces around them.
                Ok(item) if self.known.iter().any(|known| known.id == item.id) => continue,
                Ok(item) => {
                    edited.changed += 1;
                    (known.id, known.revision) = (item.id, item.revision);
                }
                Err(error) => edited.refuse(error)?,
            }
            self.known.push(known);
        }
        Ok(edited)
    }

    /// A line put under another heading.
    fn move_to(
        &self,
        line: &Line,
        known: &mut Known,
        store: &Store,
        edited: &mut Edited,
    ) -> Result<(), StoreError> {
        let new = NewMemory {
            tier: line.tier,
            category: line.category,
            text: line.text.clone(),
        };
        match store.move_memory(
            self.conversation_id.as_deref(),
            &known.id,
            known.revision,
            &new,
        ) {
            Ok(item) => {
                edited.changed += 1;
                (known.id, known.revision) = (item.id, item.revision);
            }
            Err(error) => edited.refuse(error)?,
        }
        (known.tier, known.category) = (line.tier, line.category);
        known.text.clone_from(&line.text);
        Ok(())
    }
}

impl Edited {
    fn refuse(&mut self, error: StoreError) -> Result<(), StoreError> {
        match error {
            StoreError::MemoryConflict
            | StoreError::MemoryKey
            | StoreError::MemoryFull
            | StoreError::InvalidRecord => {
                self.refused += 1;
                Ok(())
            }
            other => Err(other),
        }
    }
}
