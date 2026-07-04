//! GraphQL input and output types.

use async_graphql::{Enum, InputObject, SimpleObject};

use raftbook_ai::{ClusterAdvice, HealthLevel};
use raftbook_types::{ClientId, Symbol};
use raftbook_types::{Command, NodeStatus, Role, Side};

/// Order side.
#[derive(Enum, Copy, Clone, Eq, PartialEq)]
pub enum SideInput {
    /// Buy.
    Buy,
    /// Sell.
    Sell,
}

impl From<SideInput> for Side {
    fn from(s: SideInput) -> Self {
        match s {
            SideInput::Buy => Side::Buy,
            SideInput::Sell => Side::Sell,
        }
    }
}

/// A new order to replicate.
#[derive(InputObject)]
pub struct OrderInput {
    /// Submitting account.
    pub client: String,
    /// Instrument.
    pub symbol: String,
    /// Buy or sell.
    pub side: SideInput,
    /// Limit price in ticks.
    pub price: u64,
    /// Quantity in lots.
    pub quantity: u64,
}

impl OrderInput {
    /// Convert to a domain [`Command`].
    ///
    /// # Errors
    /// Returns a message if the client or symbol is empty.
    pub fn into_command(self) -> Result<Command, String> {
        let client = ClientId::new(self.client).ok_or("client must be non-empty")?;
        let symbol = Symbol::new(self.symbol).ok_or("symbol must be non-empty")?;
        Ok(Command {
            client,
            symbol,
            side: self.side.into(),
            price: self.price,
            quantity: self.quantity,
        })
    }
}

/// Raft role.
#[derive(Enum, Copy, Clone, Eq, PartialEq)]
pub enum RoleDto {
    /// Follower.
    Follower,
    /// Candidate.
    Candidate,
    /// Leader.
    Leader,
}

impl From<Role> for RoleDto {
    fn from(r: Role) -> Self {
        match r {
            Role::Follower => RoleDto::Follower,
            Role::Candidate => RoleDto::Candidate,
            Role::Leader => RoleDto::Leader,
        }
    }
}

/// A node status snapshot.
#[derive(SimpleObject)]
pub struct NodeStatusDto {
    /// Node id.
    pub id: u64,
    /// Role.
    pub role: RoleDto,
    /// Current term.
    pub term: u64,
    /// Who this node voted for this term.
    pub voted_for: Option<u64>,
    /// Last log index.
    pub last_log_index: u64,
    /// Commit index.
    pub commit_index: u64,
    /// Last applied index.
    pub last_applied: u64,
    /// Believed leader.
    pub leader: Option<u64>,
}

impl From<NodeStatus> for NodeStatusDto {
    fn from(s: NodeStatus) -> Self {
        NodeStatusDto {
            id: s.id.value(),
            role: s.role.into(),
            term: s.term.value(),
            voted_for: s.voted_for.map(|n| n.value()),
            last_log_index: s.last_log_index.value(),
            commit_index: s.commit_index.value(),
            last_applied: s.last_applied.value(),
            leader: s.leader.map(|n| n.value()),
        }
    }
}

/// The result of submitting an order.
#[derive(SimpleObject)]
pub struct SubmitDto {
    /// Whether the leader accepted the write.
    pub accepted: bool,
    /// Assigned log index when accepted.
    pub log_index: Option<u64>,
    /// Error reason when refused (e.g. not leader).
    pub error: Option<String>,
}

/// Cluster health severity.
#[derive(Enum, Copy, Clone, Eq, PartialEq)]
pub enum HealthLevelDto {
    /// Healthy.
    Healthy,
    /// Degraded.
    Degraded,
    /// Critical.
    Critical,
}

impl From<HealthLevel> for HealthLevelDto {
    fn from(h: HealthLevel) -> Self {
        match h {
            HealthLevel::Healthy => HealthLevelDto::Healthy,
            HealthLevel::Degraded => HealthLevelDto::Degraded,
            HealthLevel::Critical => HealthLevelDto::Critical,
        }
    }
}

/// Cluster-health advice.
#[derive(SimpleObject)]
pub struct AdviceDto {
    /// Summary.
    pub summary: String,
    /// Severity.
    pub level: HealthLevelDto,
    /// Recommended action.
    pub action: String,
}

impl From<ClusterAdvice> for AdviceDto {
    fn from(a: ClusterAdvice) -> Self {
        AdviceDto {
            summary: a.summary,
            level: a.level.into(),
            action: a.action,
        }
    }
}
