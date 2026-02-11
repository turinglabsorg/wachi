use alloy::primitives::{Address, U256};
use alloy::providers::Provider;
use eyre::Result;
use std::collections::{HashMap, HashSet};

use crate::chains::TxId;
use crate::storage::TaskStorage;
use crate::types::{ContractInfo, ContractsAnalysis, ContractsSummary};

use super::AnalyzerContext;

// EIP-1967 implementation slot:
// bytes32(uint256(keccak256('eip1967.proxy.implementation')) - 1)
const IMPLEMENTATION_SLOT: U256 = U256::from_be_bytes([
    0x36, 0x08, 0x94, 0xa1, 0x38, 0x4a, 0xf3, 0x41, 0x53, 0x11, 0x0d, 0x08, 0xe0, 0x4e, 0x37,
    0x68, 0x35, 0x50, 0x42, 0x49, 0x4b, 0x59, 0xf6, 0xcb, 0xbe, 0x0a, 0x52, 0x53, 0x81, 0xa6,
    0x6c, 0xbf,
]);

pub async fn analyze_contracts(ctx: &AnalyzerContext, tx_id: &TxId) -> Result<ContractsAnalysis> {
    let provider = ctx.provider(&tx_id.chain).await?;
    let storage = TaskStorage::for_tx(tx_id)?;

    // Collect addresses from tx, receipt, and fund_flow
    let mut addresses = HashSet::new();
    let mut address_roles: HashMap<Address, Vec<String>> = HashMap::new();

    // Load tx_info
    if let Some(tx_info) = storage.load_json::<crate::types::TxInfo>("tx_info.json")? {
        if let Ok(from) = tx_info.from.parse::<Address>() {
            addresses.insert(from);
            address_roles.entry(from).or_default().push("caller".into());
        }
        if let Some(to_str) = &tx_info.to {
            if let Ok(to) = to_str.parse::<Address>() {
                addresses.insert(to);
                address_roles.entry(to).or_default().push("to".into());
            }
        }
    }

    // Load fund_flow for token addresses
    if let Some(fund_flow) = storage.load_json::<crate::types::FundFlow>("fund_flow.json")? {
        for transfer in &fund_flow.erc20_transfers {
            if let Ok(token) = transfer.token_address.parse::<Address>() {
                addresses.insert(token);
                address_roles
                    .entry(token)
                    .or_default()
                    .push("token".into());
            }
            if let Ok(from) = transfer.from.parse::<Address>() {
                addresses.insert(from);
            }
            if let Ok(to) = transfer.to.parse::<Address>() {
                addresses.insert(to);
            }
        }
    } else {
        // If no fund_flow, fetch receipt directly for log addresses
        if let Some(receipt) = provider.get_transaction_receipt(tx_id.hash).await? {
            for log in receipt.inner.logs() {
                addresses.insert(log.address());
            }
        }
    }

    // Analyze each address
    let mut contracts = Vec::new();
    let mut contract_count = 0;
    let mut eoa_count = 0;
    let mut proxy_count = 0;

    for addr in &addresses {
        let code = provider.get_code_at(*addr).await?;
        let is_contract = !code.is_empty();
        let code_size = code.len();

        let mut is_proxy = false;
        let mut implementation = None;

        if is_contract {
            contract_count += 1;

            // Check EIP-1967 proxy
            match provider
                .get_storage_at(*addr, IMPLEMENTATION_SLOT)
                .await
            {
                Ok(slot_value) => {
                    if !slot_value.is_zero() {
                        let impl_addr =
                            Address::from_slice(&slot_value.to_be_bytes::<32>()[12..]);
                        if !impl_addr.is_zero() {
                            is_proxy = true;
                            proxy_count += 1;
                            implementation = Some(format!("{:#x}", impl_addr));
                        }
                    }
                }
                Err(_) => {}
            }
        } else {
            eoa_count += 1;
        }

        let roles = address_roles
            .get(addr)
            .cloned()
            .unwrap_or_default()
            .into_iter()
            .collect::<HashSet<_>>()
            .into_iter()
            .collect();

        contracts.push(ContractInfo {
            address: format!("{:#x}", addr),
            is_contract,
            code_size,
            is_proxy,
            implementation,
            roles,
        });
    }

    contracts.sort_by(|a, b| a.address.cmp(&b.address));

    let analysis = ContractsAnalysis {
        tx_hash: format!("{:#x}", tx_id.hash),
        chain: tx_id.chain.to_string(),
        contracts,
        summary: ContractsSummary {
            total_addresses: addresses.len(),
            contracts: contract_count,
            eoas: eoa_count,
            proxies: proxy_count,
        },
    };

    storage.save_json("contracts.json", &analysis)?;
    Ok(analysis)
}
