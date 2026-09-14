//! Bounded transcript validation for the pinned SmolLM2 CPU reference adapter.
//!
//! This validates observed events, not actual computation. A caller must execute
//! an independent broker job and compare its result under an explicit policy.
//! Decode incoming frames canonically before `push`: an already decoded `Event`
//! cannot reveal discarded unknown wire fields or invalid UTF-8 from raw bytes.
use crate::runtime::Event;
use anyhow::{ensure, Context, Result};
use prost::Message;

const VOCABULARY: u32 = 49_152;
const EOS: u32 = 2;
const CONTEXT: u32 = 512;
const MAX_OUTPUT_BYTES: usize = 65_536;

/// A successfully completed, structurally validated reference transcript.
/// Construction is private; this type is not a work certificate or finality proof.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReferenceResult {
    job_commitment: [u8; 32],
    input_tokens: u32,
    token_ids: Vec<u32>,
    text: String,
    finish_reason: FinishReason,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FinishReason {
    Eos = 1,
    Length = 2,
}
#[derive(Clone, PartialEq, Message)]
struct CommittedResult {
    #[prost(uint32, tag = "1")]
    version: u32,
    #[prost(bytes = "vec", tag = "2")]
    job: Vec<u8>,
    #[prost(uint32, tag = "3")]
    input_tokens: u32,
    #[prost(uint32, repeated, packed = "true", tag = "4")]
    token_ids: Vec<u32>,
    #[prost(string, tag = "5")]
    text: String,
    #[prost(uint32, tag = "6")]
    finish_reason: u32,
}
impl ReferenceResult {
    pub fn commitment(&self) -> [u8; 32] {
        let value = CommittedResult {
            version: 1,
            job: self.job_commitment.to_vec(),
            input_tokens: self.input_tokens,
            token_ids: self.token_ids.clone(),
            text: self.text.clone(),
            finish_reason: self.finish_reason as u32,
        };
        blake3::derive_key("dainet/smollm2-reference-result/v1", &value.encode_to_vec())
    }
    pub fn generated_tokens(&self) -> u32 {
        // Construction enforces at most 32 tokens.
        self.token_ids.len() as u32
    }
    pub fn input_tokens(&self) -> u32 {
        self.input_tokens
    }
    pub fn text(&self) -> &str {
        &self.text
    }
    pub fn token_ids(&self) -> &[u32] {
        &self.token_ids
    }
    pub fn matches(&self, other: &Self) -> bool {
        self == other
    }
}

