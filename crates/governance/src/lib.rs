//! Deterministic draft governance application. Ordered input is NOT finality.
//!
//! No daemon, scheduler or production profile accepts this module's output as an
//! authorization. A real consensus adapter must establish ordering, validator
//! update timing, durable commitment and client proof verification independently.
pub mod journal;
pub mod wire;

use anyhow::{ensure, Context, Result};
use ed25519_dalek::{Signature, VerifyingKey};
use prost::Message;
use std::collections::{BTreeMap, BTreeSet};
use wire::{command::Action, proposal::Change, *};

pub const MAX_TRANSACTION_BYTES: usize = 4096;
pub const MAX_TRANSACTIONS_PER_BLOCK: usize = 64;
pub const MAX_BLOCK_BYTES: usize = 270_336;
pub const APPLICATION_VERSION: u32 = 1;
const MAX_INTERVAL: u64 = 1_000_000;
const TX_DOMAIN: &[u8] = b"dainet/draft-governance/transaction/v1\0";
const CONSENT_DOMAIN: &[u8] = b"dainet/draft-governance/candidate-consent/v1\0";

fn hash(domain: &str, bytes: &[u8]) -> Vec<u8> {
    blake3::derive_key(domain, bytes).to_vec()
}
fn commitment(value: &[u8]) -> Result<()> {
    ensure!(
        value.len() == 32 && value.iter().any(|b| *b != 0),
        "invalid commitment"
    );
    Ok(())
}
fn public(value: &[u8]) -> Result<VerifyingKey> {
    let bytes: [u8; 32] = value.try_into().context("public key length")?;
    let key = VerifyingKey::from_bytes(&bytes)?;
    ensure!(!key.is_weak(), "weak public key");
    Ok(key)
}
fn validate_members(members: &[Member], policy: &Policy) -> Result<()> {
    ensure!(
        members.len() >= policy.min_members as usize
            && members.len() <= policy.max_members as usize,
        "committee size outside policy"
    );
    let mut operators = BTreeSet::new();
    let mut previous: Option<&[u8]> = None;
    for member in members {
        public(&member.key)?;
        commitment(&member.operator)?;
        ensure!(operators.insert(&member.operator), "duplicate operator");
        if let Some(prior) = previous {
            ensure!(
                prior < member.key.as_slice(),
                "members must have sorted unique keys"
            );
        }
        previous = Some(&member.key);
    }
    Ok(())
}
fn canonical<M: Message + Default>(bytes: &[u8], limit: usize) -> Result<M> {
    ensure!(
        !bytes.is_empty() && bytes.len() <= limit,
        "encoded size exceeds limit"
    );
    let message = M::decode(bytes)?;
    ensure!(message.encode_to_vec() == bytes, "noncanonical encoding");
    Ok(message)
}

/// Signing helpers expose no finality capability. Callers manage separate keys.
pub fn transaction_signing_bytes(command: &Command) -> Vec<u8> {
    [TX_DOMAIN, &command.encode_to_vec()].concat()
}
pub fn candidate_signing_bytes(command: &Command) -> Vec<u8> {
    [CONSENT_DOMAIN, &command.encode_to_vec()].concat()
}
pub fn proposal_id(command: &Command) -> Vec<u8> {
    hash(
        "dainet/draft-governance/proposal/v1",
        &command.encode_to_vec(),
    )
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    Proposed(Vec<u8>),
    Voted(Vec<u8>),
    Rejected(String),
    Expired(Vec<u8>),
    Invalidated(Vec<u8>),
    CommitteeChanged { proposal: Vec<u8>, epoch: u64 },
    UpgradeActivated(Vec<u8>),
    WorkPolicyActivated(Vec<u8>),
}

