//! Bounded local capacity waiting before a custody provider publishes its start.
use anyhow::{ensure, Context, Result};
use std::{sync::Arc, time::Duration};
use tokio::sync::{watch, OwnedSemaphorePermit, Semaphore};

pub(super) async fn wait(
    capacity: Arc<Semaphore>,
    mut paused: watch::Receiver<bool>,
    timeout: Duration,
) -> Result<OwnedSemaphorePermit> {
    tokio::time::timeout(timeout, async {
        let acquire = capacity.acquire_owned();
        tokio::pin!(acquire);
        loop {
            ensure!(!*paused.borrow_and_update(), "node work paused");
            tokio::select! {
                biased;
                changed = paused.changed() => changed.context("owner pause channel closed")?,
                permit = &mut acquire => {
                    let permit = permit.context("node work capacity closed")?;
                    ensure!(!*paused.borrow(), "node work paused");
                    return Ok(permit);
                }
            }
        }
    })
    .await
    .context("node work capacity wait expired")?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn custody_wait_preserves_single_permit_and_cancels_on_pause_or_timeout() {
        let capacity = Arc::new(Semaphore::new(1));
        let (pause, receiver) = watch::channel(false);
        let held = capacity.clone().acquire_owned().await.unwrap();
        let waiting = wait(capacity.clone(), receiver.clone(), Duration::from_secs(1));
        tokio::pin!(waiting);
        assert!(
            tokio::time::timeout(Duration::from_millis(20), &mut waiting)
                .await
                .is_err()
        );
        assert!(capacity.clone().try_acquire_owned().is_err());
        drop(held);
        let acquired = waiting.await.unwrap();
        assert!(capacity.clone().try_acquire_owned().is_err());
        drop(acquired);
        let held = capacity.clone().acquire_owned().await.unwrap();
        assert!(wait(
            capacity.clone(),
            receiver.clone(),
            Duration::from_millis(20)
        )
        .await
        .is_err());
        let waiting = wait(capacity.clone(), receiver.clone(), Duration::from_secs(1));
        tokio::pin!(waiting);
        assert!(
            tokio::time::timeout(Duration::from_millis(20), &mut waiting)
                .await
                .is_err()
        );
        pause.send(true).unwrap();
        assert!(waiting.await.is_err());
        drop(held);
        assert_eq!(capacity.available_permits(), 1);
        assert!(
            wait(capacity.clone(), receiver.clone(), Duration::from_secs(1))
                .await
                .is_err()
        );
        pause.send(false).unwrap();
        let acquired = wait(capacity.clone(), receiver, Duration::from_secs(1))
            .await
            .unwrap();
        drop(acquired);
        assert_eq!(capacity.available_permits(), 1);
    }
}
