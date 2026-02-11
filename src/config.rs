use eyre::Result;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;

use crate::chains::Chain;

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct WachiConfig {
    #[serde(default)]
    pub rpc_overrides: HashMap<String, String>,
}

impl WachiConfig {
    pub fn load() -> Result<Self> {
        let path = Self::config_path();
        if path.exists() {
            let content = std::fs::read_to_string(&path)?;
            let config: WachiConfig = toml::from_str(&content)?;
            Ok(config)
        } else {
            Ok(WachiConfig::default())
        }
    }

    pub fn rpc_url(&self, chain: &Chain) -> String {
        let key = chain.prefix().to_string();
        self.rpc_overrides
            .get(&key)
            .cloned()
            .unwrap_or_else(|| chain.default_rpc().to_string())
    }

    pub fn config_path() -> PathBuf {
        Self::wachi_dir().join("config.toml")
    }

    pub fn wachi_dir() -> PathBuf {
        dirs::home_dir()
            .expect("Could not find home directory")
            .join(".wachi")
    }

    pub fn tasks_dir() -> PathBuf {
        Self::wachi_dir().join("tasks")
    }
}
