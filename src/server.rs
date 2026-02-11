use rmcp::handler::server::router::tool::ToolRouter;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::ServerInfo;
use rmcp::{ServerHandler, tool, tool_handler, tool_router};
use schemars::JsonSchema;
use serde::Deserialize;

use crate::analyzer::AnalyzerContext;
use crate::chains::{Chain, TxId};
use crate::storage::TaskStorage;

#[derive(Debug, Clone, Deserialize, JsonSchema)]
pub struct TxIdParam {
    /// Transaction ID in format "chain:tx_hash" (e.g. "arb:0x1234...")
    pub tx_id: String,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
pub struct FundFlowParam {
    /// Transaction ID in format "chain:tx_hash" (e.g. "arb:0x1234...")
    pub tx_id: String,
    /// Include internal ETH transfers via debug_traceTransaction (requires archive/trace RPC)
    #[serde(default)]
    pub include_traces: bool,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
pub struct TraceFundingParam {
    /// Address to trace funding for (e.g. "0x1234...")
    pub address: String,
    /// Chain to start tracing on (arb, eth, base, opt)
    pub chain: String,
    /// How many levels deep to trace (default: 3, max: 5). Will cross chains when bridges are detected.
    #[serde(default = "default_depth")]
    pub depth: u32,
}

fn default_depth() -> u32 {
    3
}

#[derive(Clone)]
pub struct WachiServer {
    tool_router: ToolRouter<Self>,
}

impl WachiServer {
    pub fn new() -> Self {
        Self {
            tool_router: Self::tool_router(),
        }
    }
}

#[tool_router]
impl WachiServer {
    #[tool(
        name = "wachi_analyze_tx",
        description = "Fetch and analyze a blockchain transaction. Retrieves transaction data, receipt, and block timestamp. Saves tx_info.json to the task folder."
    )]
    async fn analyze_tx(
        &self,
        Parameters(params): Parameters<TxIdParam>,
    ) -> Result<String, String> {
        self.do_analyze_tx(&params.tx_id)
            .await
            .map_err(|e| format!("Error: {}", e))
    }

    #[tool(
        name = "wachi_fund_flow",
        description = "Analyze fund flows in a transaction: ERC20 transfers, native ETH transfers, and optionally internal transfers via traces. Saves fund_flow.json to the task folder."
    )]
    async fn fund_flow(
        &self,
        Parameters(params): Parameters<FundFlowParam>,
    ) -> Result<String, String> {
        self.do_fund_flow(&params.tx_id, params.include_traces)
            .await
            .map_err(|e| format!("Error: {}", e))
    }

    #[tool(
        name = "wachi_contracts",
        description = "Identify contracts and EOAs involved in a transaction. Detects EIP-1967 proxies. Saves contracts.json to the task folder."
    )]
    async fn contracts(
        &self,
        Parameters(params): Parameters<TxIdParam>,
    ) -> Result<String, String> {
        self.do_contracts(&params.tx_id)
            .await
            .map_err(|e| format!("Error: {}", e))
    }

    #[tool(
        name = "wachi_address_analysis",
        description = "Analyze all addresses involved in a transaction: balances, transaction counts, roles. Saves addresses.json to the task folder."
    )]
    async fn address_analysis(
        &self,
        Parameters(params): Parameters<TxIdParam>,
    ) -> Result<String, String> {
        self.do_address_analysis(&params.tx_id)
            .await
            .map_err(|e| format!("Error: {}", e))
    }

    #[tool(
        name = "wachi_get_task",
        description = "Load all analysis files from a transaction's task folder into a unified response."
    )]
    async fn get_task(
        &self,
        Parameters(params): Parameters<TxIdParam>,
    ) -> Result<String, String> {
        self.do_get_task(&params.tx_id)
            .await
            .map_err(|e| format!("Error: {}", e))
    }

    #[tool(
        name = "wachi_list_tasks",
        description = "List all analyzed transaction tasks with their available analysis files."
    )]
    async fn list_tasks(&self) -> Result<String, String> {
        self.do_list_tasks()
            .await
            .map_err(|e| format!("Error: {}", e))
    }

    #[tool(
        name = "wachi_trace_funding",
        description = "Trace the funding origin of an address. Recursively follows incoming ETH transfers backwards to find the original source of funds (exchanges, mixers, bridges). Cross-chain aware: automatically traces through bridges to L1 Ethereum. Requires Alchemy RPC. Saves funding_tree.json."
    )]
    async fn trace_funding(
        &self,
        Parameters(params): Parameters<TraceFundingParam>,
    ) -> Result<String, String> {
        self.do_trace_funding(&params.address, &params.chain, params.depth)
            .await
            .map_err(|e| format!("Error: {}", e))
    }
}

