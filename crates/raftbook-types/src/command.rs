//! The replicated command applied by the deterministic state machine.

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::ids::{ClientId, Symbol};

/// Order side.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Side {
    /// Resting/aggressing buy.
    Buy,
    /// Resting/aggressing sell.
    Sell,
}

impl Side {
    /// A stable, lowercase label.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Side::Buy => "buy",
            Side::Sell => "sell",
        }
    }
}

/// A deterministic, serializable order command. Applying the same sequence of
/// commands on any node yields byte-identical state (the Raft safety property).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Command {
    /// Submitting account.
    pub client: ClientId,
    /// Instrument.
    pub symbol: Symbol,
    /// Buy or sell.
    pub side: Side,
    /// Limit price in ticks.
    pub price: u64,
    /// Quantity in lots.
    pub quantity: u64,
}

impl Command {
    /// Validate structural invariants.
    ///
    /// # Errors
    /// Returns [`InvalidCommand`] when price or quantity is zero.
    pub const fn validate(&self) -> Result<(), InvalidCommand> {
        if self.quantity == 0 {
            return Err(InvalidCommand::ZeroQuantity);
        }
        if self.price == 0 {
            return Err(InvalidCommand::ZeroPrice);
        }
        Ok(())
    }
}

/// Why a command was rejected before replication.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum InvalidCommand {
    /// Quantity was zero.
    #[error("quantity must be positive")]
    ZeroQuantity,
    /// Price was zero.
    #[error("price must be positive")]
    ZeroPrice,
}

impl InvalidCommand {
    /// A stable machine code.
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            InvalidCommand::ZeroQuantity => "ZERO_QUANTITY",
            InvalidCommand::ZeroPrice => "ZERO_PRICE",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cmd(price: u64, quantity: u64) -> Command {
        Command {
            client: ClientId::new("acct").unwrap(),
            symbol: Symbol::new("SOL-USDC").unwrap(),
            side: Side::Buy,
            price,
            quantity,
        }
    }

    #[test]
    fn validates_positive() {
        assert!(cmd(100, 5).validate().is_ok());
    }

    #[test]
    fn rejects_zero_quantity() {
        assert_eq!(cmd(100, 0).validate(), Err(InvalidCommand::ZeroQuantity));
    }

    #[test]
    fn rejects_zero_price() {
        assert_eq!(cmd(0, 5).validate(), Err(InvalidCommand::ZeroPrice));
    }

    #[test]
    fn side_names() {
        assert_eq!(Side::Buy.name(), "buy");
        assert_eq!(Side::Sell.name(), "sell");
    }
}
