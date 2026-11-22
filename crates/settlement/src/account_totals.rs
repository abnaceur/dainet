//! Consensus account reporting for explicitly selected application v10.
//! These counters do not grant spending authority or import private balances.
use crate::wire::AccountState;
use anyhow::{ensure, Context, Result};
use prost::Message;

#[derive(Clone, PartialEq, Message)]
pub struct AccountTotals {
    #[prost(uint32, tag = "1")]
    pub version: u32,
    #[prost(uint64, tag = "2")]
    pub allocated: u64,
    #[prost(bytes = "vec", tag = "3")]
    pub received: Vec<u8>,
    #[prost(bytes = "vec", tag = "4")]
    pub spent: Vec<u8>,
    #[prost(bytes = "vec", tag = "5")]
    pub refunded: Vec<u8>,
    #[prost(uint64, tag = "6")]
    pub reserved: u64,
}
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Report {
    pub version: u32,
    pub allocated: String,
    pub received: String,
    pub spent: String,
    pub refunded: String,
    pub reserved: String,
}
fn counter(bytes: &[u8]) -> Result<u128> {
    Ok(u128::from_be_bytes(
        bytes.try_into().context("account total counter width")?,
    ))
}
fn add(bytes: &mut Vec<u8>, amount: u64) -> Result<()> {
    *bytes = counter(bytes)?
        .checked_add(u128::from(amount))
        .context("lifetime account total overflow")?
        .to_be_bytes()
        .to_vec();
    Ok(())
}
impl AccountTotals {
    pub fn economically_empty(&self) -> bool {
        self.version == 1
            && self.allocated == 0
            && self.reserved == 0
            && [&self.received, &self.spent, &self.refunded]
                .iter()
                .all(|v| v.len() == 16 && v.iter().all(|b| *b == 0))
    }
    pub fn initial(allocated: u64) -> Self {
        Self {
            version: 1,
            allocated,
            received: vec![0; 16],
            spent: vec![0; 16],
            refunded: vec![0; 16],
            reserved: 0,
        }
    }
    pub fn validate(&self, available: u64) -> Result<()> {
        ensure!(self.version == 1, "account totals version");
        counter(&self.refunded)?;
        let incoming = counter(&self.received)?
            .checked_add(u128::from(self.allocated))
            .context("account incoming overflow")?;
        let outgoing = counter(&self.spent)?
            .checked_add(u128::from(available) + u128::from(self.reserved))
            .context("account outgoing overflow")?;
        ensure!(incoming == outgoing, "account totals conservation");
        Ok(())
    }
    pub fn report(&self, available: u64) -> Result<Report> {
        self.validate(available)?;
        Ok(Report {
            version: 1,
            allocated: self.allocated.to_string(),
            received: counter(&self.received)?.to_string(),
            spent: counter(&self.spent)?.to_string(),
            refunded: counter(&self.refunded)?.to_string(),
            reserved: self.reserved.to_string(),
        })
    }
    pub(crate) fn reserve(account: &mut AccountState, amount: u64) -> Result<()> {
        if let Some(t) = &mut account.totals {
            t.reserved = t
                .reserved
                .checked_add(amount)
                .context("account reserve total overflow")?;
        }
        Ok(())
    }
    pub(crate) fn receive(account: &mut AccountState, amount: u64) -> Result<()> {
        if let Some(t) = &mut account.totals {
            add(&mut t.received, amount)?;
        }
        Ok(())
    }
    pub(crate) fn close(account: &mut AccountState, held: u64, paid: u64) -> Result<()> {
        ensure!(paid <= held, "account paid total exceeds hold");
        if let Some(t) = &mut account.totals {
            t.reserved = t
                .reserved
                .checked_sub(held)
                .context("account reserved total underflow")?;
            add(&mut t.spent, paid)?;
            add(&mut t.refunded, held - paid)?;
        }
        Ok(())
    }
}
impl Report {
    pub fn validate(&self, available: u64) -> Result<()> {
        fn parse(s: &str) -> Result<u128> {
            let n: u128 = s.parse().context("account total decimal")?;
            ensure!(n.to_string() == s, "noncanonical account total decimal");
            Ok(n)
        }
        let totals = AccountTotals {
            version: self.version,
            allocated: parse(&self.allocated)?.try_into()?,
            received: parse(&self.received)?.to_be_bytes().to_vec(),
            spent: parse(&self.spent)?.to_be_bytes().to_vec(),
            refunded: parse(&self.refunded)?.to_be_bytes().to_vec(),
            reserved: parse(&self.reserved)?.try_into()?,
        };
        totals.validate(available)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lifetime_counter_width_precision_overflow_and_display_are_checked() {
        let mut totals = AccountTotals::initial(0);
        assert!(totals.economically_empty());
        let large = (u64::MAX as u128) + 1;
        totals.received = large.to_be_bytes().to_vec();
        totals.spent = large.to_be_bytes().to_vec();
        assert!(!totals.economically_empty());
        let report = totals.report(0).unwrap();
        assert_eq!(report.received, "18446744073709551616");
        report.validate(0).unwrap();
        let mut wrong = report.clone();
        wrong.received.insert(0, '0');
        assert!(wrong.validate(0).is_err());
        wrong = report.clone();
        wrong.spent = "0".into();
        assert!(wrong.validate(0).is_err());
        wrong = report;
        wrong.refunded = format!("{}0", u128::MAX);
        assert!(wrong.validate(0).is_err());
        totals.received = u128::MAX.to_be_bytes().to_vec();
        let before = totals.received.clone();
        assert!(add(&mut totals.received, 1).is_err());
        assert_eq!(totals.received, before);
        totals.received = vec![0; 15];
        assert!(totals.validate(0).is_err());
    }
}