#[derive(Clone)]
pub struct Governance {
    genesis: Genesis,
    genesis_id: Vec<u8>,
    height: u64,
    epoch: u64,
    members: Vec<Member>,
    sequences: BTreeMap<Vec<u8>, u64>,
    proposals: BTreeMap<Vec<u8>, Pending>,
    upgrade: Option<Upgrade>,
    work_policies: BTreeMap<Vec<u8>, WorkPolicyApproval>,
}
impl Governance {
    pub fn from_genesis(bytes: &[u8]) -> Result<Self> {
        let genesis: Genesis = canonical(bytes, 16_384)?;
        ensure!(
            (1..=2).contains(&genesis.version),
            "unsupported governance version"
        );
        commitment(&genesis.network)?;
        let policy = genesis
            .policy
            .as_ref()
            .context("missing governance policy")?;
        ensure!(
            policy.min_members >= 4
                && policy.max_members <= 64
                && policy.min_members <= policy.max_members,
            "invalid committee bounds"
        );
        ensure!(
            [
                policy.review_blocks,
                policy.voting_blocks,
                policy.activation_delay_blocks
            ]
            .iter()
            .all(|n| (1..=MAX_INTERVAL).contains(n)),
            "invalid review, voting or activation interval"
        );
        validate_members(&genesis.members, policy)?;
        Ok(Self {
            genesis_id: hash("dainet/draft-governance/genesis/v1", bytes),
            members: genesis.members.clone(),
            genesis,
            height: 0,
            epoch: 0,
            sequences: BTreeMap::new(),
            proposals: BTreeMap::new(),
            upgrade: None,
            work_policies: BTreeMap::new(),
        })
    }
    pub fn height(&self) -> u64 {
        self.height
    }
    pub fn epoch(&self) -> u64 {
        self.epoch
    }
    pub fn genesis_id(&self) -> &[u8] {
        &self.genesis_id
    }
    pub fn members(&self) -> &[Member] {
        &self.members
    }
    pub fn proposals(&self) -> impl Iterator<Item = &Pending> {
        self.proposals.values()
    }
    pub fn upgrade(&self) -> Option<&Upgrade> {
        self.upgrade.as_ref()
    }
    pub fn work_policy(&self, id: &[u8]) -> Option<&WorkPolicyApproval> {
        self.work_policies.get(id)
    }
    pub fn next_sequence(&self, key: &[u8]) -> Result<u64> {
        ensure!(
            self.members.iter().any(|m| m.key == key),
            "not a current validator"
        );
        self.sequences
            .get(key)
            .copied()
            .unwrap_or(0)
            .checked_add(1)
            .context("sequence exhausted")
    }
    pub fn quorum(&self) -> usize {
        (self.members.len() * 2) / 3 + 1
    }
    pub fn committee_id(&self) -> Vec<u8> {
        let state = Snapshot {
            genesis: self.genesis_id.clone(),
            epoch: self.epoch,
            members: self.members.clone(),
            ..Default::default()
        };
        hash(
            "dainet/draft-governance/committee/v1",
            &state.encode_to_vec(),
        )
    }
    /// Complete local persistence image, not a quorum certificate or trust root.
    pub fn local_checkpoint(&self) -> Vec<u8> {
        let state = Snapshot {
            genesis: self.genesis_id.clone(),
            height: self.height,
            epoch: self.epoch,
            members: self.members.clone(),
            sequences: self
                .sequences
                .iter()
                .map(|(key, sequence)| Sequence {
                    key: key.clone(),
                    sequence: *sequence,
                })
                .collect(),
            proposals: self.proposals.values().cloned().collect(),
            upgrade: self.upgrade.clone(),
            work_policies: self.work_policies.values().cloned().collect(),
        };
        state.encode_to_vec()
    }
    pub fn state_root(&self) -> Vec<u8> {
        hash("dainet/draft-governance/state/v1", &self.local_checkpoint())
    }
    /// Restore only against an independently supplied expected commitment.
    /// The caller is responsible for its authority; this grants no finality.
    pub fn restore_local_checkpoint(&self, bytes: &[u8], expected: &[u8]) -> Result<Self> {
        ensure!(
            expected.len() == 32 && hash("dainet/draft-governance/state/v1", bytes) == expected,
            "governance checkpoint commitment mismatch"
        );
        let state: Snapshot = canonical(bytes, 8 * 1024 * 1024)?;
        ensure!(
            state.genesis == self.genesis_id,
            "governance checkpoint genesis"
        );
        validate_members(&state.members, self.policy())?;
        ensure!(
            state.proposals.len() <= 64 && state.work_policies.len() <= 64,
            "governance checkpoint capacity"
        );
        for pending in &state.proposals {
            ensure!(
                pending
                    .proposal
                    .as_ref()
                    .is_some_and(|p| p.change.is_some())
                    && pending.votes.len() <= self.policy().max_members as usize,
                "governance checkpoint proposal"
            );
        }
        let mut next = self.clone();
        next.height = state.height;
        next.epoch = state.epoch;
        next.members = state.members;
        next.sequences = state
            .sequences
            .into_iter()
            .map(|s| (s.key, s.sequence))
            .collect();
        next.proposals = state
            .proposals
            .into_iter()
            .map(|p| (p.id.clone(), p))
            .collect();
        next.upgrade = state.upgrade;
        next.work_policies = state
            .work_policies
            .into_iter()
            .map(|p| (p.policy_id.clone(), p))
            .collect();
        ensure!(
            next.local_checkpoint() == bytes,
            "governance checkpoint ordering"
        );
        Ok(next)
    }
    fn policy(&self) -> &Policy {
        self.genesis.policy.as_ref().expect("validated genesis")
    }

