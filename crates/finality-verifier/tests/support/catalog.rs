use super::*;
use dainet_finality_verifier::reference::{
    CatalogPageProofs, CatalogQuery, CurrentReferenceProofs,
};

#[test]
fn catalog_requires_fresh_pinned_headers_and_preserves_durable_clock_on_restart() {
    let (app, original, _, _) = setup(9);
    let query = CatalogQuery {
        application_genesis: original.application_genesis,
        maximum_header_age_seconds: 5,
    };
    let validators: Vec<_> = ["catalog-a", "catalog-b", "catalog-c", "catalog-d"]
        .iter()
        .map(|s| Validator::new(s).voting_power(1))
        .collect();
    let header = Header::new(&validators)
        .chain_id(&format!(
            "dainet-{}",
            hex::encode(&query.application_genesis[..20])
        ))
        .height(app.height() + 1)
        .time(time(100))
        .app_hash(app.state_root().try_into().unwrap());
    let b = LightBlock::new_default_with_header(header)
        .generate()
        .unwrap();
    let initial =
        ConsensusLightBlock::new(b.signed_header, b.validators, b.next_validators, b.provider);
    let pin = Checkpoint {
        chain_id: initial.signed_header.header.chain_id.clone(),
        height: app.height() + 1,
        block_hash: initial.signed_header.header.hash(),
    };
    let initial = serde_json::to_vec(&initial).unwrap();
    let directory = std::env::temp_dir().join(format!(
        "dainet-catalog-client-{}",
        hex::encode(original.payer)
    ));
    fs::create_dir(&directory).unwrap();
    fs::set_permissions(&directory, fs::Permissions::from_mode(0o700)).unwrap();
    let path = directory.join("trust.sqlite");
    let policy = TrustPolicy {
        trusting_period: Duration::from_secs(100),
        clock_drift: Duration::from_secs(1),
    };
    let mut v = DurableVerifier::open(&path, &pin, &initial, policy, time(100)).unwrap();
    let proof = app.inclusion_proof(7, &query.application_genesis).unwrap();
    let observed = v
        .reference_catalog_for_rules(8, &query, &proof, time(102))
        .unwrap();
    assert_eq!(observed.finalized().state_height, app.height());
    assert_eq!(observed.index().entries.len(), 2);
    assert_eq!(
        observed.index().entries[0].assignment,
        app.assignment().id().unwrap()
    );
    let policies: Vec<[u8; 32]> = observed
        .index()
        .entries
        .iter()
        .map(|e| e.policy.as_slice().try_into().unwrap())
        .collect();
    let assignments: Vec<_> = policies
        .iter()
        .map(|p| app.inclusion_proof(4, p).unwrap())
        .collect();
    let approvals: Vec<_> = policies
        .iter()
        .map(|p| app.inclusion_proof(3, p).unwrap())
        .collect();
    let registries: Vec<_> = policies
        .iter()
        .map(|p| {
            app.inclusion_proof(
                6,
                &app.reservations()
                    .current_assignment_for(p)
                    .unwrap()
                    .registry_policy,
            )
            .unwrap()
        })
        .collect();
    let slots = || {
        (0..policies.len())
            .map(|i| CurrentReferenceProofs {
                assignment: &assignments[i],
                policy: &approvals[i],
                registry: &registries[i],
            })
            .collect::<Vec<_>>()
    };
    let values = slots();
    let page = v
        .reference_catalog_page_for_rules(
            8,
            &query,
            &policies,
            CatalogPageProofs {
                index: &proof,
                slots: &values,
            },
            time(102),
        )
        .unwrap();
    assert_eq!(page.slots().len(), 2);
    assert!(page.slots().iter().all(|s| s.policy_enabled()));
    assert_eq!(page.catalog().index(), observed.index());
    // Missing, duplicate, reversed, wrong-scope and oversized pages fail closed.
    assert!(v
        .reference_catalog_page_for_rules(
            8,
            &query,
            &policies,
            CatalogPageProofs {
                index: &proof,
                slots: &values[..1]
            },
            time(102)
        )
        .is_err());
    let mut swapped = slots();
    swapped.swap(0, 1);
    assert!(v
        .reference_catalog_page_for_rules(
            8,
            &query,
            &policies,
            CatalogPageProofs {
                index: &proof,
                slots: &swapped
            },
            time(102)
        )
        .is_err());
    assert!(v
        .reference_catalog_page_for_rules(
            8,
            &query,
            &[policies[0], policies[0]],
            CatalogPageProofs {
                index: &proof,
                slots: &values
            },
            time(102)
        )
        .is_err());
    assert!(v
        .reference_catalog_page_for_rules(
            8,
            &query,
            &[policies[1], policies[0]],
            CatalogPageProofs {
                index: &proof,
                slots: &values
            },
            time(102)
        )
        .is_err());
    assert!(v
        .reference_catalog_page_for_rules(
            7,
            &query,
            &policies,
            CatalogPageProofs {
                index: &proof,
                slots: &values
            },
            time(102)
        )
        .is_err());
    assert!(v
        .reference_catalog_page_for_rules(
            8,
            &query,
            &[[99; 32]],
            CatalogPageProofs {
                index: &proof,
                slots: &values[..1]
            },
            time(102)
        )
        .is_err());
    assert!(v
        .reference_catalog_page_for_rules(
            8,
            &query,
            &[[1; 32]; 9],
            CatalogPageProofs {
                index: &proof,
                slots: &values
            },
            time(102)
        )
        .is_err());
    assert!(v
        .reference_catalog_for_rules(7, &query, &proof, time(102))
        .is_err());
    assert!(v
        .reference_catalog_for_rules(8, &query, &proof, time(101))
        .is_err());
    assert!(v
        .reference_catalog_for_rules(8, &query, &proof, time(105))
        .is_err());
    let wrong = CatalogQuery {
        application_genesis: [99; 32],
        maximum_header_age_seconds: 5,
    };
    assert!(v
        .reference_catalog_for_rules(8, &wrong, &proof, time(102))
        .is_err());
    let assignment = app.inclusion_proof(4, &original.policy).unwrap();
    assert!(v
        .reference_catalog_for_rules(8, &query, &assignment, time(102))
        .is_err());
    let mut corrupt = proof.clone();
    let last = corrupt.len() - 1;
    corrupt[last] ^= 1;
    assert!(v
        .reference_catalog_for_rules(8, &query, &corrupt, time(102))
        .is_err());
    drop(v);
    let mut v = DurableVerifier::open(&path, &pin, &initial, policy, time(103)).unwrap();
    assert!(v
        .reference_catalog_for_rules(8, &query, &proof, time(102))
        .is_err());
    assert_eq!(
        v.reference_catalog_for_rules(8, &query, &proof, time(104))
            .unwrap()
            .index(),
        observed.index()
    );
    drop(v);
    fs::remove_dir_all(directory).unwrap();
}
