//! Replicated log entries.

use serde::{Deserialize, Serialize};

use crate::command::Command;
use crate::ids::{LogIndex, Term};

/// A single entry in the replicated log: a command stamped with the term in
/// which the leader created it and its position in the log.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogEntry {
    /// Term in which the leader created this entry.
    pub term: Term,
    /// 1-based position in the log.
    pub index: LogIndex,
    /// The replicated command.
    pub command: Command,
}

impl LogEntry {
    /// Construct a new entry.
    #[must_use]
    pub const fn new(term: Term, index: LogIndex, command: Command) -> Self {
        LogEntry {
            term,
            index,
            command,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Side;
    use crate::ids::{ClientId, Symbol};

    #[test]
    fn round_trips_through_json() {
        let entry = LogEntry::new(
            Term(2),
            LogIndex(7),
            Command {
                client: ClientId::new("acct").unwrap(),
                symbol: Symbol::new("SOL-USDC").unwrap(),
                side: Side::Sell,
                price: 1000,
                quantity: 3,
            },
        );
        let json = serde_json::to_string(&entry).unwrap();
        let back: LogEntry = serde_json::from_str(&json).unwrap();
        assert_eq!(entry, back);
    }
}
