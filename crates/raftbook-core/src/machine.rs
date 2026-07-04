//! The replicated state machine.
//!
//! [`StateMachine`] is the port the consensus core applies committed commands
//! to. [`MatchingMachine`] is a deterministic price-time order book: applying
//! the same committed command sequence on every node yields identical state and
//! identical fills — the safety guarantee that makes the cluster a single,
//! fault-tolerant matching engine.

use std::collections::{BTreeMap, VecDeque};

use raftbook_types::{ClientId, Command, Side};

/// A deterministic state machine driven by committed [`Command`]s.
pub trait StateMachine {
    /// The observable result of applying one command.
    type Output;

    /// Apply a committed command, mutating state and returning its output.
    fn apply(&mut self, command: &Command) -> Self::Output;
}

/// A single match between an aggressing order and a resting order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fill {
    /// Execution price (the resting order's price).
    pub price: u64,
    /// Matched quantity.
    pub quantity: u64,
    /// The aggressing account.
    pub taker: ClientId,
    /// The resting account.
    pub maker: ClientId,
}

#[derive(Debug, Clone)]
struct Resting {
    client: ClientId,
    quantity: u64,
    seq: u64,
}

/// A price-time priority order book. Bids and asks are kept in `BTreeMap`s keyed
/// by price; within a price level orders rest in FIFO (`VecDeque`) order. All
/// iteration is deterministic, so replication is exact.
#[derive(Debug, Default)]
pub struct MatchingMachine {
    bids: BTreeMap<u64, VecDeque<Resting>>,
    asks: BTreeMap<u64, VecDeque<Resting>>,
    seq: u64,
    trades: u64,
    volume: u64,
}

impl MatchingMachine {
    /// A fresh, empty book.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Total number of fills produced so far.
    #[must_use]
    pub const fn trades(&self) -> u64 {
        self.trades
    }

    /// Total matched volume (lots) so far.
    #[must_use]
    pub const fn volume(&self) -> u64 {
        self.volume
    }

    /// Best bid price, if any.
    #[must_use]
    pub fn best_bid(&self) -> Option<u64> {
        self.bids.keys().next_back().copied()
    }

    /// Best ask price, if any.
    #[must_use]
    pub fn best_ask(&self) -> Option<u64> {
        self.asks.keys().next().copied()
    }

    /// A deterministic fingerprint of book + counters, for replication checks.
    #[must_use]
    pub fn digest(&self) -> u64 {
        let mut acc: u64 = 1_469_598_103_934_665_603; // FNV offset basis
        let mut mix = |v: u64| {
            acc ^= v;
            acc = acc.wrapping_mul(1_099_511_628_211);
        };
        mix(self.trades);
        mix(self.volume);
        for (price, level) in &self.bids {
            mix(*price);
            for r in level {
                mix(r.quantity);
                mix(r.seq);
            }
        }
        for (price, level) in &self.asks {
            mix(*price);
            for r in level {
                mix(r.quantity);
                mix(r.seq);
            }
        }
        acc
    }

    fn rest(&mut self, command: &Command, remaining: u64, seq: u64) {
        if remaining == 0 {
            return;
        }
        let resting = Resting {
            client: command.client.clone(),
            quantity: remaining,
            seq,
        };
        let side = match command.side {
            Side::Buy => &mut self.bids,
            Side::Sell => &mut self.asks,
        };
        side.entry(command.price).or_default().push_back(resting);
    }
}

impl StateMachine for MatchingMachine {
    type Output = Vec<Fill>;

    fn apply(&mut self, command: &Command) -> Vec<Fill> {
        let seq = self.seq;
        self.seq += 1;
        let mut remaining = command.quantity;
        let mut fills = Vec::new();

        loop {
            if remaining == 0 {
                break;
            }
            // Find the best crossing price on the opposite side.
            let cross_price = match command.side {
                Side::Buy => self
                    .asks
                    .keys()
                    .next()
                    .copied()
                    .filter(|&ask| ask <= command.price),
                Side::Sell => self
                    .bids
                    .keys()
                    .next_back()
                    .copied()
                    .filter(|&bid| bid >= command.price),
            };
            let Some(price) = cross_price else { break };

            let opposite = match command.side {
                Side::Buy => &mut self.asks,
                Side::Sell => &mut self.bids,
            };
            let level = opposite.get_mut(&price).expect("price level exists");
            while remaining > 0 {
                let Some(front) = level.front_mut() else {
                    break;
                };
                let traded = remaining.min(front.quantity);
                fills.push(Fill {
                    price,
                    quantity: traded,
                    taker: command.client.clone(),
                    maker: front.client.clone(),
                });
                front.quantity -= traded;
                remaining -= traded;
                self.trades += 1;
                self.volume += traded;
                if front.quantity == 0 {
                    level.pop_front();
                }
            }
            if level.is_empty() {
                opposite.remove(&price);
            }
        }

        self.rest(command, remaining, seq);
        fills
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use raftbook_types::Symbol;

    fn order(client: &str, side: Side, price: u64, quantity: u64) -> Command {
        Command {
            client: ClientId::new(client).unwrap(),
            symbol: Symbol::new("SOL-USDC").unwrap(),
            side,
            price,
            quantity,
        }
    }

    #[test]
    fn resting_orders_do_not_fill() {
        let mut m = MatchingMachine::new();
        assert!(m.apply(&order("a", Side::Buy, 100, 5)).is_empty());
        assert_eq!(m.best_bid(), Some(100));
        assert_eq!(m.trades(), 0);
    }

    #[test]
    fn crossing_order_fills() {
        let mut m = MatchingMachine::new();
        m.apply(&order("maker", Side::Sell, 100, 5));
        let fills = m.apply(&order("taker", Side::Buy, 100, 3));
        assert_eq!(fills.len(), 1);
        assert_eq!(fills[0].quantity, 3);
        assert_eq!(fills[0].price, 100);
        assert_eq!(m.volume(), 3);
        assert_eq!(m.best_ask(), Some(100));
    }

    #[test]
    fn price_time_priority_is_respected() {
        let mut m = MatchingMachine::new();
        m.apply(&order("first", Side::Sell, 100, 2));
        m.apply(&order("second", Side::Sell, 100, 2));
        let fills = m.apply(&order("taker", Side::Buy, 100, 3));
        assert_eq!(fills[0].maker.as_str(), "first");
        assert_eq!(fills[1].maker.as_str(), "second");
        assert_eq!(fills[1].quantity, 1);
    }

    #[test]
    fn identical_sequences_produce_identical_digest() {
        let seq = [
            order("a", Side::Sell, 101, 5),
            order("b", Side::Buy, 100, 4),
            order("c", Side::Buy, 101, 2),
            order("d", Side::Sell, 100, 6),
        ];
        let mut m1 = MatchingMachine::new();
        let mut m2 = MatchingMachine::new();
        for cmd in &seq {
            m1.apply(cmd);
        }
        for cmd in &seq {
            m2.apply(cmd);
        }
        assert_eq!(m1.digest(), m2.digest());
    }
}
