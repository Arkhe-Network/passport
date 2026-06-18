use std::sync::Arc;
use std::collections::HashMap;
use std::str::FromStr;
use ethers::types::{Address, U256};
use ethers::providers::{Provider, Http};
use b20_bridge::*;
use b20_bridge::compliance_engine::*;
use b20_bridge::cross_chain_bridge::*;

async fn setup_compliance_engine() -> ComplianceEngine {
    let provider = Provider::<Http>::try_from("http://localhost:8545").unwrap();
    let provider = Arc::new(provider);

    let policy_registry = Arc::new(policy_adapter::PolicyRegistryClient {
        contract: ethers::contract::Contract::new(Address::zero(), b20_bridge::IB20_ABI.clone(), provider.clone()),
        b20_factory: Address::zero(),
    });

    let b20_mapper = Arc::new(b20_mapper::B20TokenMapper {
        ethical_filter: Arc::new(EthicalFilter),
        policy_registry: policy_registry.clone(),
    });

    ComplianceEngine {
        ethical_filter: Arc::new(EthicalFilter),
        policy_registry,
        b20_mapper,
        event_store: Arc::new(EventStore),
        provider,
    }
}

async fn setup_b20_xrpl_bridge() -> B20XrplBridge {
    let engine = setup_compliance_engine().await;
    let b20_settlement = Arc::new(settlement_engine::B20SettlementEngine {
        b20_mapper: engine.b20_mapper.clone(),
        compliance_engine: Arc::new(engine),
        batch_engine: Arc::new(BatchSettlementEngine),
        cross_chain_emitter: Arc::new(CrossChainEmitterV2),
        zk_prover: Arc::new(HybridZkVerifier),
        provider: Arc::new(Provider::<Http>::try_from("http://localhost:8545").unwrap()),
    });

    B20XrplBridge {
        b20_settlement,
        xrpl_bridge: Arc::new(X402XrplBridge { escrow_manager: EscrowManager }),
        cross_chain_emitter: Arc::new(CrossChainEmitterV2),
        memo_tracer: Arc::new(memo_tracer::MemoTracer {
            event_store: Arc::new(EventStore),
            cross_chain_emitter: Arc::new(CrossChainEmitterV2),
        }),
    }
}

#[tokio::test]
#[ignore]
async fn test_b20_compliance_full_flow() {
    let engine = setup_compliance_engine().await;

    let action = Action {
        id: "b20-payment-1".to_string(),
        action_type: "payment_b20".to_string(),
        payload: serde_json::json!({
            "token": "0xB200000000000000000000000000000000000000",
            "from": "0x0000000000000000000000000000000000000000",
            "to": "0x0000000000000000000000000000000000000000",
            "amount": "1000000000000000000",
        }),
        metadata: {
            let mut m = HashMap::new();
            m.insert("affects_human_dignity".to_string(), "false".to_string());
            m.insert("auditable".to_string(), "true".to_string());
            m
        },
    };

    let verdict = engine.evaluate_compliance(&action).await.unwrap();
    assert!(verdict.overall);
    assert!(matches!(verdict.ethical, EthicalCompliance::Passed));
    assert!(matches!(verdict.policy, PolicyCompliance::Passed));
}

#[tokio::test]
#[ignore]
async fn test_b20_freeze_and_seize() {
    let engine = setup_compliance_engine().await;

    let action = Action {
        id: "freeze-1".to_string(),
        action_type: "freeze_and_seize".to_string(),
        payload: serde_json::json!({
            "token": "0xB200000000000000000000000000000000000000",
            "target": "0x0000000000000000000000000000000000000000",
            "amount": "1000000",
        }),
        metadata: {
            let mut m = HashMap::new();
            m.insert("has_kill_switch".to_string(), "true".to_string());
            m.insert("respects_constitution".to_string(), "true".to_string());
            m
        },
    };

    let verdict = engine.evaluate_compliance(&action).await.unwrap();
    assert!(verdict.overall);
}

#[tokio::test]
#[ignore]
async fn test_b20_xrpl_bridge() {
    let bridge = setup_b20_xrpl_bridge().await;

    let payment = B20Payment {
        id: "payment-1".into(),
        token: Address::from_str("0xB200000000000000000000000000000000000000").unwrap(),
        from: Address::from_str("0x0000000000000000000000000000000000000000").unwrap(),
        to: Address::from_str("0x0000000000000000000000000000000000000000").unwrap(),
        amount: U256::from(1000000000000000000u64),
        memo: None,
    };

    let escrow_id = bridge.b20_to_xrpl_escrow(&payment).await.unwrap();
    assert!(!escrow_id.is_empty());

    let release_tx = bridge.xrpl_to_b20_release(&escrow_id, payment.to).await.unwrap();
    assert!(!release_tx.is_empty());
}
