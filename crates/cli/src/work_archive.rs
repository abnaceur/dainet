//! Explicit audit export; never imports trust or replaces a journal.
use anyhow::{ensure, Context, Result};
use dainet_api::Config;
use dainet_finality_verifier::{
    journal::{checkpoint_metadata, verify_work_archive, DurableVerifier, WorkArchiveSummary},
    Checkpoint, TrustPolicy,
};
use std::{
    fs,
    io::Read,
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::Path,
    sync::Arc,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

fn input(path: &Path, maximum: u64) -> Result<fs::File> {
    let file = fs::OpenOptions::new()
        .read(true)
        .custom_flags((rustix::fs::OFlags::NOFOLLOW | rustix::fs::OFlags::NONBLOCK).bits() as i32)
        .open(path)?;
    let meta = file.metadata()?;
    ensure!(
        meta.is_file() && meta.len() > 0 && meta.len() <= maximum,
        "archive input type/size"
    );
    Ok(file)
}
fn key(value: &str) -> Result<[u8; 32]> {
    hex::decode(value)?
        .try_into()
        .map_err(|_| anyhow::anyhow!("expected 32-byte hexadecimal key"))
}
fn report(summary: WorkArchiveSummary) {
    println!(
        "{}",
        serde_json::json!({"kind":"local_signed_work_archive", "records":summary.records,
        "latest_state_height":summary.latest_height,"checksum":hex::encode(summary.digest)})
    );
}
pub fn replicas(config: &Config, action: &str, source: &str, destination: &str) -> Result<()> {
    use dainet_scheduler::replica_history::{verify_export, MAX_EXPORT};
    use std::io::Write;
    let verify = |file: &mut fs::File, owner: &[u8; 32]| -> Result<_> {
        let mut bytes = Vec::new();
        file.take(MAX_EXPORT as u64 + 1).read_to_end(&mut bytes)?;
        verify_export(&bytes, owner)
    };
    let summary = if action == "verify" {
        verify(
            &mut input(Path::new(source), MAX_EXPORT as u64)?,
            &key(destination)?,
        )?
    } else {
        ensure!(action == "export", "unknown custody archive operation");
        let path = config.data_dir.join("jobs.sqlite3");
        ensure!(
            fs::symlink_metadata(&path)?.is_file(),
            "existing consent journal required"
        );
        let owner = dainet_identity::Identity::load(&config.data_dir.join("identity.key"))?;
        let journal = dainet_scheduler::Journal::open(&path)?;
        let bytes = journal.export_replica_history(&owner.public_key())?;
        publish(
            Path::new(destination),
            MAX_EXPORT as u64,
            |file| {
                file.write_all(&bytes)?;
                Ok(())
            },
            |file| verify(file, &owner.public_key()),
        )?
    };
    println!("{}", serde_json::to_string(&summary)?);
    Ok(())
}
pub fn pipeline(config: &Config, action: &str, source: &str, destination: &str) -> Result<()> {
    use dainet_scheduler::pipeline_history::{verify_export, MAX_EXPORT};
    use std::io::Write;
    let verify = |file: &mut fs::File, owner: &[u8; 32]| -> Result<_> {
        let mut bytes = Vec::new();
        file.take(MAX_EXPORT as u64 + 1).read_to_end(&mut bytes)?;
        verify_export(&bytes, owner)
    };
    let summary = if action == "verify" {
        verify(
            &mut input(Path::new(source), MAX_EXPORT as u64)?,
            &key(destination)?,
        )?
    } else {
        ensure!(action == "export", "unknown pipeline archive operation");
        let path = config.data_dir.join("jobs.sqlite3");
        ensure!(
            fs::symlink_metadata(&path)?.is_file(),
            "existing pipeline journal required"
        );
        let owner = dainet_identity::Identity::load(&config.data_dir.join("identity.key"))?;
        let journal = dainet_scheduler::Journal::open(&path)?;
        let bytes = journal.export_pipeline_history(&owner.public_key())?;
        publish(
            Path::new(destination),
            MAX_EXPORT as u64,
            |file| {
                file.write_all(&bytes)?;
                Ok(())
            },
            |file| verify(file, &owner.public_key()),
        )?
    };
    println!("{}", serde_json::to_string(&summary)?);
    Ok(())
}
pub fn capabilities(config: &Config, action: &str, source: &str, destination: &str) -> Result<()> {
    use dainet_accounting::capability::{verify_export, Journal, MAX_EXPORT};
    use std::io::{Read, Write};
    let verify = |file: &mut fs::File, owner: &[u8; 32]| -> Result<_> {
        let mut bytes = Vec::new();
        file.take(MAX_EXPORT as u64 + 1).read_to_end(&mut bytes)?;
        verify_export(&bytes, owner)
    };
    let summary = if action == "capabilities-verify" {
        verify(
            &mut input(Path::new(source), MAX_EXPORT as u64)?,
            &key(destination)?,
        )?
    } else {
        ensure!(
            action == "capabilities-export",
            "unknown capability archive command"
        );
        let path = config.data_dir.join("node.capabilities.sqlite3");
        ensure!(
            fs::symlink_metadata(&path)?.is_file(),
            "existing capability journal required"
        );
        let owner = dainet_identity::Identity::load(&config.data_dir.join("identity.key"))?;
        let journal = Journal::open(&path, &owner)?;
        let bytes = journal.export(&owner)?;
        publish(
            Path::new(destination),
            MAX_EXPORT as u64,
            |file| {
                file.write_all(&bytes)?;
                Ok(())
            },
            |file| verify(file, &owner.public_key()),
        )?
    };
    println!("{}", serde_json::to_string(&summary)?);
    Ok(())
}
pub fn local(config: &Config, action: &str, source: &str, destination: &str) -> Result<()> {
    let summary = if action == "history-verify" {
        dainet_scheduler::verify_local_history(
            &mut input(Path::new(source), 9 * 1024 * 1024)?,
            &key(destination)?,
        )?
    } else {
        ensure!(action == "history-export", "unknown local history command");
        let path = config.data_dir.join("jobs.sqlite3");
        ensure!(
            fs::symlink_metadata(&path)?.is_file(),
            "existing job journal required"
        );
        let identity = dainet_identity::Identity::load(&config.data_dir.join("identity.key"))?;
        let mut journal = dainet_scheduler::Journal::open(&path)?;
        publish(
            Path::new(destination),
            9 * 1024 * 1024,
            |file| {
                journal
                    .export_local_history(&identity.public_key(), file)
                    .map(|_| ())
            },
            |file| dainet_scheduler::verify_local_history(file, &identity.public_key()),
        )?
    };
    println!("{}", serde_json::to_string(&summary)?);
    Ok(())
}
pub fn run(config: &Config, action: &str, source: &str, destination: &str) -> Result<()> {
    let profile = config
        .network_profile
        .as_ref()
        .context("public profile missing")?;
    profile.verify_pin(
        config
            .trusted_profile_fingerprint
            .as_deref()
            .context("profile pin missing")?,
    )?;
    if action.starts_with("settlement-archive-") {
        let genesis = key(&profile.genesis_hash)?;
        if action == "settlement-archive-verify" {
            let summary = dainet_scheduler::verify_settlement_archive(
                &mut input(Path::new(source), 260 * 1024 * 1024)?,
                &genesis,
                &key(destination)?,
            )?;
            println!("{}", serde_json::to_string(&summary)?);
        } else {
            ensure!(
                action == "settlement-archive-export",
                "unknown settlement archive action"
            );
            let path = config.data_dir.join("jobs.sqlite3");
            ensure!(
                fs::symlink_metadata(&path)?.is_file(),
                "existing scheduler journal required"
            );
            let identity = dainet_identity::Identity::load(&config.data_dir.join("identity.key"))?;
            let mut journal = dainet_scheduler::Journal::open(&path)?;
            let summary = publish(
                Path::new(destination),
                260 * 1024 * 1024,
                |file| {
                    journal
                        .export_settlement_archives(&genesis, &identity.public_key(), file)
                        .map(|_| ())
                },
                |file| {
                    dainet_scheduler::verify_settlement_archive(
                        file,
                        &genesis,
                        &identity.public_key(),
                    )
                },
            )?;
            println!("{}", serde_json::to_string(&summary)?);
        }
        return Ok(());
    }
    let pin = Checkpoint {
        chain_id: profile.chain_id.parse()?,
        height: profile.checkpoint_height,
        block_hash: tendermint::Hash::Sha256(key(&profile.trusted_checkpoint)?),
    };
    let policy = TrustPolicy {
        trusting_period: Duration::from_secs(profile.trust_period_seconds),
        clock_drift: Duration::from_secs(2),
    };
    let metadata = checkpoint_metadata(&pin, policy)?;
    if action == "work-archive-verify" {
        let mut archive = input(Path::new(source), 68 * 1024 * 1024)?;
        report(verify_work_archive(
            &mut archive,
            &key(destination)?,
            &metadata,
        )?);
        return Ok(());
    }
    ensure!(action == "work-archive-export", "unknown archive operation");
    let path = config.data_dir.join("public-finality.sqlite3");
    ensure!(
        fs::symlink_metadata(&path)?.is_file(),
        "existing verifier journal required"
    );
    let mut initial = Vec::new();
    input(Path::new(source), 262144)?
        .take(262145)
        .read_to_end(&mut initial)?;
    ensure!(initial.len() <= 262144, "checkpoint input bound");
    let identity = Arc::new(dainet_identity::Identity::load(
        &config.data_dir.join("identity.key"),
    )?);
    let public_key = identity.public_key();
    let now = SystemTime::now().duration_since(UNIX_EPOCH)?;
    let mut verifier = DurableVerifier::open_with_identity(
        &path,
        &pin,
        &initial,
        policy,
        tendermint::Time::from_unix_timestamp(now.as_secs().try_into()?, now.subsec_nanos())?,
        identity,
    )?;
    let summary = publish(
        Path::new(destination),
        68 * 1024 * 1024,
        |file| verifier.export_work_archives(file).map(|_| ()),
        |file| verify_work_archive(file, &public_key, &metadata),
    )?;
    report(summary);
    Ok(())
}
fn publish<T>(
    output: &Path,
    maximum: u64,
    export: impl FnOnce(&mut fs::File) -> Result<()>,
    verify: impl FnOnce(&mut fs::File) -> Result<T>,
) -> Result<T> {
    let now = SystemTime::now().duration_since(UNIX_EPOCH)?;
    let parent = output
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let meta = fs::symlink_metadata(parent)?;
    ensure!(
        meta.is_dir()
            && meta.uid() == rustix::process::getuid().as_raw()
            && meta.mode() & 0o077 == 0,
        "archive output parent must be private and owned by this user"
    );
    let temporary = parent.join(format!(
        ".work-archive-{}-{}",
        std::process::id(),
        now.as_nanos()
    ));
    let mut file = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .mode(0o600)
        .open(&temporary)?;
    let result = (|| -> Result<T> {
        export(&mut file)?;
        file.sync_all()?;
        let summary = verify(&mut input(&temporary, maximum)?)?;
        fs::hard_link(&temporary, output).context("archive destination must not already exist")?;
        fs::File::open(parent)?.sync_all()?;
        Ok(summary)
    })();
    fs::remove_file(&temporary)?;
    fs::File::open(parent)?.sync_all()?;
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{io::Write, os::unix::fs::PermissionsExt};
    #[test]
    fn publication_rejects_overwrite_and_unverified_output() {
        let path = std::env::temp_dir().join(format!(
            "dainet-audit-export-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&path).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
        let output = path.join("archive");
        let export = |file: &mut fs::File| -> Result<()> {
            file.write_all(b"archive")?;
            Ok(())
        };
        let verify = |file: &mut fs::File| -> Result<()> {
            let mut bytes = Vec::new();
            file.read_to_end(&mut bytes)?;
            ensure!(bytes == b"archive", "audit differs");
            Ok(())
        };
        publish(&output, 100, export, verify).unwrap();
        assert!(publish(&output, 100, export, verify).is_err());
        assert_eq!(fs::read(&output).unwrap(), b"archive");
        let link = path.join("symlink");
        std::os::unix::fs::symlink(&output, &link).unwrap();
        assert!(publish(&link, 100, export, verify).is_err());
        let rejected = path.join("rejected");
        assert!(
            publish::<()>(&rejected, 100, export, |_| anyhow::bail!("invalid archive")).is_err()
        );
        assert!(!rejected.exists());
        assert_eq!(fs::read_dir(&path).unwrap().count(), 2);
        fs::remove_dir_all(path).unwrap();
    }
}
