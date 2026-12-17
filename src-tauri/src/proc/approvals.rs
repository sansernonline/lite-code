//! FR-EXEC-08: an approval is for one call and ends with it, so admin rights never linger.
use std::collections::{HashSet, VecDeque};

/// Spent approvals kept per session; the oldest is forgotten past this, so memory stays bounded.
// simple: a confirmation is made only from a pending entry, so forgetting a very old id does not
// let it run again as long as the pending store refuses entries already decided.
pub const KEEP_SPENT: usize = 10_000;

#[derive(Default)]
pub struct SpentApprovals {
    ids: HashSet<String>,
    order: VecDeque<String>,
}

impl SpentApprovals {
    /// `true` the first time `pending_id` is spent, `false` after.
    pub fn spend(&mut self, pending_id: &str) -> bool {
        if !self.ids.insert(pending_id.to_string()) {
            return false;
        }
        self.order.push_back(pending_id.to_string());
        if self.order.len() > KEEP_SPENT {
            if let Some(oldest) = self.order.pop_front() {
                self.ids.remove(&oldest);
            }
        }
        true
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.ids.len()
    }
}
