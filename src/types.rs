use serde::{Deserialize, Serialize};

// === tx_info.json ===

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TxInfo {
    pub chain: String,
    pub tx_hash: String,
    pub block_number: u64,
    pub timestamp: String,
    pub from: String,
    pub to: Option<String>,
    pub value_wei: String,
    pub value_eth: String,
    pub gas_used: u64,
    pub gas_price_gwei: String,
    pub gas_cost_eth: String,
    pub method_id: Option<String>,
    pub status: String,
    pub log_count: usize,
    pub nonce: u64,
    pub explorer_url: String,
}

// === fund_flow.json ===

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FundFlow {
    pub tx_hash: String,
    pub chain: String,
    pub native_transfer: Option<NativeTransfer>,
    pub erc20_transfers: Vec<Erc20Transfer>,
    pub internal_transfers: Vec<InternalTransfer>,
    pub summary: FlowSummary,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NativeTransfer {
    pub from: String,
    pub to: String,
    pub value_wei: String,
    pub value_eth: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Erc20Transfer {
    pub token_address: String,
    pub token_symbol: Option<String>,
    pub token_decimals: Option<u8>,
    pub from: String,
    pub to: String,
    pub value_raw: String,
    pub value_formatted: Option<String>,
    pub log_index: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InternalTransfer {
    pub from: String,
    pub to: String,
    pub value_wei: String,
    pub value_eth: String,
    pub call_type: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FlowSummary {
    pub total_erc20_transfers: usize,
    pub unique_tokens: usize,
    pub unique_addresses: usize,
    pub has_internal_transfers: bool,
}

// === contracts.json ===

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContractsAnalysis {
    pub tx_hash: String,
    pub chain: String,
    pub contracts: Vec<ContractInfo>,
    pub summary: ContractsSummary,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContractInfo {
    pub address: String,
    pub is_contract: bool,
    pub code_size: usize,
    pub is_proxy: bool,
    pub implementation: Option<String>,
    pub roles: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContractsSummary {
    pub total_addresses: usize,
    pub contracts: usize,
    pub eoas: usize,
    pub proxies: usize,
}

// === addresses.json ===

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AddressAnalysis {
    pub tx_hash: String,
    pub chain: String,
    pub addresses: Vec<AddressInfo>,
    pub summary: AddressSummary,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AddressInfo {
    pub address: String,
    pub is_contract: bool,
    pub balance_wei: String,
    pub balance_eth: String,
    pub tx_count: u64,
    pub roles: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AddressSummary {
    pub total_addresses: usize,
    pub senders: usize,
    pub receivers: usize,
    pub contracts: usize,
    pub eoas: usize,
}
