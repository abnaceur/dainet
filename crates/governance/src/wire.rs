//! Draft application encoding. This is not an enabled P2P or finality protocol.
use prost::{Message, Oneof};

#[derive(Clone, PartialEq, Eq, Message)]
pub struct Member {
    /// Community-reviewed operator record commitment, not proof of independence.
    #[prost(bytes = "vec", tag = "1")]
    pub operator: Vec<u8>,
    #[prost(bytes = "vec", tag = "2")]
    pub key: Vec<u8>,
}

#[derive(Clone, PartialEq, Eq, Message)]
pub struct Policy {
    #[prost(uint64, tag = "1")]
    pub review_blocks: u64,
    #[prost(uint64, tag = "2")]
    pub voting_blocks: u64,
    #[prost(uint64, tag = "3")]
    pub activation_delay_blocks: u64,
    #[prost(uint32, tag = "4")]
    pub min_members: u32,
    #[prost(uint32, tag = "5")]
    pub max_members: u32,
}

#[derive(Clone, PartialEq, Eq, Message)]
pub struct Genesis {
    #[prost(uint32, tag = "1")]
    pub version: u32,
    #[prost(bytes = "vec", tag = "2")]
    pub network: Vec<u8>,
    #[prost(message, optional, tag = "3")]
    pub policy: Option<Policy>,
    /// Strictly sorted by key. Duplicate keys or operator records reject.
    #[prost(message, repeated, tag = "4")]
    pub members: Vec<Member>,
}

#[derive(Clone, PartialEq, Eq, Message)]
pub struct MembershipChange {
    /// Empty for admission; existing key for removal or replacement.
    #[prost(bytes = "vec", tag = "1")]
    pub remove: Vec<u8>,
    /// Absent for removal. Admission/replacement requires candidate consent.
    #[prost(message, optional, tag = "2")]
    pub add: Option<Member>,
    #[prost(bytes = "vec", tag = "3")]
    pub evidence: Vec<u8>,
}

#[derive(Clone, PartialEq, Eq, Message)]
pub struct Upgrade {
    #[prost(uint64, tag = "1")]
    pub release_sequence: u64,
    #[prost(uint32, tag = "2")]
    pub minimum_application_version: u32,
    #[prost(bytes = "vec", tag = "3")]
    pub artifact_root: Vec<u8>,
    #[prost(bytes = "vec", tag = "4")]
    pub specification_root: Vec<u8>,
}

#[derive(Clone, PartialEq, Eq, Message)]
pub struct Proposal {
    #[prost(oneof = "proposal::Change", tags = "1, 2, 3")]
    pub change: Option<proposal::Change>,
}
pub mod proposal {
    use super::*;
    #[derive(Clone, PartialEq, Eq, Oneof)]
    pub enum Change {
        #[prost(message, tag = "1")]
        Membership(MembershipChange),
        #[prost(message, tag = "2")]
        Upgrade(Upgrade),
        #[prost(message, tag = "3")]
        WorkPolicy(WorkPolicyApproval),
    }
}

/// Governance v2 only. Approves an exact immutable policy description; it does
/// not itself prove useful work or enable payment by legacy clients.
#[derive(Clone, PartialEq, Eq, Message)]
pub struct WorkPolicyApproval {
    #[prost(bytes = "vec", tag = "1")]
    pub policy_id: Vec<u8>,
    #[prost(uint64, tag = "2")]
    pub revision: u64,
    #[prost(bytes = "vec", tag = "3")]
    pub specification_root: Vec<u8>,
    /// False retires new authorizations. Existing funded work is not confiscated.
    #[prost(bool, tag = "4")]
    pub enabled: bool,
}

#[derive(Clone, PartialEq, Eq, Message)]
pub struct Vote {
    #[prost(bytes = "vec", tag = "1")]
    pub proposal_id: Vec<u8>,
    #[prost(bool, tag = "2")]
    pub approve: bool,
}

