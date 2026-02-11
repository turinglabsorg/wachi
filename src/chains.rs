use eyre::{bail, Result};
use serde::{Deserialize, Serialize};
use std::fmt;

use alloy::primitives::B256;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Chain {
    Arbitrum,
    Ethereum,
    Base,
    Optimism,
}

impl Chain {
    pub fn prefix(&self) -> &'static str {
        match self {
            Chain::Arbitrum => "arb",
            Chain::Ethereum => "eth",
            Chain::Base => "base",
            Chain::Optimism => "opt",
        }
    }

    pub fn chain_id(&self) -> u64 {
        match self {
            Chain::Arbitrum => 42161,
            Chain::Ethereum => 1,
            Chain::Base => 8453,
            Chain::Optimism => 10,
        }
    }

    pub fn default_rpc(&self) -> &'static str {
        match self {
            Chain::Arbitrum => "https://arb1.arbitrum.io/rpc",
            Chain::Ethereum => "https://eth.llamarpc.com",
            Chain::Base => "https://mainnet.base.org",
            Chain::Optimism => "https://mainnet.optimism.io",
        }
    }

    pub fn explorer_url(&self) -> &'static str {
        match self {
            Chain::Arbitrum => "https://arbiscan.io",
            Chain::Ethereum => "https://etherscan.io",
            Chain::Base => "https://basescan.org",
            Chain::Optimism => "https://optimistic.etherscan.io",
        }
    }

    pub fn from_prefix(prefix: &str) -> Result<Self> {
        match prefix {
            "arb" => Ok(Chain::Arbitrum),
            "eth" => Ok(Chain::Ethereum),
            "base" => Ok(Chain::Base),
            "opt" => Ok(Chain::Optimism),
            _ => bail!("Unknown chain prefix '{}'. Use: arb, eth, base, opt", prefix),
        }
    }
}

impl fmt::Display for Chain {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Chain::Arbitrum => write!(f, "Arbitrum One"),
            Chain::Ethereum => write!(f, "Ethereum"),
            Chain::Base => write!(f, "Base"),
            Chain::Optimism => write!(f, "Optimism"),
        }
    }
}

#[derive(Debug, Clone)]
pub struct TxId {
    pub chain: Chain,
    pub hash: B256,
}

impl TxId {
    pub fn parse(input: &str) -> Result<Self> {
        let parts: Vec<&str> = input.splitn(2, ':').collect();
        if parts.len() != 2 {
            bail!("Invalid tx_id format. Use '<chain>:<tx_hash>', e.g. 'arb:0x1234...'");
        }

        let chain = Chain::from_prefix(parts[0])?;
        let hash_str = parts[1];

        let hash: B256 = hash_str
            .parse()
            .map_err(|e| eyre::eyre!("Invalid transaction hash '{}': {}", hash_str, e))?;

        Ok(TxId { chain, hash })
    }

    /// Short folder name: e.g. "arb_0x2c83533c"
    pub fn folder_name(&self) -> String {
        let hash_hex = format!("{:x}", self.hash);
        let short = &hash_hex[..8.min(hash_hex.len())];
        format!("{}_{}", self.chain.prefix(), short)
    }

    /// Full identifier: e.g. "arb:0x2c83..."
    pub fn to_string_full(&self) -> String {
        format!("{}:{:#x}", self.chain.prefix(), self.hash)
    }
}