/// Any invalid push permanently invalidates this collector, including pushes
/// following completion. Dropped/truncated streams cannot produce a result.
pub struct Collector {
    job_id: String,
    job_commitment: [u8; 32],
    max_tokens: u32,
    max_output_bytes: usize,
    observed_bytes: usize,
    input_tokens: Option<u32>,
    token_ids: Vec<u32>,
    text: String,
    complete: bool,
    failed: bool,
}
impl Collector {
    pub fn new(
        job_id: &str,
        job_commitment: [u8; 32],
        max_tokens: u32,
        max_output_bytes: usize,
    ) -> Result<Self> {
        ensure!(
            job_id.len() == 32
                && job_id
                    .bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)),
            "invalid reference job id"
        );
        ensure!(
            job_commitment.iter().any(|v| *v != 0),
            "missing reference job commitment"
        );
        ensure!(
            (1..=32).contains(&max_tokens) && (1..=MAX_OUTPUT_BYTES).contains(&max_output_bytes),
            "invalid reference output limits"
        );
        Ok(Self {
            job_id: job_id.to_owned(),
            job_commitment,
            max_tokens,
            max_output_bytes,
            observed_bytes: 0,
            input_tokens: None,
            token_ids: Vec::with_capacity(max_tokens as usize),
            text: String::new(),
            complete: false,
            failed: false,
        })
    }
    pub fn push(&mut self, event: &Event) -> Result<()> {
        ensure!(!self.failed, "reference collector already failed");
        // Mark first, so every early return below remains fail closed.
        self.failed = true;
        self.accept(event)?;
        self.failed = false;
        Ok(())
    }
    fn accept(&mut self, event: &Event) -> Result<()> {
        ensure!(!self.complete, "event after reference completion");
        ensure!(
            event.version == 1 && event.job_id == self.job_id,
            "reference event scope mismatch"
        );
        ensure!(
            event.error.is_empty() && event.activation.is_empty() && event.receipt.is_empty(),
            "reference event contains forbidden evidence or error"
        );
        ensure!(matches!(event.kind, 1 | 2), "invalid reference event kind");
        self.observed_bytes = self
            .observed_bytes
            .checked_add(event.encoded_len())
            .context("reference output size overflow")?;
        ensure!(
            self.observed_bytes <= self.max_output_bytes,
            "reference output byte limit"
        );
        ensure!(
            event.input_tokens > 0
                && event.input_tokens <= CONTEXT - self.max_tokens
                && self
                    .input_tokens
                    .is_none_or(|count| count == event.input_tokens),
            "reference input count mismatch or context overflow"
        );
        match event.kind {
            1 => {
                ensure!(
                    self.token_ids.last() != Some(&EOS),
                    "reference token after EOS"
                );
                ensure!(
                    self.token_ids.len() < self.max_tokens as usize
                        && event.generated_tokens == self.token_ids.len() as u32 + 1
                        && event.token_id < VOCABULARY,
                    "reference token count or vocabulary mismatch"
                );
                self.input_tokens = Some(event.input_tokens);
                self.token_ids.push(event.token_id);
                self.text.push_str(&event.text);
            }
            2 => {
                ensure!(
                    event.token_id == 0 && event.text.is_empty(),
                    "reference completion contains token fields"
                );
                ensure!(
                    !self.token_ids.is_empty()
                        && event.generated_tokens == self.token_ids.len() as u32
                        && (self.token_ids.last() == Some(&EOS)
                            || event.generated_tokens == self.max_tokens),
                    "reference completion missing tokens or premature"
                );
                self.complete = true;
            }
            _ => unreachable!("validated event kind"),
        }
        Ok(())
    }
    pub fn finish(self) -> Result<ReferenceResult> {
        ensure!(
            !self.failed && self.complete,
            "reference transcript failed or incomplete"
        );
        let finish_reason = if self.token_ids.last() == Some(&EOS) {
            FinishReason::Eos
        } else {
            FinishReason::Length
        };
        Ok(ReferenceResult {
            job_commitment: self.job_commitment,
            input_tokens: self.input_tokens.context("missing reference input count")?,
            token_ids: self.token_ids,
            text: self.text,
            finish_reason,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const JOB: &str = "0123456789abcdef0123456789abcdef";
    fn collector(max_tokens: u32) -> Collector {
        Collector::new(JOB, [7; 32], max_tokens, MAX_OUTPUT_BYTES).unwrap()
    }
    fn token(index: u32, id: u32, text: &str) -> Event {
        Event {
            version: 1,
            job_id: JOB.into(),
            kind: 1,
            token_id: id,
            text: text.into(),
            generated_tokens: index,
            input_tokens: 48,
            elapsed_ms: u64::from(index) * 100,
            ..Default::default()
        }
    }
    fn complete(count: u32) -> Event {
        Event {
            kind: 2,
            token_id: 0,
            text: String::new(),
            ..token(count, 0, "")
        }
    }
    fn collect(events: &[Event], max_tokens: u32) -> Result<ReferenceResult> {
        let mut value = collector(max_tokens);
        for event in events {
            value.push(event)?;
        }
        value.finish()
    }
    fn sticky(event: Event, max_tokens: u32) {
        let mut value = collector(max_tokens);
        assert!(value.push(&event).is_err());
        assert!(value.push(&token(1, EOS, "")).is_err());
        assert!(value.finish().is_err());
    }
    #[test]
    fn eos_and_length_completion_bind_exact_result_but_not_run_timing() {
        let events = [
            token(1, 42, "Par"),
            token(2, 43, "is 🗼"),
            token(3, EOS, ""),
            complete(3),
        ];
        let expected = collect(&events, 32).unwrap();
        assert_eq!(expected.text(), "Paris 🗼");
        assert_eq!(expected.token_ids(), &[42, 43, EOS]);
        assert_eq!(expected.generated_tokens(), 3);
        assert_eq!(expected.input_tokens(), 48);
        let mut rerun = Collector::new(
            "abcdef0123456789abcdef0123456789",
            [7; 32],
            32,
            MAX_OUTPUT_BYTES,
        )
        .unwrap();
        for mut event in events.clone() {
            event.job_id = "abcdef0123456789abcdef0123456789".into();
            event.elapsed_ms = 999_999;
            rerun.push(&event).unwrap();
        }
        let actual = rerun.finish().unwrap();
        assert!(expected.matches(&actual));
        assert_eq!(expected.commitment(), actual.commitment());
        let length = collect(&[token(1, 42, "hi"), complete(1)], 1).unwrap();
        let eos = collect(&[token(1, EOS, "hi"), complete(1)], 1).unwrap();
        assert!(!length.matches(&eos));
        assert_ne!(length.commitment(), eos.commitment());
        let mut different_job = Collector::new(JOB, [8; 32], 1, MAX_OUTPUT_BYTES).unwrap();
        different_job.push(&token(1, 42, "hi")).unwrap();
        different_job.push(&complete(1)).unwrap();
        assert_ne!(
            length.commitment(),
            different_job.finish().unwrap().commitment()
        );
        let changed_text = collect(&[token(1, 42, "Hi"), complete(1)], 1).unwrap();
        assert_ne!(length.commitment(), changed_text.commitment());
    }
    #[test]
    fn constructor_limits_and_context_fail_closed() {
        for id in ["", "x", "0123456789ABCDEF0123456789ABCDEF"] {
            assert!(Collector::new(id, [7; 32], 1, 1024).is_err());
        }
        assert!(Collector::new(JOB, [0; 32], 1, 1024).is_err());
        for maximum in [0, 33, u32::MAX] {
            assert!(Collector::new(JOB, [7; 32], maximum, 1024).is_err());
        }
        for maximum in [0, MAX_OUTPUT_BYTES + 1, usize::MAX] {
            assert!(Collector::new(JOB, [7; 32], 1, maximum).is_err());
        }
        for input in [0, 481, u32::MAX] {
            let mut event = token(1, EOS, "");
            event.input_tokens = input;
            sticky(event, 32);
        }
        let mut event = token(1, EOS, "");
        event.input_tokens = 480;
        let mut done = complete(1);
        done.input_tokens = 480;
        assert!(collect(&[event, done], 32).is_ok());
    }
    #[test]
    fn event_scope_errors_counts_and_attachments_are_sticky_failures() {
        let normal = token(1, 42, "hi");
        let mut wrong = normal.clone();
        wrong.version = 2;
        sticky(wrong, 1);
        let mut wrong = normal.clone();
        wrong.job_id = "foreign".into();
        sticky(wrong, 1);
        let mut wrong = normal.clone();
        wrong.generated_tokens = 0;
        sticky(wrong, 1);
        let mut wrong = normal.clone();
        wrong.generated_tokens = 2;
        sticky(wrong, 1);
        let mut wrong = normal.clone();
        wrong.token_id = VOCABULARY;
        sticky(wrong, 1);
        let mut wrong = normal.clone();
        wrong.error = "failed".into();
        sticky(wrong, 1);
        let mut wrong = normal.clone();
        wrong.receipt = vec![1];
        sticky(wrong, 1);
        let mut wrong = normal.clone();
        wrong.activation = vec![1];
        sticky(wrong, 1);
        for kind in [0, 3, 4, u32::MAX] {
            let mut wrong = normal.clone();
            wrong.kind = kind;
            sticky(wrong, 1);
        }
    }
    #[test]
    fn completion_is_exact_and_required_and_cannot_be_repeated() {
        assert!(collector(1).finish().is_err());
        assert!(collect(&[token(1, 42, "hi")], 1).is_err());
        assert!(collect(&[complete(0)], 1).is_err());
        assert!(collect(&[token(1, 42, "hi"), complete(1)], 2).is_err());
        let mut extras = Vec::new();
        let mut wrong = complete(1);
        wrong.token_id = 42;
        extras.push(wrong);
        let mut wrong = complete(1);
        wrong.text = "hidden".into();
        extras.push(wrong);
        let mut wrong = complete(1);
        wrong.generated_tokens = 2;
        extras.push(wrong);
        let mut wrong = complete(1);
        wrong.input_tokens = 49;
        extras.push(wrong);
        let mut wrong = complete(1);
        wrong.error = "bad".into();
        extras.push(wrong);
        let mut wrong = complete(1);
        wrong.activation = vec![1];
        extras.push(wrong);
        let mut wrong = complete(1);
        wrong.receipt = vec![1];
        extras.push(wrong);
        for wrong in extras {
            let mut value = collector(1);
            value.push(&token(1, EOS, "")).unwrap();
            assert!(value.push(&wrong).is_err());
            assert!(value.push(&complete(1)).is_err());
            assert!(value.finish().is_err());
        }
        for extra in [complete(1), token(2, 42, "more")] {
            let mut value = collector(1);
            value.push(&token(1, EOS, "")).unwrap();
            value.push(&complete(1)).unwrap();
            assert!(value.push(&extra).is_err());
            assert!(value.finish().is_err());
        }
    }
    #[test]
    fn tokens_after_eos_over_budget_or_changed_input_are_rejected() {
        assert!(collect(&[token(1, EOS, ""), token(2, 42, "extra"), complete(2)], 2).is_err());
        assert!(collect(&[token(1, 42, "hi"), token(2, 43, "extra"), complete(2)], 1).is_err());
        let mut changed = token(2, 43, "extra");
        changed.input_tokens = 49;
        assert!(collect(&[token(1, 42, "hi"), changed, complete(2)], 2).is_err());
    }
    #[test]
    fn total_encoded_bytes_include_completion_and_multibyte_text() {
        let first = token(1, 42, "🗼");
        let done = complete(1);
        let exact = first.encoded_len() + done.encoded_len();
        let mut okay = Collector::new(JOB, [7; 32], 1, exact).unwrap();
        okay.push(&first).unwrap();
        okay.push(&done).unwrap();
        assert!(okay.finish().is_ok());
        let mut small = Collector::new(JOB, [7; 32], 1, exact - 1).unwrap();
        small.push(&first).unwrap();
        assert!(small.push(&done).is_err());
        assert!(small.finish().is_err());
        let mut large = token(1, 42, "");
        large.text = "x".repeat(MAX_OUTPUT_BYTES);
        sticky(large, 1);
    }
}
