//! Root approval is separate from the unprivileged header courier.
use super::*;
use dainet_finality_verifier::journal::RecoveryJournal;
use dainet_identity::Identity;
use dainet_protocol::runtime::RecoveryControl;
use serde_json::{json, Value};
use std::sync::Arc;
const DOMAIN: &[u8] = b"dainet/root-broker-recovery-approval/v1\0";
impl RegistryTrust {
    fn recovery_key(&self) -> Result<Arc<Identity>> {
        Ok(Arc::new(Identity::load(
            &self.directory.join("restart-seal.key"),
        )?))
    }
    fn recovery_open(&self, now: Time) -> Result<RecoveryJournal> {
        RecoveryJournal::open(
            &self.directory.join("finality.sqlite3"),
            &self.pin.checkpoint,
            TrustPolicy {
                trusting_period: Duration::from_secs(self.pin.trust_seconds),
                clock_drift: Duration::from_secs(2),
            },
            now,
            self.recovery_key()?,
        )
    }
    pub(super) fn approval(&self) -> Result<Option<Value>> {
        let file = match fs::OpenOptions::new()
            .read(true)
            .custom_flags(
                (rustix::fs::OFlags::NOFOLLOW | rustix::fs::OFlags::NONBLOCK).bits() as i32,
            )
            .open(self.directory.join("recovery-approval.json"))
        {
            Ok(file) => file,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e.into()),
        };
        let meta = file.metadata()?;
        ensure!(
            meta.is_file()
                && meta.uid() == rustix::process::getuid().as_raw()
                && meta.mode() & 0o777 == 0o600
                && meta.nlink() == 1
                && meta.len() <= 4096,
            "broker recovery approval file"
        );
        let mut bytes = Vec::new();
        file.take(4097).read_to_end(&mut bytes)?;
        let envelope: Value = serde_json::from_slice(&bytes)?;
        let value = &envelope["approval"];
        let payload = serde_json::to_vec(value)?;
        ensure!(
            envelope["signature"]
                == hex::encode(self.recovery_key()?.sign(&[DOMAIN, &payload].concat()))
                && value["version"] == 1
                && value["profile_fingerprint"] == self.pin.fingerprint,
            "broker recovery approval signature/scope"
        );
        Ok(Some(value.clone()))
    }
    fn publish_approval(&self, value: &Value) -> Result<()> {
        let payload = serde_json::to_vec(value)?;
        let bytes = serde_json::to_vec(
            &json!({"approval":value,"signature":hex::encode(self.recovery_key()?.sign(&[DOMAIN,&payload].concat()))}),
        )?;
        ensure!(bytes.len() <= 4096, "broker recovery approval size");
        let temp = self.directory.join(format!(
            ".recovery-{}",
            hex::encode(rand::random::<[u8; 16]>())
        ));
        let result = (|| -> Result<()> {
            let mut file = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(&temp)?;
            file.write_all(&bytes)?;
            file.sync_all()?;
            fs::hard_link(&temp, self.directory.join("recovery-approval.json"))?;
            fs::File::open(&self.directory)?.sync_all()?;
            Ok(())
        })();
        let _ = fs::remove_file(temp);
        result
    }
    fn clear_approval(&self) -> Result<()> {
        fs::remove_file(self.directory.join("recovery-approval.json"))?;
        fs::File::open(&self.directory)?.sync_all()?;
        Ok(())
    }
    pub fn recovery_control(&self, bytes: &[u8], caller: u32, now: Time) -> Result<Value> {
        ensure!(bytes.len() <= MAX_REGISTRY_UPDATE, "broker recovery size");
        let request = RecoveryControl::decode(bytes)?;
        ensure!(
            request.encode_to_vec() == bytes
                && request.profile_fingerprint == self.pin.fingerprint
                && request.action <= 5,
            "broker recovery encoding/scope"
        );
        ensure!(
            !matches!(request.action, 1 | 5) || caller == 0,
            "broker recovery approval/discard requires root Unix peer"
        );
        let mut shape = RecoveryControl {
            profile_fingerprint: request.profile_fingerprint.clone(),
            action: request.action,
            ..Default::default()
        };
        match request.action {
            1 => {
                shape.origin_height = request.origin_height;
                shape.origin_hash = request.origin_hash.clone();
                shape.target_height = request.target_height;
                shape.target_hash = request.target_hash.clone();
                ensure!(
                    shape.origin_height > 0
                        && shape.target_height > shape.origin_height
                        && shape.target_height - shape.origin_height <= 10_000_000
                        && shape.origin_hash.len() == 32
                        && shape.target_hash.len() == 32,
                    "broker recovery target bounds"
                );
            }
            2 | 3 => {
                shape.id = request.id.clone();
                shape.primary = request.primary.clone();
                shape.witness = request.witness.clone();
                ensure!(
                    shape.id.len() == 32
                        && (1..=4).contains(&shape.primary.len())
                        && shape.primary.len() == shape.witness.len()
                        && (request.action != 2 || shape.primary.len() == 1),
                    "broker recovery header shape"
                );
            }
            4 | 5 => {
                shape.id = request.id.clone();
                ensure!(shape.id.len() == 32, "broker recovery id");
            }
            _ => {}
        }
        ensure!(request == shape, "broker recovery unexpected fields");
        let _existing_key = self.recovery_key()?;
        let history = floor::History::open(&self.base, self.pin.genesis)?;
        let floor = history
            .checkpoint()?
            .map(|(h, k)| json!({"height":h,"hash":hex::encode(k)}))
            .unwrap_or(Value::Null);
        let approval = self.approval()?;
        if let Ok(mut fresh) = self.verifier(&[], now) {
            history.check(&mut fresh, now)?;
            // Finishing may have committed before removing the approval file.
            if let Some(value) = &approval {
                ensure!(
                    value["target_height"] == fresh.checkpoint().height
                        && value["target_hash"]
                            == hex::encode(fresh.checkpoint().block_hash.as_bytes()),
                    "broker recovery approval inconsistent with fresh trust"
                );
                self.clear_approval()?;
            }
            ensure!(
                request.action == 0,
                "broker trust is current; recovery not applicable"
            );
            return Ok(
                json!({"profile_fingerprint":self.pin.fingerprint,"state":"current","height":fresh.checkpoint().height,"hash":hex::encode(fresh.checkpoint().block_hash.as_bytes())}),
            );
        }
        let mut recovery = self.recovery_open(now)?;
        let origin = recovery.origin();
        if request.action == 1 {
            ensure!(
                origin.height == request.origin_height
                    && origin.block_hash.as_bytes() == request.origin_hash,
                "broker recovery preview changed"
            );
            if let Some(value) = &approval {
                ensure!(
                    value["origin_height"] == request.origin_height
                        && value["origin_hash"] == hex::encode(&request.origin_hash)
                        && value["target_height"] == request.target_height
                        && value["target_hash"] == hex::encode(&request.target_hash)
                        && value["floor"] == floor,
                    "different broker recovery already approved"
                );
            } else {
                ensure!(
                    recovery.progress(now)?.is_none(),
                    "orphaned broker recovery progress"
                );
                let value = json!({"version":1,"profile_fingerprint":self.pin.fingerprint,"origin_height":origin.height,"origin_hash":hex::encode(origin.block_hash.as_bytes()),"target_height":request.target_height,"target_hash":hex::encode(&request.target_hash),"floor":floor,"approved_at":now.to_string(),"id":hex::encode(rand::random::<[u8;32]>())});
                self.publish_approval(&value)?;
            }
        } else if request.action != 0 {
            let value = approval
                .as_ref()
                .context("broker checkpoint has not been approved by root")?;
            ensure!(
                value["id"] == hex::encode(&request.id),
                "broker recovery approval id changed"
            );
            if request.action == 5 {
                if let Some(progress) = recovery.progress(now)? {
                    recovery.discard(&progress.id, now)?;
                }
                self.clear_approval()?;
            } else {
                ensure!(
                    value["floor"] == floor
                        && value["origin_height"] == origin.height
                        && value["origin_hash"] == hex::encode(origin.block_hash.as_bytes()),
                    "broker recovery origin/floor changed; explicit discard required"
                );
                if request.action == 2 {
                    let target = Checkpoint {
                        chain_id: origin.chain_id.clone(),
                        height: value["target_height"].as_u64().context("approved height")?,
                        block_hash: Hash::Sha256(
                            hex::decode(value["target_hash"].as_str().context("approved hash")?)?
                                .as_slice()
                                .try_into()?,
                        ),
                    };
                    if recovery.progress(now)?.is_none() {
                        recovery.approve(
                            &origin,
                            &target,
                            &request.primary[0],
                            &request.witness[0],
                            now,
                        )?;
                    }
                    if let Some((height, hash)) = history.checkpoint()? {
                        let progress = recovery
                            .progress(now)?
                            .context("broker recovery progress")?;
                        recovery.require_ancestor(&progress.id, height, &hash, now)?;
                    }
                } else {
                    let progress = recovery
                        .progress(now)?
                        .context("broker target header not supplied")?;
                    let expected = history.checkpoint()?;
                    ensure!(
                        progress
                            .required_ancestor
                            .as_ref()
                            .map(|p| (p.height, p.block_hash.as_bytes().to_vec()))
                            == expected.map(|(h, k)| (h, k.to_vec())),
                        "broker recovery floor not bound"
                    );
                    if request.action == 3 {
                        recovery.append(&progress.id, &request.primary, &request.witness, now)?;
                    } else {
                        recovery.finish(&progress.id, now)?;
                        let mut fresh = self.verifier(&[], now)?;
                        history.check(&mut fresh, now)?;
                        self.clear_approval()?;
                        return Ok(
                            json!({"profile_fingerprint":self.pin.fingerprint,"state":"current","height":fresh.checkpoint().height,"hash":hex::encode(fresh.checkpoint().block_hash.as_bytes())}),
                        );
                    }
                }
            }
        }
        Ok(
            json!({"profile_fingerprint":self.pin.fingerprint,"state":"expired","height":origin.height,"hash":hex::encode(origin.block_hash.as_bytes()),"approval":self.approval()?,"progress":recovery.progress(now)?.map(|p|crate::trust_recovery::progress_json(&p))}),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tendermint_testgen::{Generator, Header, LightBlock, Validator};
    fn time(s: i64) -> Time {
        Time::from_unix_timestamp(s, 0).unwrap()
    }
    fn bytes(header: Header) -> Vec<u8> {
        let next = header
            .next_validators
            .clone()
            .unwrap_or_else(|| header.validators.clone().unwrap());
        let b = LightBlock::new_default_with_header(header)
            .next_validators(&next)
            .generate()
            .unwrap();
        serde_json::to_vec(&dainet_finality_verifier::ConsensusLightBlock::new(
            b.signed_header,
            b.validators,
            b.next_validators,
            b.provider,
        ))
        .unwrap()
    }
    #[test]
    fn broker_recovery_requires_root_approval_and_original_execution_ancestry() {
        let directory = std::env::temp_dir().join(format!(
            "dainet-broker-recovery-{}",
            hex::encode(rand::random::<[u8; 16]>())
        ));
        fs::create_dir(&directory).unwrap();
        fs::set_permissions(&directory, fs::Permissions::from_mode(0o700)).unwrap();
        let validators = ["a", "b", "c", "d"].map(|s| Validator::new(s).voting_power(1));
        let first = Header::new(&validators)
            .chain_id("broker-recovery-unit")
            .height(1)
            .time(time(1000))
            .app_hash(vec![1; 32].try_into().unwrap());
        let second = first.next().time(time(1001));
        let third = second.next().time(time(1150));
        let fourth = third.next().time(time(1151));
        let initial = bytes(second.clone());
        let original = decode_light_block_json(&initial).unwrap();
        let pin = || RegistryPin {
            fingerprint: "42".repeat(32),
            rules: 7,
            checkpoint: Checkpoint {
                chain_id: original.signed_header.header.chain_id.clone(),
                height: 2,
                block_hash: original.signed_header.header.hash(),
            },
            genesis: [1; 32],
            policy: [2; 32],
            network: "broker-recovery-unit".into(),
            trust_seconds: 100,
            maximum_age: 30,
        };
        let trust = RegistryTrust::new(&directory, pin()).unwrap();
        trust.verifier(&initial, time(1001)).unwrap();
        let floor = decode_light_block_json(&bytes(first.clone())).unwrap();
        let namespace = directory
            .join("execution-history")
            .join(hex::encode([1; 32]));
        {
            let _lock = floor::History::open(&directory, [1; 32]).unwrap();
            let floor_value = json!({"version":1,"genesis":hex::encode([1;32]),"height":1,"hash":hex::encode(floor.signed_header.header.hash().as_bytes())});
            let path = namespace.join("floor.json");
            fs::write(&path, serde_json::to_vec(&floor_value).unwrap()).unwrap();
            fs::set_permissions(path, fs::Permissions::from_mode(0o600)).unwrap();
        }
        let marker = namespace.join("44".repeat(32));
        fs::write(&marker, [7; 96]).unwrap();
        fs::set_permissions(&marker, fs::Permissions::from_mode(0o600)).unwrap();
        let target_bytes = bytes(fourth);
        let target = decode_light_block_json(&target_bytes).unwrap();
        let status = RecoveryControl {
            profile_fingerprint: pin().fingerprint,
            ..Default::default()
        };
        let mut approve = RecoveryControl {
            action: 1,
            origin_height: 2,
            origin_hash: original.signed_header.header.hash().as_bytes().to_vec(),
            target_height: 4,
            target_hash: target.signed_header.header.hash().as_bytes().to_vec(),
            ..status.clone()
        };
        assert!(trust
            .recovery_control(&approve.encode_to_vec(), 1000, time(1200))
            .is_err());
        assert!(trust.approval().unwrap().is_none());
        let mut unapproved = RecoveryControl {
            action: 2,
            id: vec![1; 32],
            primary: vec![target_bytes.clone()],
            witness: vec![target_bytes.clone()],
            ..status.clone()
        };
        assert!(trust
            .recovery_control(&unapproved.encode_to_vec(), 1000, time(1200))
            .is_err());
        approve.origin_hash[0] ^= 1;
        assert!(trust
            .recovery_control(&approve.encode_to_vec(), 0, time(1200))
            .is_err());
        approve.origin_hash[0] ^= 1;
        let approved = trust
            .recovery_control(&approve.encode_to_vec(), 0, time(1200))
            .unwrap();
        let approval_id = hex::decode(approved["approval"]["id"].as_str().unwrap()).unwrap();
        unapproved.id = approval_id.clone();
        let mut bad = unapproved.clone();
        bad.primary[0] = bytes(third.clone());
        bad.witness = bad.primary.clone();
        assert!(trust
            .recovery_control(&bad.encode_to_vec(), 1000, time(1200))
            .is_err());
        trust
            .recovery_control(&unapproved.encode_to_vec(), 1000, time(1200))
            .unwrap();
        assert!(trust.height(&initial, time(1200)).is_err());
        drop(trust);
        let trust = RegistryTrust::new(&directory, pin()).unwrap();
        let state = trust
            .recovery_control(&status.encode_to_vec(), 1000, time(1200))
            .unwrap();
        assert_eq!(state["progress"]["required_ancestor_height"], 1);
        let finish = RecoveryControl {
            action: 4,
            id: approval_id.clone(),
            ..status.clone()
        };
        assert!(trust
            .recovery_control(&finish.encode_to_vec(), 1000, time(1200))
            .is_err());
        let mut append = RecoveryControl {
            action: 3,
            id: approval_id.clone(),
            primary: vec![bytes(third), initial.clone()],
            witness: vec![],
            ..status.clone()
        };
        append.witness = append.primary.clone();
        let state = trust
            .recovery_control(&append.encode_to_vec(), 1000, time(1200))
            .unwrap();
        assert_eq!(state["progress"]["complete"], false);
        assert!(trust
            .recovery_control(&finish.encode_to_vec(), 1000, time(1200))
            .is_err());
        append.primary = vec![bytes(first)];
        append.witness = append.primary.clone();
        trust
            .recovery_control(&append.encode_to_vec(), 1000, time(1200))
            .unwrap();
        // Interrupted activation can be resumed from the signed approval/progress.
        let value = trust.approval().unwrap().unwrap();
        let saved = fs::read(trust.directory.join("recovery-approval.json")).unwrap();
        fs::write(trust.directory.join("recovery-approval.json"), b"{}").unwrap();
        assert!(trust
            .recovery_control(&finish.encode_to_vec(), 1000, time(1200))
            .is_err());
        fs::write(trust.directory.join("recovery-approval.json"), saved).unwrap();
        assert_eq!(trust.approval().unwrap().unwrap(), value);
        let completed = trust
            .recovery_control(&finish.encode_to_vec(), 1000, time(1200))
            .unwrap();
        assert_eq!(completed["state"], "current");
        assert_eq!(trust.height(&initial, time(1201)).unwrap(), 4);
        assert!(trust.approval().unwrap().is_none());
        assert_eq!(fs::read(marker).unwrap(), vec![7; 96]);
        let status_value = trust
            .recovery_control(&status.encode_to_vec(), 1000, time(1201))
            .unwrap();
        assert_eq!(status_value["height"], 4);
        fs::remove_dir_all(directory).unwrap();
    }
}
