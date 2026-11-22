//! Draft encoding only. No daemon or public network accepts these objects.
use prost::{Message, Oneof};

#[derive(Clone, PartialEq, Message)]
pub struct Allocation {
    #[prost(bytes = "vec", tag = "1")]
    pub account: Vec<u8>,
    #[prost(uint64, tag = "2")]
    pub amount: u64,
}
#[derive(Clone, PartialEq, Message)]
pub struct VerificationPolicy {
    #[prost(bytes = "vec", tag = "1")]
    pub id: Vec<u8>,
    /// Only class 1 (explicit reference inference attestation) is supported.
    #[prost(uint32, tag = "2")]
    pub work_class: u32,
    #[prost(bytes = "vec", repeated, tag = "3")]
    pub verifiers: Vec<Vec<u8>>,
    #[prost(bytes = "vec", tag = "4")]
    pub suite: Vec<u8>,
}
#[derive(Clone, PartialEq, Message)]
pub struct Genesis {
    #[prost(uint32, tag = "1")]
    pub version: u32,
    #[prost(bytes = "vec", tag = "2")]
    pub network: Vec<u8>,
    #[prost(message, repeated, tag = "3")]
    pub allocations: Vec<Allocation>,
    #[prost(message, repeated, tag = "4")]
    pub policies: Vec<VerificationPolicy>,
    #[prost(uint64, tag = "5")]
    pub challenge_blocks: u64,
    #[prost(uint64, tag = "6")]
    pub maximum_hold_blocks: u64,
}
#[derive(Clone, PartialEq, Message)]
pub struct Line {
    #[prost(bytes = "vec", tag = "1")]
    pub work_id: Vec<u8>,
    #[prost(bytes = "vec", tag = "2")]
    pub payee: Vec<u8>,
    #[prost(bytes = "vec", tag = "3")]
    pub policy: Vec<u8>,
    #[prost(bytes = "vec", tag = "4")]
    pub job_commitment: Vec<u8>,
    #[prost(uint64, tag = "5")]
    pub maximum_units: u64,
    #[prost(uint64, tag = "6")]
    pub price_numerator: u64,
    #[prost(uint64, tag = "7")]
    pub price_denominator: u64,
}
#[derive(Clone, PartialEq, Message)]
pub struct OpenHold {
    #[prost(bytes = "vec", tag = "1")]
    pub intent: Vec<u8>,
    #[prost(message, repeated, tag = "2")]
    pub lines: Vec<Line>,
    #[prost(uint64, tag = "3")]
    pub maximum_debit: u64,
    #[prost(uint64, tag = "4")]
    pub claim_deadline: u64,
    #[prost(uint64, tag = "5")]
    pub expiry: u64,
}
#[derive(Clone, PartialEq, Message)]
pub struct Attestation {
    #[prost(bytes = "vec", tag = "1")]
    pub genesis: Vec<u8>,
    #[prost(bytes = "vec", tag = "2")]
    pub intent: Vec<u8>,
    #[prost(bytes = "vec", tag = "3")]
    pub work_id: Vec<u8>,
    #[prost(uint64, tag = "4")]
    pub cumulative_units: u64,
    #[prost(bytes = "vec", tag = "5")]
    pub result: Vec<u8>,
    #[prost(bytes = "vec", tag = "6")]
    pub evidence: Vec<u8>,
    /// 1 accepts work, 2 rejects a pending disputed claim.
    #[prost(uint32, tag = "7")]
    pub decision: u32,
    /// Empty for initial work acceptance; exact challenge for dispute resolution.
    #[prost(bytes = "vec", tag = "8")]
    pub dispute: Vec<u8>,
    #[prost(uint64, tag = "9")]
    pub verification_epoch: u64,
}
#[derive(Clone, PartialEq, Message)]
pub struct Vote {
    #[prost(bytes = "vec", tag = "1")]
    pub key: Vec<u8>,
    #[prost(bytes = "vec", tag = "2")]
    pub signature: Vec<u8>,
}
#[derive(Clone, PartialEq, Message)]
pub struct Certificate {
    #[prost(message, optional, tag = "1")]
    pub attestation: Option<Attestation>,
    #[prost(message, repeated, tag = "2")]
    pub votes: Vec<Vote>,
}
#[derive(Clone, PartialEq, Message)]
pub struct Dispute {
    #[prost(bytes = "vec", tag = "1")]
    pub intent: Vec<u8>,
    #[prost(bytes = "vec", tag = "2")]
    pub work_id: Vec<u8>,
    #[prost(bytes = "vec", tag = "3")]
    pub evidence: Vec<u8>,
}
#[derive(Clone, PartialEq, Message)]
pub struct Cancel {
    #[prost(bytes = "vec", tag = "1")]
    pub intent: Vec<u8>,
}
/// Standalone v2 only: exact payer-authorized line and a provider challenge.
#[derive(Clone, PartialEq, Message)]
pub struct Start {
    #[prost(bytes = "vec", tag = "1")]
    pub intent: Vec<u8>,
    #[prost(message, optional, tag = "2")]
    pub line: Option<Line>,
    #[prost(bytes = "vec", tag = "3")]
    pub nonce: Vec<u8>,
    #[prost(uint64, tag = "4")]
    pub claim_deadline: u64,
}
#[derive(Clone, PartialEq, Message)]
pub struct StartedWork {
    #[prost(bytes = "vec", tag = "1")]
    pub nonce: Vec<u8>,
    #[prost(uint64, tag = "2")]
    pub height: u64,
}
#[derive(Clone, PartialEq, Message)]
pub struct Command {
    #[prost(bytes = "vec", tag = "1")]
    pub genesis: Vec<u8>,
    #[prost(bytes = "vec", tag = "2")]
    pub issuer: Vec<u8>,
    #[prost(uint64, tag = "3")]
    pub sequence: u64,
    #[prost(uint64, tag = "4")]
    pub valid_until: u64,
    #[prost(oneof = "command::Action", tags = "5, 6, 7, 8, 9, 10")]
    pub action: Option<command::Action>,
}
pub mod command {
    use super::*;
    #[derive(Clone, PartialEq, Oneof)]
    pub enum Action {
        #[prost(message, tag = "5")]
        Open(OpenHold),
        #[prost(message, tag = "6")]
        Claim(Certificate),
        #[prost(message, tag = "7")]
        Challenge(Dispute),
        #[prost(message, tag = "8")]
        Resolve(Certificate),
        #[prost(message, tag = "9")]
        Cancel(Cancel),
        #[prost(message, tag = "10")]
        Start(Start),
    }
}
#[derive(Clone, PartialEq, Message)]
pub struct Transaction {
    #[prost(message, optional, tag = "1")]
    pub command: Option<Command>,
    #[prost(bytes = "vec", tag = "2")]
    pub signature: Vec<u8>,
}
#[derive(Clone, PartialEq, Message)]
pub struct OrderedBlock {
    #[prost(uint64, tag = "1")]
    pub height: u64,
    #[prost(bytes = "vec", repeated, tag = "2")]
    pub transactions: Vec<Vec<u8>>,
}
#[derive(Clone, PartialEq, Message)]
pub struct AccountState {
    /// Absent in legacy applications; explicit v10 genesis initializes totals.
    #[prost(message, optional, tag = "4")]
    pub totals: Option<crate::account_totals::AccountTotals>,
    #[prost(bytes = "vec", tag = "1")]
    pub key: Vec<u8>,
    #[prost(uint64, tag = "2")]
    pub available: u64,
    #[prost(uint64, tag = "3")]
    pub sequence: u64,
}
#[derive(Clone, PartialEq, Message)]
pub struct PendingClaim {
    #[prost(message, optional, tag = "1")]
    pub certificate: Option<Certificate>,
    #[prost(uint64, tag = "2")]
    pub settle_at: u64,
    #[prost(bytes = "vec", tag = "3")]
    pub dispute: Vec<u8>,
    #[prost(uint64, tag = "4")]
    pub resolve_after: u64,
}
#[derive(Clone, PartialEq, Message)]
pub struct LineState {
    #[prost(message, optional, tag = "1")]
    pub terms: Option<Line>,
    #[prost(uint64, tag = "2")]
    pub settled_units: u64,
    #[prost(message, optional, tag = "3")]
    pub pending: Option<PendingClaim>,
    #[prost(bytes = "vec", repeated, tag = "4")]
    pub rejected_attestations: Vec<Vec<u8>>,
    #[prost(message, optional, tag = "5")]
    pub started: Option<StartedWork>,
}
#[derive(Clone, PartialEq, Message)]
pub struct HoldState {
    #[prost(message, optional, tag = "1")]
    pub terms: Option<OpenHold>,
    #[prost(bytes = "vec", tag = "2")]
    pub payer: Vec<u8>,
    #[prost(uint64, tag = "3")]
    pub remaining: u64,
    #[prost(message, repeated, tag = "4")]
    pub lines: Vec<LineState>,
    #[prost(bool, tag = "5")]
    pub cancelled: bool,
    #[prost(bool, tag = "6")]
    pub closed: bool,
}
#[derive(Clone, PartialEq, Message)]
pub struct Snapshot {
    #[prost(bytes = "vec", tag = "1")]
    pub genesis: Vec<u8>,
    #[prost(uint64, tag = "2")]
    pub height: u64,
    #[prost(message, repeated, tag = "3")]
    pub accounts: Vec<AccountState>,
    #[prost(message, repeated, tag = "4")]
    pub holds: Vec<HoldState>,
    #[prost(message, optional, tag = "5")]
    pub authority: Option<VerifierAuthority>,
}
#[derive(Clone, PartialEq, Message)]
pub struct VerifierAuthority {
    #[prost(uint64, tag = "1")]
    pub epoch: u64,
    #[prost(bytes = "vec", repeated, tag = "2")]
    pub verifiers: Vec<Vec<u8>>,
}
