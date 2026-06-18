use std::sync::Arc;
use ethers::types::Address;
use sha2::Digest;
use crate::*;

pub struct MemoTracer {
    pub event_store: Arc<EventStore>,
    pub cross_chain_emitter: Arc<CrossChainEmitterV2>,
}

impl MemoTracer {
    pub fn generate_memo(&self, action: &Action) -> [u8; 32] {
        let action_hash = sha2::Sha256::digest(action.canonical_bytes());
        let mut memo = [0u8; 32];
        memo.copy_from_slice(&action_hash[..32]);
        memo
    }

    pub async fn index_memo_event(
        &self,
        tx_hash: &str,
        log_index: u64,
        caller: Address,
        memo: [u8; 32],
    ) -> Result<(), TracerError> {
        let event = OrchestratorEvent::B20Memo {
            tx_hash: tx_hash.to_string(),
            log_index,
            caller: format!("{:?}", caller),
            memo: hex::encode(memo),
            timestamp: chrono::Utc::now().timestamp(),
        };

        self.event_store.store(event.clone()).await?;

        self.cross_chain_emitter.emit_cross_chain(event).await?;

        Ok(())
    }

    pub async fn resolve_memo(&self, memo: [u8; 32]) -> Result<Option<Action>, TracerError> {
        let events: Vec<StoredEvent> = self.event_store
            .query_by_memo(&hex::encode(memo))
            .await?;

        if let Some(event) = events.first() {
            if let OrchestratorEvent::ActionProposed { action, .. } = &event.payload {
                return Ok(Some(action.clone()));
            }
        }

        Ok(None)
    }
}
