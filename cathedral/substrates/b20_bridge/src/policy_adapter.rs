use ethers::contract::Contract;
use ethers::providers::{Provider, Http};
use ethers::types::Address;
use crate::{PolicyError, b20_mapper::PolicyScope, IB20};

pub struct PolicyRegistryClient {
    pub contract: Contract<Provider<Http>>,
    pub b20_factory: Address,
}

impl PolicyRegistryClient {
    pub async fn create_policy(
        &self,
        admin: Address,
        policy_type: PolicyType,
        initial_accounts: Vec<Address>,
    ) -> Result<u64, PolicyError> {
        let call = self.contract
            .method::<_, u64>("createPolicyWithAccounts", (admin, policy_type as u8, initial_accounts))?;
        let _tx = call.send().await?;
        Ok(0)
    }

    pub async fn is_authorized(&self, policy_id: u64, account: Address) -> Result<bool, PolicyError> {
        let authorized: bool = self.contract
            .method("isAuthorized", (policy_id, account))?
            .call()
            .await?;

        Ok(authorized)
    }

    pub async fn update_blocklist(
        &self,
        policy_id: u64,
        block: bool,
        accounts: Vec<Address>,
    ) -> Result<(), PolicyError> {
        let call = self.contract
            .method::<_, ()>("updateBlocklist", (policy_id, block, accounts))?;
        let _tx = call.send().await?;

        Ok(())
    }

    pub async fn get_policy(
        &self,
        token: Address,
        scope: PolicyScope,
    ) -> Result<u64, PolicyError> {
        let b20 = IB20::new(token, self.contract.client().clone());
        let policy_id: u64 = b20
            .method("policyId", scope as u8)?
            .call()
            .await?;

        Ok(policy_id)
    }
}

#[derive(Debug, Clone, Copy)]
#[repr(u8)]
pub enum PolicyType {
    Blocklist = 0,
    Allowlist = 1,
}