impl WachiServer {
    async fn do_analyze_tx(&self, tx_id_str: &str) -> eyre::Result<String> {
        let tx_id = TxId::parse(tx_id_str)?;
        let ctx = AnalyzerContext::new()?;
        let info = crate::analyzer::tx_info::analyze_tx(&ctx, &tx_id).await?;
        Ok(serde_json::to_string_pretty(&info)?)
    }

    async fn do_fund_flow(&self, tx_id_str: &str, include_traces: bool) -> eyre::Result<String> {
        let tx_id = TxId::parse(tx_id_str)?;
        let ctx = AnalyzerContext::new()?;
        let flow =
            crate::analyzer::fund_flow::analyze_fund_flow(&ctx, &tx_id, include_traces).await?;
        Ok(serde_json::to_string_pretty(&flow)?)
    }

    async fn do_contracts(&self, tx_id_str: &str) -> eyre::Result<String> {
        let tx_id = TxId::parse(tx_id_str)?;
        let ctx = AnalyzerContext::new()?;
        let analysis = crate::analyzer::contracts::analyze_contracts(&ctx, &tx_id).await?;
        Ok(serde_json::to_string_pretty(&analysis)?)
    }

    async fn do_address_analysis(&self, tx_id_str: &str) -> eyre::Result<String> {
        let tx_id = TxId::parse(tx_id_str)?;
        let ctx = AnalyzerContext::new()?;
        let analysis = crate::analyzer::addresses::analyze_addresses(&ctx, &tx_id).await?;
        Ok(serde_json::to_string_pretty(&analysis)?)
    }

    async fn do_get_task(&self, tx_id_str: &str) -> eyre::Result<String> {
        let tx_id = TxId::parse(tx_id_str)?;
        let storage = TaskStorage::for_tx(&tx_id)?;
        let files = storage.list_files()?;

        let mut result = serde_json::Map::new();
        result.insert(
            "task".to_string(),
            serde_json::Value::String(tx_id.to_string_full()),
        );
        result.insert(
            "folder".to_string(),
            serde_json::Value::String(tx_id.folder_name()),
        );

        let mut analyses = serde_json::Map::new();
        for file in &files {
            if let Ok(Some(data)) = storage.load_json::<serde_json::Value>(file) {
                analyses.insert(file.clone(), data);
            }
        }
        result.insert("analyses".to_string(), serde_json::Value::Object(analyses));
        result.insert(
            "available_files".to_string(),
            serde_json::to_value(&files)?,
        );

        Ok(serde_json::to_string_pretty(&serde_json::Value::Object(
            result,
        ))?)
    }

    async fn do_list_tasks(&self) -> eyre::Result<String> {
        let tasks = TaskStorage::list_all_tasks()?;
        Ok(serde_json::to_string_pretty(&tasks)?)
    }

    async fn do_trace_funding(
        &self,
        address: &str,
        chain_prefix: &str,
        depth: u32,
    ) -> eyre::Result<String> {
        let chain = Chain::from_prefix(chain_prefix)?;
        let depth = depth.min(5); // Cap at 5 to avoid runaway recursion
        let tree =
            crate::analyzer::funding::trace_funding(&chain, address, depth).await?;

        // Save to a per-address folder under tasks
        let addr_short = if address.len() > 10 {
            &address[..10]
        } else {
            address
        };
        let folder_name = format!("funding_{}_{}", chain.prefix(), addr_short);
        let task_dir = crate::config::WachiConfig::tasks_dir().join(&folder_name);
        std::fs::create_dir_all(&task_dir)?;
        let json = serde_json::to_string_pretty(&tree)?;
        std::fs::write(task_dir.join("funding_tree.json"), &json)?;

        Ok(json)
    }
}

#[tool_handler]
impl ServerHandler for WachiServer {
    fn get_info(&self) -> ServerInfo {
        ServerInfo {
            instructions: Some("Wachi - Blockchain Transaction OSINT MCP Server. Analyze EVM transactions with: wachi_analyze_tx, wachi_fund_flow, wachi_contracts, wachi_address_analysis, wachi_get_task, wachi_list_tasks. Trace funding origins with: wachi_trace_funding. Use tx_id format: 'chain:0xhash' (chains: arb, eth, base, opt).".into()),
            ..Default::default()
        }
    }
}
