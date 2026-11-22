//! Actual loopback RPC connections held without a response. This checks work
//! bounds/cancellation, not successful consensus or authenticated proof serving.
use super::*;
use tokio::{
    io::AsyncReadExt,
    net::TcpListener,
    sync::{mpsc, oneshot},
};

async fn receive_http(listener: &TcpListener) -> tokio::net::TcpStream {
    tokio::time::timeout(Duration::from_secs(2), async {
        let (mut stream, _) = listener.accept().await.unwrap();
        let mut header = vec![];
        while !header.ends_with(b"\r\n\r\n") {
            let mut byte = [0];
            assert_eq!(stream.read(&mut byte).await.unwrap(), 1);
            header.push(byte[0]);
            assert!(header.len() < 4096);
        }
        assert!(header.starts_with(b"GET /status"));
        stream
    })
    .await
    .expect("bounded proof source did not start the RPC")
}

#[tokio::test]
async fn peer_source_runs_four_requests_and_cancels_abandoned_rpc_work() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    // Example fields are used only to reach a deliberately unresponsive RPC.
    // No proof, checkpoint acceptance or execution is produced by this fixture.
    let profile: NetworkProfile = serde_json::from_str(include_str!(
        "../../../../config/network-profile.example.json"
    ))
    .unwrap();
    let local = profile.finality_peers[0].clone();
    let mut config = Config::system();
    config.consensus_rpc = Some(listener.local_addr().unwrap().to_string());
    config.network_profile = Some(profile);
    let (tx, rx) = mpsc::channel(8);
    let task = start_peer_service(Arc::new(config), local, rx);
    let mut replies = vec![];
    for _ in 0..5 {
        let (reply, wait) = oneshot::channel();
        tx.send(dainet_p2p::FinalityRequest {
            peer: "controlled-local-request".into(),
            query: dainet_p2p::finality::Query {
                account: vec![1; 32],
                policy: vec![2; 32],
                height: 11,
                maximum_headers: 1,
                ..Default::default()
            },
            reply,
        })
        .await
        .unwrap();
        replies.push(wait);
    }
    let mut connections = vec![];
    for _ in 0..4 {
        connections.push(receive_http(&listener).await);
    }
    assert!(
        tokio::time::timeout(Duration::from_millis(100), listener.accept())
            .await
            .is_err()
    );
    // All four builders are waiting for RPC bytes. Closing one caller must let
    // the queued fifth begin without waiting for the RPC/service timeout.
    drop(replies.remove(0));
    connections.push(receive_http(&listener).await);
    // Aborting the service drops its task set and every blocked RPC builder.
    task.abort();
    let _ = task.await;
    for mut stream in connections {
        let mut byte = [0];
        assert_eq!(
            tokio::time::timeout(Duration::from_secs(2), stream.read(&mut byte))
                .await
                .unwrap()
                .unwrap(),
            0
        );
    }
    drop(replies);
}