#[derive(Clone, PartialEq, Eq, Message)]
pub struct Command {
    #[prost(uint32, tag = "1")]
    pub version: u32,
    #[prost(bytes = "vec", tag = "2")]
    pub genesis_id: Vec<u8>,
    #[prost(bytes = "vec", tag = "3")]
    pub committee_id: Vec<u8>,
    #[prost(uint64, tag = "4")]
    pub epoch: u64,
    #[prost(bytes = "vec", tag = "5")]
    pub issuer: Vec<u8>,
    #[prost(uint64, tag = "6")]
    pub sequence: u64,
    #[prost(uint64, tag = "7")]
    pub valid_from: u64,
    #[prost(uint64, tag = "8")]
    pub valid_until: u64,
    #[prost(oneof = "command::Action", tags = "9, 10")]
    pub action: Option<command::Action>,
}
pub mod command {
    use super::*;
    #[derive(Clone, PartialEq, Eq, Oneof)]
    pub enum Action {
        #[prost(message, tag = "9")]
        Propose(Proposal),
        #[prost(message, tag = "10")]
        Vote(Vote),
    }
}

#[derive(Clone, PartialEq, Eq, Message)]
pub struct Transaction {
    #[prost(message, optional, tag = "1")]
    pub command: Option<Command>,
    #[prost(bytes = "vec", tag = "2")]
    pub signature: Vec<u8>,
    #[prost(bytes = "vec", tag = "3")]
    pub candidate_consent: Vec<u8>,
}

#[derive(Clone, PartialEq, Eq, Message)]
pub struct OrderedBlock {
    #[prost(uint64, tag = "1")]
    pub height: u64,
    #[prost(bytes = "vec", repeated, tag = "2")]
    pub transactions: Vec<Vec<u8>>,
}

// Snapshots are an internal deterministic commitment, not externally trusted state.
#[derive(Clone, PartialEq, Eq, Message)]
pub(crate) struct Snapshot {
    #[prost(bytes = "vec", tag = "1")]
    pub genesis: Vec<u8>,
    #[prost(uint64, tag = "2")]
    pub height: u64,
    #[prost(uint64, tag = "3")]
    pub epoch: u64,
    #[prost(message, repeated, tag = "4")]
    pub members: Vec<Member>,
    #[prost(message, repeated, tag = "5")]
    pub sequences: Vec<Sequence>,
    #[prost(message, repeated, tag = "6")]
    pub proposals: Vec<Pending>,
    #[prost(message, optional, tag = "7")]
    pub upgrade: Option<Upgrade>,
    #[prost(message, repeated, tag = "8")]
    pub work_policies: Vec<WorkPolicyApproval>,
}
#[derive(Clone, PartialEq, Eq, Message)]
pub(crate) struct Sequence {
    #[prost(bytes = "vec", tag = "1")]
    pub key: Vec<u8>,
    #[prost(uint64, tag = "2")]
    pub sequence: u64,
}
#[derive(Clone, PartialEq, Eq, Message)]
pub struct Pending {
    #[prost(bytes = "vec", tag = "1")]
    pub id: Vec<u8>,
    #[prost(bytes = "vec", tag = "2")]
    pub proposer: Vec<u8>,
    #[prost(message, optional, tag = "3")]
    pub proposal: Option<Proposal>,
    #[prost(uint64, tag = "4")]
    pub vote_start: u64,
    #[prost(uint64, tag = "5")]
    pub vote_end: u64,
    #[prost(uint64, tag = "6")]
    pub activation: u64,
    #[prost(message, repeated, tag = "7")]
    pub votes: Vec<Ballot>,
}
#[derive(Clone, PartialEq, Eq, Message)]
pub struct Ballot {
    #[prost(bytes = "vec", tag = "1")]
    pub voter: Vec<u8>,
    #[prost(bool, tag = "2")]
    pub approve: bool,
}
