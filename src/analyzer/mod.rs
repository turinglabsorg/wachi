pub mod addresses;
pub mod contracts;
pub mod fund_flow;
pub mod funding;
pub mod tx_info;

use alloy::providers::{Provider, ProviderBuilder};
use eyre::Result;

use crate::chains::Chain;
use crate::config::WachiConfig;

pub struct AnalyzerContext {
    config: WachiConfig,
}

impl AnalyzerContext {
    pub fn new() -> Result<Self> {
        let config = WachiConfig::load()?;
        Ok(Self { config })
    }

    pub fn rpc_url(&self, chain: &Chain) -> String {
        self.config.rpc_url(chain)
    }

    pub async fn provider(
        &self,
        chain: &Chain,
    ) -> Result<impl Provider + Clone> {
        let rpc_url = self.rpc_url(chain);
        let url = rpc_url.parse()?;
        let provider = ProviderBuilder::new().connect_http(url);
        Ok(provider)
    }
}