    /// Deterministically evaluate an ordered block. This does not verify where the
    /// order came from. Invalid transactions have no effect, including sequence;
    /// malformed blocks/unsupported upgrades leave the entire state unchanged.
    pub fn apply_ordered_block(&mut self, bytes: &[u8]) -> Result<Vec<Event>> {
        let block: OrderedBlock = canonical(bytes, MAX_BLOCK_BYTES)?;
        ensure!(
            block.height == self.height.checked_add(1).context("height exhausted")?,
            "nonsequential block"
        );
        ensure!(
            block.height <= i64::MAX as u64,
            "height outside durable range"
        );
        ensure!(
            block.transactions.len() <= MAX_TRANSACTIONS_PER_BLOCK,
            "too many transactions"
        );
        let mut next = self.clone();
        next.height = block.height;
        let mut events = next.activate()?;
        for bytes in block.transactions {
            // verify/validate entirely before mutation; reject bounded invalid input.
            match next.accept(&bytes) {
                Ok(event) => events.push(event),
                Err(error) => events.push(Event::Rejected(error.to_string())),
            }
        }
        *self = next;
        Ok(events)
    }

    fn accept(&mut self, bytes: &[u8]) -> Result<Event> {
        let tx: Transaction = canonical(bytes, MAX_TRANSACTION_BYTES)?;
        let command = tx.command.as_ref().context("missing command")?;
        ensure!(
            command.version == self.genesis.version && command.genesis_id == self.genesis_id,
            "wrong version or genesis"
        );
        ensure!(
            command.epoch == self.epoch && command.committee_id == self.committee_id(),
            "stale committee"
        );
        ensure!(
            command.valid_from <= self.height
                && self.height <= command.valid_until
                && command.valid_from > 0
                && command.valid_until >= command.valid_from
                && command.valid_until - command.valid_from <= MAX_INTERVAL,
            "expired or invalid command interval"
        );
        ensure!(
            command.sequence == self.next_sequence(&command.issuer)?,
            "invalid sequence"
        );
        public(&command.issuer)?.verify_strict(
            &transaction_signing_bytes(command),
            &Signature::from_slice(&tx.signature)?,
        )?;
        let event = match command.action.as_ref().context("missing action")? {
            Action::Propose(proposal) => {
                ensure!(self.proposals.len() < 64, "proposal capacity reached");
                ensure!(
                    !self
                        .proposals
                        .values()
                        .any(|p| p.proposer == command.issuer),
                    "proposer already has a pending proposal"
                );
                self.validate_change(proposal.change.as_ref().context("missing change")?)?;
                let candidate = match &proposal.change {
                    Some(Change::Membership(change)) => change.add.as_ref(),
                    _ => None,
                };
                if let Some(candidate) = candidate {
                    public(&candidate.key)?.verify_strict(
                        &candidate_signing_bytes(command),
                        &Signature::from_slice(&tx.candidate_consent)?,
                    )?;
                } else {
                    ensure!(
                        tx.candidate_consent.is_empty(),
                        "unexpected candidate consent"
                    );
                }
                let vote_start = self
                    .height
                    .checked_add(self.policy().review_blocks)
                    .context("height overflow")?;
                let vote_end = vote_start
                    .checked_add(self.policy().voting_blocks)
                    .context("height overflow")?;
                let activation = vote_end
                    .checked_add(self.policy().activation_delay_blocks)
                    .context("height overflow")?;
                ensure!(
                    activation <= i64::MAX as u64,
                    "activation outside durable range"
                );
                let id = proposal_id(command);
                ensure!(!self.proposals.contains_key(&id), "duplicate proposal");
                self.proposals.insert(
                    id.clone(),
                    Pending {
                        id: id.clone(),
                        proposer: command.issuer.clone(),
                        proposal: Some(proposal.clone()),
                        vote_start,
                        vote_end,
                        activation,
                        votes: vec![],
                    },
                );
                Event::Proposed(id)
            }
            Action::Vote(vote) => {
                ensure!(
                    tx.candidate_consent.is_empty(),
                    "unexpected candidate consent"
                );
                commitment(&vote.proposal_id)?;
                let pending = self
                    .proposals
                    .get_mut(&vote.proposal_id)
                    .context("unknown proposal")?;
                ensure!(
                    pending.vote_start <= self.height && self.height < pending.vote_end,
                    "voting outside review window"
                );
                if let Some(Change::Membership(change)) =
                    &pending.proposal.as_ref().expect("valid proposal").change
                {
                    ensure!(
                        change.remove != command.issuer,
                        "affected member cannot vote on its own replacement/removal"
                    );
                }
                ensure!(
                    !pending.votes.iter().any(|v| v.voter == command.issuer),
                    "duplicate or changed vote"
                );
                pending.votes.push(Ballot {
                    voter: command.issuer.clone(),
                    approve: vote.approve,
                });
                pending.votes.sort_by(|a, b| a.voter.cmp(&b.voter));
                Event::Voted(vote.proposal_id.clone())
            }
        };
        self.sequences
            .insert(command.issuer.clone(), command.sequence);
        Ok(event)
    }

