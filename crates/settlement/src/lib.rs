//! Bounded draft settlement application; ordered input is not public finality.
//! No private balances, minting, transfers, daemon authority or consensus adapter.
pub mod account_totals;
pub mod custody_work;
pub mod pipeline_work;
pub mod reference_funding;
pub mod service_work;
pub mod validation_work;
pub mod wire;
use anyhow::{ensure, Context, Result};
use ed25519_dalek::{Signature, VerifyingKey};
use prost::Message;
use std::collections::{BTreeMap, BTreeSet};
use wire::{command::Action, *};

pub const MAX_TRANSACTION_BYTES: usize = 16_384;
pub const MAX_BLOCK_BYTES: usize = 1_049_600;
pub const MAX_ACCOUNTS: usize = 4096;
pub const MAX_HOLDS: usize = 1024;
const TX_DOMAIN: &[u8] = b"dainet/draft-settlement/transaction/v1\0";
const WORK_DOMAIN: &[u8] = b"dainet/draft-settlement/work-attestation/v1\0";

fn commitment(bytes: &[u8]) -> Result<()> {
    ensure!(
        bytes.len() == 32 && bytes.iter().any(|v| *v != 0),
        "invalid commitment"
    );
    Ok(())
}
fn public(bytes: &[u8]) -> Result<VerifyingKey> {
    let key = VerifyingKey::from_bytes(&bytes.try_into().context("key length")?)?;
    ensure!(!key.is_weak(), "weak key");
    Ok(key)
}
fn canonical<M: Message + Default>(bytes: &[u8], max: usize) -> Result<M> {
    ensure!(!bytes.is_empty() && bytes.len() <= max, "size bound");
    let decoded = M::decode(bytes)?;
    ensure!(decoded.encode_to_vec() == bytes, "noncanonical encoding");
    Ok(decoded)
}
pub fn transaction_signing_bytes(command: &Command) -> Vec<u8> {
    [TX_DOMAIN, &command.encode_to_vec()].concat()
}
pub fn attestation_signing_bytes(attestation: &Attestation) -> Vec<u8> {
    [WORK_DOMAIN, &attestation.encode_to_vec()].concat()
}
fn charge(line: &Line, units: u64) -> Result<u64> {
    ensure!(
        line.price_denominator != 0 && units <= line.maximum_units,
        "invalid units or denominator"
    );
    let product = u128::from(units)
        .checked_mul(u128::from(line.price_numerator))
        .context("price overflow")?;
    u64::try_from(product / u128::from(line.price_denominator)).context("charge overflow")
}
fn rejected_id(attestation: &Attestation, governed: bool) -> Vec<u8> {
    let mut a = attestation.clone();
    if governed {
        a.verification_epoch = 0;
        a.evidence.clear();
    }
    blake3::derive_key(
        "dainet/draft-settlement/rejected-attestation/v1",
        &a.encode_to_vec(),
    )
    .to_vec()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    Accepted,
    Rejected(String),
    Paid {
        intent: Vec<u8>,
        work_id: Vec<u8>,
        amount: u64,
    },
    Closed {
        intent: Vec<u8>,
        refund: u64,
    },
}
#[derive(Clone)]
pub struct Settlement {
    genesis: Genesis,
    id: Vec<u8>,
    height: u64,
    supply: u64,
    accounts: BTreeMap<Vec<u8>, AccountState>,
    holds: BTreeMap<Vec<u8>, HoldState>,
    authority: Option<VerifierAuthority>,
}
impl Settlement {
    pub fn from_genesis(bytes: &[u8]) -> Result<Self> {
        let genesis: Genesis = canonical(bytes, 262_144)?;
        ensure!((1..=2).contains(&genesis.version), "unsupported version");
        commitment(&genesis.network)?;
        ensure!(
            genesis.challenge_blocks > 0
                && genesis.challenge_blocks <= 1_000_000
                && genesis.maximum_hold_blocks <= 1_000_000
                && genesis.maximum_hold_blocks > genesis.challenge_blocks * 2,
            "invalid intervals"
        );
        ensure!(
            genesis.allocations.len() <= MAX_ACCOUNTS && genesis.policies.len() <= 16,
            "genesis bounds"
        );
        let mut accounts = BTreeMap::new();
        let mut supply = 0_u64;
        let mut previous: Option<&[u8]> = None;
        for allocation in &genesis.allocations {
            public(&allocation.account)?;
            ensure!(
                allocation.amount > 0 && previous.is_none_or(|p| p < allocation.account.as_slice()),
                "invalid sorted allocation"
            );
            previous = Some(&allocation.account);
            supply = supply
                .checked_add(allocation.amount)
                .context("supply overflow")?;
            accounts.insert(
                allocation.account.clone(),
                AccountState {
                    totals: None,
                    key: allocation.account.clone(),
                    available: allocation.amount,
                    sequence: 0,
                },
            );
        }
        previous = None;
        for policy in &genesis.policies {
            commitment(&policy.id)?;
            commitment(&policy.suite)?;
            ensure!(policy.work_class == 1, "unsupported verification class");
            ensure!(
                previous.is_none_or(|p| p < policy.id.as_slice()),
                "policies not sorted unique"
            );
            previous = Some(&policy.id);
            ensure!((4..=64).contains(&policy.verifiers.len()), "verifier size");
            let mut prior: Option<&[u8]> = None;
            for verifier in &policy.verifiers {
                public(verifier)?;
                ensure!(
                    prior.is_none_or(|p| p < verifier.as_slice()),
                    "verifiers not sorted unique"
                );
                prior = Some(verifier);
            }
        }
        Ok(Self {
            id: blake3::derive_key("dainet/draft-settlement/genesis/v1", bytes).to_vec(),
            genesis,
            height: 0,
            supply,
            accounts,
            holds: BTreeMap::new(),
            authority: None,
        })
    }
    pub fn account_states(&self) -> impl Iterator<Item = &AccountState> {
        self.accounts.values()
    }
    pub fn hold_states(&self) -> impl Iterator<Item = (&Vec<u8>, &HoldState)> {
        self.holds.iter()
    }
    pub fn genesis_id(&self) -> &[u8] {
        &self.id
    }
    pub fn height(&self) -> u64 {
        self.height
    }
    pub fn total_supply(&self) -> u64 {
        self.supply
    }
    /// No registration, fee or positive balance is required to offer work.
    pub fn available(&self, key: &[u8]) -> u64 {
        self.accounts.get(key).map_or(0, |a| a.available)
    }
    pub fn next_sequence(&self, key: &[u8]) -> Result<u64> {
        public(key)?;
        self.accounts
            .get(key)
            .map_or(0, |a| a.sequence)
            .checked_add(1)
            .context("sequence exhausted")
    }
    pub fn hold(&self, intent: &[u8]) -> Option<&HoldState> {
        self.holds.get(intent)
    }
    pub fn state_root(&self) -> Vec<u8> {
        let snapshot = Snapshot {
            genesis: self.id.clone(),
            height: self.height,
            accounts: self.accounts.values().cloned().collect(),
            holds: self.holds.values().cloned().collect(),
            authority: self.authority.clone(),
        };
        blake3::derive_key(
            "dainet/draft-settlement/state/v1",
            &snapshot.encode_to_vec(),
        )
        .to_vec()
    }
    pub fn check_conservation(&self) -> Result<()> {
        ensure!(
            self.accounts.values().all(|a| a.totals.is_none()),
            "legacy standalone ledger cannot contain lifetime totals"
        );
        let total = self
            .accounts
            .values()
            .map(|a| u128::from(a.available))
            .sum::<u128>()
            + self
                .holds
                .values()
                .map(|h| u128::from(h.remaining))
                .sum::<u128>();
        ensure!(
            total == u128::from(self.supply),
            "supply conservation violated"
        );
        Ok(())
    }
    /// Caller supplies ordering; this function cannot certify it. Invalid txs
    /// leave no sequence/state changes. Malformed blocks fail atomically.
    pub fn apply_ordered_block(&mut self, bytes: &[u8]) -> Result<Vec<Event>> {
        let block: OrderedBlock = canonical(bytes, MAX_BLOCK_BYTES)?;
        ensure!(
            block.height == self.height.checked_add(1).context("height exhausted")?,
            "nonsequential height"
        );
        ensure!(
            block.transactions.len() <= 64
                && block
                    .transactions
                    .iter()
                    .all(|t| t.len() <= MAX_TRANSACTION_BYTES),
            "block bounds"
        );
        let mut next = self.clone();
        next.height = block.height;
        let mut events = Vec::new();
        // Expiry/payment occurs before txs: disputes must arrive before settle_at.
        next.advance(&mut events)?;
        for bytes in block.transactions {
            let mut candidate = next.clone();
            match candidate.apply_transaction(&bytes) {
                Ok(()) => {
                    candidate.check_conservation()?;
                    next = candidate;
                    events.push(Event::Accepted);
                }
                Err(error) => events.push(Event::Rejected(error.to_string())),
            }
        }
        next.check_conservation()?;
        *self = next;
        Ok(events)
    }
    fn account(&mut self, key: &[u8]) -> Result<&mut AccountState> {
        if !self.accounts.contains_key(key) {
            ensure!(
                self.accounts.len() < MAX_ACCOUNTS,
                "account capacity exhausted"
            );
            self.accounts.insert(
                key.to_vec(),
                AccountState {
                    totals: None,
                    key: key.to_vec(),
                    available: 0,
                    sequence: 0,
                },
            );
        }
        Ok(self.accounts.get_mut(key).expect("inserted account"))
    }
    /// Trusted composition API, never a public RPC. The combined application
    /// derives this transition solely from its authenticated governance state.
    pub fn apply_governance_authority(
        &mut self,
        epoch: u64,
        verifiers: Vec<Vec<u8>>,
    ) -> Result<()> {
        ensure!(
            (4..=64).contains(&verifiers.len()),
            "governed verifier bounds"
        );
        for key in &verifiers {
            public(key)?;
        }
        ensure!(
            verifiers.windows(2).all(|p| p[0] < p[1]),
            "governed verifiers not sorted unique"
        );
        if let Some(current) = &self.authority {
            if epoch == current.epoch {
                ensure!(
                    verifiers == current.verifiers,
                    "same-epoch verifier replacement"
                );
                return Ok(());
            }
            ensure!(
                epoch
                    == current
                        .epoch
                        .checked_add(1)
                        .context("verifier epoch exhausted")?,
                "verifier epoch gap or rollback"
            );
        } else {
            ensure!(
                epoch == 0 && self.height == 0,
                "initial authority requires genesis"
            );
            ensure!(
                self.genesis
                    .policies
                    .iter()
                    .all(|p| p.verifiers == verifiers),
                "genesis verification authority differs from governance"
            );
        }
        self.authority = Some(VerifierAuthority { epoch, verifiers });
        Ok(())
    }
    pub fn verification_epoch(&self) -> u64 {
        self.authority.as_ref().map_or(0, |a| a.epoch)
    }
    fn verifiers(&self, id: &[u8]) -> Result<&[Vec<u8>]> {
        let policy = self.policy(id)?;
        Ok(self
            .authority
            .as_ref()
            .map_or(policy.verifiers.as_slice(), |a| a.verifiers.as_slice()))
    }
    fn policy(&self, id: &[u8]) -> Result<&VerificationPolicy> {
        self.genesis
            .policies
            .iter()
            .find(|p| p.id == id)
            .context("unsupported verification policy")
    }
    fn apply_transaction(&mut self, bytes: &[u8]) -> Result<()> {
        let transaction: Transaction = canonical(bytes, MAX_TRANSACTION_BYTES)?;
        let command = transaction.command.context("missing command")?;
        ensure!(
            command.genesis == self.id
                && command.valid_until >= self.height
                && command.valid_until - self.height <= self.genesis.maximum_hold_blocks,
            "foreign genesis or validity"
        );
        public(&command.issuer)?.verify_strict(
            &transaction_signing_bytes(&command),
            &Signature::from_slice(&transaction.signature)?,
        )?;
        ensure!(
            command.sequence == self.next_sequence(&command.issuer)?,
            "account sequence replay or gap"
        );
        match command.action.context("missing action")? {
            Action::Start(start) => self.start(&command.issuer, start)?,
            Action::Open(terms) => self.open(&command.issuer, terms)?,
            Action::Claim(certificate) => self.claim(&command.issuer, certificate)?,
            Action::Challenge(dispute) => self.challenge(&command.issuer, dispute)?,
            Action::Resolve(certificate) => self.resolve(&command.issuer, certificate)?,
            Action::Cancel(cancel) => {
                let hold = self.holds.get_mut(&cancel.intent).context("unknown hold")?;
                ensure!(
                    hold.payer == command.issuer && !hold.closed,
                    "cancel unauthorized or closed"
                );
                hold.cancelled = true;
            }
        }
        self.account(&command.issuer)?.sequence = command.sequence;
        Ok(())
    }
    fn open(&mut self, payer: &[u8], terms: OpenHold) -> Result<()> {
        commitment(&terms.intent)?;
        ensure!(
            self.holds.len() < MAX_HOLDS && !self.holds.contains_key(&terms.intent),
            "hold capacity or duplicate intent"
        );
        ensure!(
            !terms.lines.is_empty()
                && terms.lines.len() <= 16
                && (self.genesis.version == 1 || terms.lines.len() == 1),
            "line bounds"
        );
        ensure!(
            terms.claim_deadline >= self.height
                && terms.expiry > terms.claim_deadline
                && terms.expiry - terms.claim_deadline > self.genesis.challenge_blocks * 2
                && terms.expiry - self.height <= self.genesis.maximum_hold_blocks,
            "hold deadlines"
        );
        let mut line_ids = BTreeSet::new();
        let mut maximum = 0_u64;
        for line in &terms.lines {
            commitment(&line.work_id)?;
            commitment(&line.job_commitment)?;
            public(&line.payee)?;
            ensure!(
                line.payee != payer && line.maximum_units > 0 && line.price_numerator > 0,
                "self work or invalid price"
            );
            let verifiers = self.verifiers(&line.policy)?;
            ensure!(
                !verifiers.iter().any(|k| k == payer || k == &line.payee),
                "payer/payee cannot be verifier"
            );
            ensure!(
                line_ids.insert(&line.work_id)
                    && !self.holds.values().any(|h| h
                        .lines
                        .iter()
                        .any(|l| l.terms.as_ref().is_some_and(|t| t.work_id == line.work_id))),
                "duplicate business work unit"
            );
            maximum = maximum
                .checked_add(charge(line, line.maximum_units)?)
                .context("line cap overflow")?;
        }
        ensure!(
            maximum > 0 && maximum == terms.maximum_debit && self.available(payer) >= maximum,
            "unfunded or incorrect hold cap"
        );
        for line in &terms.lines {
            self.account(&line.payee)?;
        }
        self.account(payer)?.available -= maximum;
        self.holds.insert(
            terms.intent.clone(),
            HoldState {
                payer: payer.to_vec(),
                remaining: maximum,
                lines: terms
                    .lines
                    .iter()
                    .map(|l| LineState {
                        terms: Some(l.clone()),
                        settled_units: 0,
                        pending: None,
                        rejected_attestations: Vec::new(),
                        started: None,
                    })
                    .collect(),
                terms: Some(terms),
                cancelled: false,
                closed: false,
            },
        );
        Ok(())
    }
    fn start(&mut self, issuer: &[u8], start: Start) -> Result<()> {
        ensure!(
            self.genesis.version == 2,
            "ordered starts require settlement v2"
        );
        commitment(&start.intent)?;
        commitment(&start.nonce)?;
        let proposed = start.line.context("missing start line")?;
        let hold = self
            .holds
            .get_mut(&start.intent)
            .context("unknown start hold")?;
        let deadline = hold.terms.as_ref().expect("terms").claim_deadline;
        ensure!(
            !hold.closed
                && !hold.cancelled
                && self.height < deadline
                && start.claim_deadline == deadline,
            "start cancelled, closed or late"
        );
        let line = hold.lines.first_mut().context("missing funded line")?;
        ensure!(
            line.terms.as_ref() == Some(&proposed) && proposed.payee == issuer,
            "start line or provider mismatch"
        );
        ensure!(
            line.started.is_none()
                && line.pending.is_none()
                && line.settled_units == 0
                && line.rejected_attestations.is_empty(),
            "work already started or used"
        );
        line.started = Some(StartedWork {
            nonce: start.nonce,
            height: self.height,
        });
        Ok(())
    }
    fn certificate(&self, certificate: &Certificate) -> Result<(Attestation, Line)> {
        let a = certificate
            .attestation
            .as_ref()
            .context("missing attestation")?;
        ensure!(
            a.genesis == self.id
                && a.verification_epoch == self.verification_epoch()
                && (a.decision == 1 || a.decision == 2),
            "attestation scope"
        );
        commitment(&a.result)?;
        commitment(&a.evidence)?;
        let hold = self.holds.get(&a.intent).context("unknown hold")?;
        ensure!(!hold.closed, "closed hold");
        let line = hold
            .lines
            .iter()
            .find_map(|l| l.terms.as_ref().filter(|t| t.work_id == a.work_id))
            .context("unknown work unit")?;
        ensure!(a.cumulative_units <= line.maximum_units, "unit cap");
        let verifiers = self.verifiers(&line.policy)?;
        let quorum = verifiers.len() * 2 / 3 + 1;
        ensure!(
            certificate.votes.len() >= quorum && certificate.votes.len() <= verifiers.len(),
            "independent verification quorum missing"
        );
        let mut previous: Option<&[u8]> = None;
        for vote in &certificate.votes {
            ensure!(
                verifiers.contains(&vote.key)
                    && vote.key != hold.payer
                    && vote.key != line.payee
                    && previous.is_none_or(|p| p < vote.key.as_slice()),
                "unauthorized, duplicate or unsorted verifier"
            );
            previous = Some(&vote.key);
            public(&vote.key)?.verify_strict(
                &attestation_signing_bytes(a),
                &Signature::from_slice(&vote.signature)?,
            )?;
        }
        Ok((a.clone(), line.clone()))
    }
    fn claim(&mut self, issuer: &[u8], certificate: Certificate) -> Result<()> {
        let (a, terms) = self.certificate(&certificate)?;
        ensure!(
            a.decision == 1 && a.dispute.is_empty() && issuer == terms.payee,
            "claim authorization"
        );
        let hold = self.holds.get_mut(&a.intent).expect("verified hold");
        ensure!(
            (self.genesis.version == 2 || !hold.cancelled)
                && self.height <= hold.terms.as_ref().expect("terms").claim_deadline,
            "claim cancelled or late"
        );
        let line = hold
            .lines
            .iter_mut()
            .find(|l| l.terms.as_ref().expect("terms").work_id == a.work_id)
            .expect("verified line");
        ensure!(
            self.genesis.version == 1 || (line.started.is_some() && line.settled_units == 0),
            "v2 claim requires one started, unsettled job"
        );
        ensure!(
            a.cumulative_units > line.settled_units,
            "already settled work"
        );
        let attestation_id = rejected_id(&a, self.authority.is_some());
        ensure!(
            line.rejected_attestations.len() < 64
                && !line.rejected_attestations.contains(&attestation_id),
            "rejected work or dispute history capacity"
        );
        if let Some(pending) = &mut line.pending {
            if pending
                .certificate
                .as_ref()
                .and_then(|c| c.attestation.as_ref())
                == certificate.attestation.as_ref()
            {
                return Ok(());
            }
            ensure!(
                pending.dispute.is_empty()
                    && self.height < pending.settle_at
                    && pending
                        .certificate
                        .as_ref()
                        .expect("certificate")
                        .attestation
                        .as_ref()
                        .expect("attestation")
                        .dispute
                        .is_empty(),
                "already disputed claim"
            );
            pending.dispute = blake3::derive_key(
                "dainet/draft-settlement/conflicting-certificate/v1",
                &certificate.encode_to_vec(),
            )
            .to_vec();
            pending.resolve_after = self
                .height
                .checked_add(self.genesis.challenge_blocks)
                .context("height overflow")?;
            return Ok(());
        }
        line.pending = Some(PendingClaim {
            certificate: Some(certificate),
            settle_at: self
                .height
                .checked_add(self.genesis.challenge_blocks)
                .context("height overflow")?,
            dispute: Vec::new(),
            resolve_after: 0,
        });
        Ok(())
    }
    fn challenge(&mut self, issuer: &[u8], dispute: Dispute) -> Result<()> {
        commitment(&dispute.evidence)?;
        let hold = self.holds.get(&dispute.intent).context("unknown hold")?;
        ensure!(!hold.closed, "closed hold");
        let line = hold
            .lines
            .iter()
            .find(|l| l.terms.as_ref().expect("terms").work_id == dispute.work_id)
            .context("unknown work unit")?;
        let terms = line.terms.as_ref().expect("terms");
        ensure!(
            issuer == hold.payer
                || issuer == terms.payee
                || self.verifiers(&terms.policy)?.iter().any(|v| v == issuer),
            "unrelated challenger"
        );
        let hold = self.holds.get_mut(&dispute.intent).expect("checked hold");
        let pending = hold
            .lines
            .iter_mut()
            .find(|l| l.terms.as_ref().expect("terms").work_id == dispute.work_id)
            .expect("checked line")
            .pending
            .as_mut()
            .context("no pending claim")?;
        ensure!(
            pending.dispute.is_empty()
                && self.height < pending.settle_at
                && pending
                    .certificate
                    .as_ref()
                    .expect("certificate")
                    .attestation
                    .as_ref()
                    .expect("attestation")
                    .dispute
                    .is_empty(),
            "challenge duplicate or late"
        );
        pending.dispute = dispute.evidence;
        pending.resolve_after = self
            .height
            .checked_add(self.genesis.challenge_blocks)
            .context("height overflow")?;
        Ok(())
    }
    fn resolve(&mut self, issuer: &[u8], certificate: Certificate) -> Result<()> {
        let (a, terms) = self.certificate(&certificate)?;
        ensure!(
            self.verifiers(&terms.policy)?.iter().any(|k| k == issuer),
            "resolution issuer not verifier"
        );
        let hold = self.holds.get_mut(&a.intent).expect("verified hold");
        let line = hold
            .lines
            .iter_mut()
            .find(|l| l.terms.as_ref().expect("terms").work_id == a.work_id)
            .expect("verified line");
        let pending = line.pending.as_mut().context("no pending claim")?;
        let original = pending
            .certificate
            .as_ref()
            .expect("certificate")
            .attestation
            .as_ref()
            .expect("attestation");
        ensure!(
            !pending.dispute.is_empty()
                && a.dispute == pending.dispute
                && self.height >= pending.resolve_after
                && a.cumulative_units == original.cumulative_units
                && a.result == original.result,
            "resolution scope or review interval"
        );
        if a.decision == 2 {
            ensure!(
                line.rejected_attestations.len() < 64,
                "dispute history capacity"
            );
            line.rejected_attestations
                .push(rejected_id(original, self.authority.is_some()));
            line.pending = None;
        } else {
            pending.certificate = Some(certificate);
            pending.dispute.clear();
            // Already reviewed; payment at next ordered height, before any new challenge.
            pending.settle_at = self.height.checked_add(1).context("height overflow")?;
        }
        Ok(())
    }
    fn advance(&mut self, events: &mut Vec<Event>) -> Result<()> {
        for (intent, hold) in &mut self.holds {
            if hold.closed {
                continue;
            }
            let expiry = hold.terms.as_ref().expect("terms").expiry;
            if self.height < expiry {
                for line in &mut hold.lines {
                    let Some(pending) = &line.pending else {
                        continue;
                    };
                    if !pending.dispute.is_empty() || self.height < pending.settle_at {
                        continue;
                    }
                    let units = pending
                        .certificate
                        .as_ref()
                        .expect("certificate")
                        .attestation
                        .as_ref()
                        .expect("attestation")
                        .cumulative_units;
                    let terms = line.terms.as_ref().expect("terms");
                    let amount = charge(terms, units)?
                        .checked_sub(charge(terms, line.settled_units)?)
                        .context("nonmonotonic settlement")?;
                    hold.remaining = hold
                        .remaining
                        .checked_sub(amount)
                        .context("hold underflow")?;
                    let account = self
                        .accounts
                        .get_mut(&terms.payee)
                        .expect("reserved payee account");
                    account.available = account
                        .available
                        .checked_add(amount)
                        .context("balance overflow")?;
                    line.settled_units = units;
                    line.pending = None;
                    events.push(Event::Paid {
                        intent: intent.clone(),
                        work_id: terms.work_id.clone(),
                        amount,
                    });
                }
            }
            if self.height >= expiry
                || (hold.cancelled
                    && hold.lines.iter().all(|l| {
                        l.pending.is_none()
                            && (self.genesis.version == 1
                                || l.started.is_none()
                                || l.settled_units > 0
                                || self.height > hold.terms.as_ref().expect("terms").claim_deadline)
                    }))
            {
                let refund = hold.remaining;
                let account = self.accounts.get_mut(&hold.payer).expect("payer");
                account.available = account
                    .available
                    .checked_add(refund)
                    .context("refund overflow")?;
                hold.remaining = 0;
                hold.closed = true;
                // Preserve disputed/pending evidence for ordered replay/audit. Closed holds cannot pay.
                events.push(Event::Closed {
                    intent: intent.clone(),
                    refund,
                });
            }
        }
        Ok(())
    }
}
