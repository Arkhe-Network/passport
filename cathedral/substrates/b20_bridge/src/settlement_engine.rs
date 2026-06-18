use std::sync::Arc;
use ethers::providers::{Provider, Http};
use crate::*;
use crate::b20_mapper::*;
use crate::compliance_engine::*;

pub struct B20SettlementEngine {
    pub b20_mapper: Arc<B20TokenMapper>,
    pub compliance_engine: Arc<ComplianceEngine>,
    pub batch_engine: Arc<BatchSettlementEngine>,
    pub cross_chain_emitter: Arc<CrossChainEmitterV2>,
    pub zk_prover: Arc<HybridZkVerifier>,
    pub provider: Arc<Provider<Http>>,
}

#[derive(Debug, Clone)]
pub struct SettlementReceipt {
    pub batch_id: String,
    pub successful: usize,
    pub rejected: usize,
    pub tx_hashes: Vec<String>,
    pub proof: String,
    pub rejected_reasons: Vec<(String, ComplianceVerdict)>,
    pub timestamp: i64,
}

impl B20SettlementEngine {
    pub async fn settle_batch(&self, batch: &B20PaymentBatch) -> Result<SettlementReceipt, SettlementError> {
        let mut compliant_payments = Vec::new();
        let mut rejected = Vec::new();

        for payment in &batch.payments {
            let action = payment.to_action();

            match self.compliance_engine.evaluate_compliance(&action).await {
                Ok(verdict) if verdict.overall => {
                    compliant_payments.push(payment.clone());
                }
                Ok(verdict) => {
                    rejected.push((payment.id.clone(), verdict));
                }
                Err(e) => {
                    rejected.push((payment.id.clone(), ComplianceVerdict {
                        ethical: EthicalCompliance::Failed(vec![]),
                        policy: PolicyCompliance::Denied(e.to_string()),
                        pause: PauseCompliance::Passed,
                        role: RoleCompliance::Passed,
                        overall: false,
                    }));
                }
            }
        }

        let mut b20_ops = Vec::new();
        for payment in &compliant_payments {
            let op = self.b20_mapper.map_action(&payment.to_action()).await?;
            b20_ops.push(op);
        }

        let mut tx_hashes = Vec::new();
        for op in &b20_ops {
            let tx_hash = self.execute_b20_operation(op).await?;
            tx_hashes.push(tx_hash);
        }

        let settlement_proof = self.zk_prover.prove_settlement(&tx_hashes).await?;

        let receipt = SettlementReceipt {
            batch_id: batch.id.clone(),
            successful: compliant_payments.len(),
            rejected: rejected.len(),
            tx_hashes,
            proof: settlement_proof,
            rejected_reasons: rejected,
            timestamp: chrono::Utc::now().timestamp(),
        };

        self.cross_chain_emitter.emit_cross_chain(
            OrchestratorEvent::B20BatchSettled {
                batch_id: batch.id.clone(),
                receipt: receipt.clone(),
                timestamp: chrono::Utc::now().timestamp(),
            }
        ).await.map_err(|_| SettlementError::UnsupportedOperation("TracerError".to_string()))?;

        Ok(receipt)
    }

    pub async fn execute_b20_operation(&self, op: &B20Operation) -> Result<String, SettlementError> {
        match op {
            B20Operation::Transfer { token, from: _, to, amount, memo, .. } => {
                let b20 = IB20::new(*token, self.provider.clone());

                let tx = b20.method::<_, bool>("transferWithMemo", (*to, *amount, memo.unwrap_or([0; 32])))?;

                let pending = tx.send().await?;
                let receipt = pending.await?.unwrap_or_default();

                Ok(format!("{:?}", receipt.transaction_hash))
            }
            B20Operation::Mint { token, to, amount, memo } => {
                let b20 = IB20::new(*token, self.provider.clone());

                let tx = b20.method::<_, bool>("mintWithMemo", (*to, *amount, memo.unwrap_or([0; 32])))?;
                let pending = tx.send().await?;
                let receipt = pending.await?.unwrap_or_default();

                Ok(format!("{:?}", receipt.transaction_hash))
            }
            _ => Err(SettlementError::UnsupportedOperation(format!("{:?}", op))),
        }
    }
}