    fn proposed_members(&self, change: &MembershipChange) -> Result<Vec<Member>> {
        commitment(&change.evidence)?;
        ensure!(
            !change.remove.is_empty() || change.add.is_some(),
            "empty membership change"
        );
        let mut members = self.members.clone();
        if !change.remove.is_empty() {
            ensure!(
                members.iter().any(|m| m.key == change.remove),
                "removed member absent"
            );
            members.retain(|m| m.key != change.remove);
        }
        if let Some(member) = &change.add {
            ensure!(
                !self.members.iter().any(|m| m.key == member.key),
                "candidate already a member"
            );
            members.push(member.clone());
        }
        members.sort_by(|a, b| a.key.cmp(&b.key));
        validate_members(&members, self.policy())?;
        Ok(members)
    }
    fn validate_change(&self, change: &Change) -> Result<()> {
        match change {
            Change::WorkPolicy(policy) => {
                ensure!(
                    self.genesis.version == 2,
                    "work policies require governance v2"
                );
                commitment(&policy.policy_id)?;
                commitment(&policy.specification_root)?;
                let previous = self.work_policies.get(&policy.policy_id);
                ensure!(
                    policy.revision
                        == previous
                            .map_or(0, |p| p.revision)
                            .checked_add(1)
                            .context("policy revision exhausted")?,
                    "policy revision must be next"
                );
                ensure!(
                    previous.is_some() || (policy.enabled && self.work_policies.len() < 64),
                    "unknown retirement or policy capacity"
                );
                if !policy.enabled {
                    ensure!(
                        previous.is_some_and(
                            |p| p.enabled && p.specification_root == policy.specification_root
                        ),
                        "retirement must retain active specification"
                    );
                }
            }
            Change::Membership(change) => {
                self.proposed_members(change)?;
            }
            Change::Upgrade(upgrade) => {
                commitment(&upgrade.artifact_root)?;
                commitment(&upgrade.specification_root)?;
                ensure!(
                    upgrade.release_sequence
                        > self.upgrade.as_ref().map_or(0, |u| u.release_sequence),
                    "release sequence must increase"
                );
                ensure!(
                    upgrade.minimum_application_version
                        >= self
                            .upgrade
                            .as_ref()
                            .map_or(1, |u| u.minimum_application_version),
                    "application version cannot decrease"
                );
            }
        }
        Ok(())
    }
    fn activate(&mut self) -> Result<Vec<Event>> {
        let mut events = vec![];
        let ids: Vec<_> = self.proposals.keys().cloned().collect();
        for id in ids {
            let pending = self.proposals.get(&id).expect("proposal present").clone();
            if self.height < pending.vote_end {
                continue;
            }
            let yes = pending.votes.iter().filter(|v| v.approve).count();
            if yes < self.quorum() {
                self.proposals.remove(&id);
                events.push(Event::Expired(id));
                continue;
            }
            if self.height < pending.activation {
                continue;
            }
            let proposal = pending.proposal.as_ref().expect("valid proposal");
            let change = proposal.change.as_ref().expect("valid change");
            if self.validate_change(change).is_err() {
                self.proposals.remove(&id);
                events.push(Event::Invalidated(id));
                continue;
            }
            match change {
                Change::WorkPolicy(policy) => {
                    self.work_policies
                        .insert(policy.policy_id.clone(), policy.clone());
                    self.proposals.remove(&id);
                    events.push(Event::WorkPolicyActivated(id));
                }
                Change::Membership(change) => {
                    self.members = self.proposed_members(change)?;
                    self.epoch = self.epoch.checked_add(1).context("epoch exhausted")?;
                    self.sequences.clear();
                    self.proposals.remove(&id);
                    events.push(Event::CommitteeChanged {
                        proposal: id,
                        epoch: self.epoch,
                    });
                    // Old-committee votes must never carry into a new committee.
                    events.extend(self.proposals.keys().cloned().map(Event::Invalidated));
                    self.proposals.clear();
                    break;
                }
                Change::Upgrade(upgrade) => {
                    ensure!(
                        upgrade.minimum_application_version <= APPLICATION_VERSION,
                        "upgrade required before governance activation"
                    );
                    self.upgrade = Some(upgrade.clone());
                    self.proposals.remove(&id);
                    events.push(Event::UpgradeActivated(id));
                }
            }
        }
        Ok(events)
    }
}
