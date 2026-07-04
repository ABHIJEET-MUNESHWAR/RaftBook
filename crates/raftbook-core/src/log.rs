//! The replicated log: an append-only, 1-based sequence of entries with the
//! consistency helpers Raft needs (matching, truncation, tail extraction).

use raftbook_types::{LogEntry, LogIndex, Term};

/// A 1-based replicated log. Index `0` denotes "before the first entry".
#[derive(Debug, Default, Clone)]
pub struct RaftLog {
    entries: Vec<LogEntry>,
}

impl RaftLog {
    /// An empty log.
    #[must_use]
    pub const fn new() -> Self {
        RaftLog {
            entries: Vec::new(),
        }
    }

    /// Number of entries.
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether the log has no entries.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// The index of the last entry (`0` if empty).
    #[must_use]
    pub fn last_index(&self) -> LogIndex {
        LogIndex(self.entries.len() as u64)
    }

    /// The term of the last entry (`Term(0)` if empty).
    #[must_use]
    pub fn last_term(&self) -> Term {
        self.entries.last().map_or(Term(0), |e| e.term)
    }

    /// The term of the entry at `index` (`Term(0)` for index `0`).
    #[must_use]
    pub fn term_at(&self, index: LogIndex) -> Option<Term> {
        if index.value() == 0 {
            return Some(Term(0));
        }
        self.get(index).map(|e| e.term)
    }

    /// Borrow the entry at a 1-based `index`.
    #[must_use]
    pub fn get(&self, index: LogIndex) -> Option<&LogEntry> {
        let pos = index.value().checked_sub(1)? as usize;
        self.entries.get(pos)
    }

    /// Append a single entry to the tail.
    pub fn push(&mut self, entry: LogEntry) {
        debug_assert_eq!(entry.index, self.last_index().next());
        self.entries.push(entry);
    }

    /// All entries with index strictly greater than `index`.
    #[must_use]
    pub fn entries_after(&self, index: LogIndex) -> Vec<LogEntry> {
        let start = index.value() as usize;
        self.entries
            .get(start..)
            .map(<[_]>::to_vec)
            .unwrap_or_default()
    }

    /// Truncate the log so its last index becomes `index`, dropping the rest.
    pub fn truncate_after(&mut self, index: LogIndex) {
        self.entries.truncate(index.value() as usize);
    }

    /// Does the log contain an entry at `index` with the given `term`?
    #[must_use]
    pub fn matches(&self, index: LogIndex, term: Term) -> bool {
        self.term_at(index) == Some(term)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use raftbook_types::{ClientId, Command, Side, Symbol};

    fn entry(term: u64, index: u64) -> LogEntry {
        LogEntry::new(
            Term(term),
            LogIndex(index),
            Command {
                client: ClientId::new("acct").unwrap(),
                symbol: Symbol::new("SOL-USDC").unwrap(),
                side: Side::Buy,
                price: 100,
                quantity: 1,
            },
        )
    }

    #[test]
    fn empty_log_reports_zeroes() {
        let log = RaftLog::new();
        assert_eq!(log.last_index(), LogIndex(0));
        assert_eq!(log.last_term(), Term(0));
        assert!(log.matches(LogIndex(0), Term(0)));
    }

    #[test]
    fn push_and_get_by_index() {
        let mut log = RaftLog::new();
        log.push(entry(1, 1));
        log.push(entry(1, 2));
        assert_eq!(log.last_index(), LogIndex(2));
        assert_eq!(log.get(LogIndex(1)).unwrap().index, LogIndex(1));
        assert!(log.get(LogIndex(3)).is_none());
    }

    #[test]
    fn entries_after_returns_tail() {
        let mut log = RaftLog::new();
        log.push(entry(1, 1));
        log.push(entry(1, 2));
        log.push(entry(2, 3));
        let tail = log.entries_after(LogIndex(1));
        assert_eq!(tail.len(), 2);
        assert_eq!(tail[0].index, LogIndex(2));
    }

    #[test]
    fn truncate_drops_conflicting_suffix() {
        let mut log = RaftLog::new();
        log.push(entry(1, 1));
        log.push(entry(1, 2));
        log.push(entry(1, 3));
        log.truncate_after(LogIndex(1));
        assert_eq!(log.last_index(), LogIndex(1));
    }

    #[test]
    fn matches_checks_term() {
        let mut log = RaftLog::new();
        log.push(entry(2, 1));
        assert!(log.matches(LogIndex(1), Term(2)));
        assert!(!log.matches(LogIndex(1), Term(3)));
    }
}
