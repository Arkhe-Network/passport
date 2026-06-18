use std::sync::Arc;
use ethers::types::Address;
use crate::*;
use crate::b20_mapper::*;
use crate::settlement_engine::*;
use crate::memo_tracer::*;

pub struct B20XrplBridge {
    pub b20_settlement: Arc<B20SettlementEngine>,
    pub xrpl_bridge: Arc<X402XrplBridge>,
    pub cross_chain_emitter: Arc<CrossChainEmitterV2>,
    pub memo_tracer: Arc<MemoTracer>,
}

impl B20XrplBridge {
    pub async fn b20_to_xrpl_escrow(
        &self,
        payment: &B20Payment,
    ) -> Result<String, BridgeError> {
        let action = payment.to_action();
        let compliance = self.b20_settlement.compliance_engine.evaluate_compliance(&action).await?;

        if !compliance.overall {
            return Err(BridgeError::ComplianceFailed(compliance));
        }

        let escrow_address = self.get_bridge_escrow_address().await?;
        let freeze_tx = self.b20_settlement.execute_b20_operation(&B20Operation::Transfer {
            token: payment.token,
            from: payment.from,
            to: escrow_address,
            amount: payment.amount,
            memo: Some(self.memo_tracer.generate_memo(&action)),
            policy_scope: PolicyScope::TransferSender,
        }).await?;

        let xrpl_escrow_id: String = self.xrpl_bridge.create_settlement_escrow(
            &payment.to_x402_payment()
        ).await?;

        self.cross_chain_emitter.emit_cross_chain(OrchestratorEvent::B20ToXrplBridge {
            b20_tx_hash: freeze_tx,
            xrpl_escrow_id: xrpl_escrow_id.clone(),
            amount: payment.amount.to_string(),
            token: format!("{:?}", payment.token),
            timestamp: chrono::Utc::now().timestamp(),
        }).await.map_err(|_| BridgeError::SettlementError(SettlementError::UnsupportedOperation("".into())))?;

        Ok(xrpl_escrow_id)
    }

    pub async fn xrpl_to_b20_release(
        &self,
        xrpl_escrow_id: &str,
        b20_recipient: Address,
    ) -> Result<String, BridgeError> {
        let escrow_state = self.xrpl_bridge.escrow_manager.get_state(xrpl_escrow_id).await?;

        if !escrow_state.released {
            return Err(BridgeError::EscrowNotReleased(xrpl_escrow_id.to_string()));
        }

        let escrow_address = self.get_bridge_escrow_address().await?;
        let release_tx = self.b20_settlement.execute_b20_operation(&B20Operation::Transfer {
            token: escrow_state.token,
            from: escrow_address,
            to: b20_recipient,
            amount: escrow_state.amount,
            memo: Some(hash_memo("xrpl-release", xrpl_escrow_id.to_string())),
            policy_scope: PolicyScope::TransferSender,
        }).await?;

        self.cross_chain_emitter.emit_cross_chain(OrchestratorEvent::XrplToB20Release {
            xrpl_escrow_id: xrpl_escrow_id.to_string(),
            b20_tx_hash: release_tx.clone(),
            recipient: format!("{:?}", b20_recipient),
            timestamp: chrono::Utc::now().timestamp(),
        }).await.map_err(|_| BridgeError::SettlementError(SettlementError::UnsupportedOperation("".into())))?;

        Ok(release_tx)
    }

    pub async fn get_bridge_escrow_address(&self) -> Result<Address, BridgeError> {
        Ok(Address::zero())
    }
}
