use super::*;

fn fixture(retired: bool) -> (RegistryPin, RegistryUpdate, Time) {
    // Captured actual same-host CometBFT headers. Each fixture has its own
    // explicit checkpoint; these are not independent Internet witnesses.
    let raw = if retired {
        include_str!("../../../../docs/public/evidence/completion-20261106-catalog-live-retired-catalog-bundles.json")
    } else {
        include_str!("../../../../docs/public/evidence/completion-20261106-catalog-live-funded-catalog-bundles.json")
    };
    let values: serde_json::Value = serde_json::from_str(raw).unwrap();
    let bundle = &values[0]["bundle"];
    let initial = serde_json::to_vec(&bundle["checkpoint_light_block"]).unwrap();
    let checkpoint = decode_light_block_json(&initial).unwrap();
    let headers = |peer: usize| {
        values[peer]["bundle"]["light_blocks"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| serde_json::to_vec(v).unwrap())
            .collect::<Vec<_>>()
    };
    let primary = headers(0);
    let now = (decode_light_block_json(primary.last().unwrap())
        .unwrap()
        .signed_header
        .header
        .time
        + Duration::from_secs(1))
    .unwrap();
    let decode = |v: &serde_json::Value| hex::decode(v.as_str().unwrap()).unwrap();
    let catalog = decode(&bundle["catalog_proof"]);
    // Decode only to construct the independently selected fixture pin. The
    // production update path below must authenticate the complete proof.
    #[derive(Clone, PartialEq, prost::Message)]
    struct Hint {
        #[prost(message, optional, tag = "1")]
        commitment: Option<CommitmentHint>,
    }
    #[derive(Clone, PartialEq, prost::Message)]
    struct CommitmentHint {
        #[prost(bytes = "vec", tag = "1")]
        genesis: Vec<u8>,
    }
    let genesis = Hint::decode(catalog.as_slice())
        .unwrap()
        .commitment
        .unwrap()
        .genesis;
    let pin = RegistryPin {
        rules: 8,
        fingerprint: "42".repeat(32),
        checkpoint: Checkpoint {
            chain_id: checkpoint.signed_header.header.chain_id.clone(),
            height: checkpoint.height().value(),
            block_hash: checkpoint.signed_header.header.hash(),
        },
        genesis: genesis.try_into().unwrap(),
        policy: [2; 32],
        network: "registry-engine-test".into(),
        trust_seconds: 3600,
        maximum_age: 30,
    };
    let update = RegistryUpdate {
        profile_fingerprint: pin.fingerprint.clone(),
        checkpoint: initial,
        primary,
        witness: headers(1),
        catalog,
        assignment: decode(&bundle["assignment_proof"]),
        policy: decode(&bundle["policy_proof"]),
        registry: decode(&bundle["registry_proof"]),
        catalog_slots: bundle["catalog_slots"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| dainet_protocol::runtime::RegistrySlotProofs {
                assignment: decode(&s["assignment_proof"]),
                policy: decode(&s["policy_proof"]),
                registry: decode(&s["registry_proof"]),
            })
            .collect(),
        ..Default::default()
    };
    (pin, update, now)
}

#[test]
fn broker_complete_catalog_binds_each_model_and_retirement_to_actual_headers() {
    for retired in [false, true] {
        let (pin, update, now) = fixture(retired);
        let directory = std::env::temp_dir().join(format!(
            "dainet-catalog-broker-{}",
            hex::encode(rand::random::<[u8; 16]>())
        ));
        fs::create_dir(&directory).unwrap();
        fs::set_permissions(&directory, fs::Permissions::from_mode(0o700)).unwrap();
        let trust = RegistryTrust::new(&directory, pin).unwrap();
        trust.update(&update.encode_to_vec(), now).unwrap();
        let first = format!("blake3:{}", hex::encode([3; 32]));
        let second = format!("blake3:{}", hex::encode([81; 32]));
        assert_eq!(
            trust.authority_for_model(Some(&first), now).is_ok(),
            !retired
        );
        assert_eq!(
            trust
                .authority_for_model(Some(&second), now)
                .unwrap()
                .assignment()
                .policy,
            vec![80; 32]
        );
        assert!(trust
            .authority_for_model(Some(&format!("blake3:{}", hex::encode([99; 32]))), now)
            .is_err());
        assert!(trust.authority_for_model(None, now).is_err());
        for mutation in 0..4 {
            let mut bad = update.clone();
            match mutation {
                0 => {
                    bad.catalog_slots.pop();
                }
                1 => bad.catalog_slots.swap(0, 1),
                2 => bad.catalog_slots[1].registry = bad.catalog_slots[1].assignment.clone(),
                _ => {
                    let last = bad.catalog.len() - 1;
                    bad.catalog[last] ^= 1;
                }
            }
            assert!(trust.update(&bad.encode_to_vec(), now).is_err());
            assert!(trust.authority_for_model(Some(&second), now).is_ok());
        }
        assert!(trust
            .authority_for_model(Some(&second), (now + Duration::from_secs(31)).unwrap())
            .is_err());
        fs::remove_dir_all(directory).unwrap();
    }
}
