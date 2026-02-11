use alloy::primitives::utils::format_ether;
use alloy::primitives::Address;
use alloy::providers::Provider;
use eyre::Result;
use futures::stream::{self, StreamExt};
use std::collections::{HashMap, HashSet};

use crate::chains::TxId;
use crate::storage::TaskStorage;
use crate::types::{AddressAnalysis, AddressInfo, AddressSummary};

use super::AnalyzerContext;

pub async fn analyze_addresses(ctx: &AnalyzerContext, tx_id: &TxId) -> Result<AddressAnalysis> {
    let provider = ctx.provider(&tx_id.chain).await?;
    let storage = TaskStorage::for_tx(tx_id)?;

    // Collect addresses and roles from prior analysis
    let mut addresses = HashSet::new();
    let mut address_roles: HashMap<Address, Vec<String>> = HashMap::new();

    // From tx_info
    if let Some(tx_info) = storage.load_json::<crate::types::TxInfo>("tx_info.json")? {
        if let Ok(from) = tx_info.from.parse::<Address>() {
            addresses.insert(from);
            address_roles
                .entry(from)
                .or_default()
                .push("sender".into());
        }
        if let Some(to_str) = &tx_info.to {
            if let Ok(to) = to_str.parse::<Address>() {
                addresses.insert(to);
                address_roles
                    .entry(to)
                    .or_default()
                    .push("receiver".into());
            }
        }
    }

    // From fund_flow
    if let Some(fund_flow) = storage.load_json::<crate::types::FundFlow>("fund_flow.json")? {
        for transfer in &fund_flow.erc20_transfers {
            if let Ok(token) = transfer.token_address.parse::<Address>() {
                addresses.insert(token);
                address_roles
                    .entry(token)
                    .or_default()
                    .push("token_contract".into());
            }
            if let Ok(from) = transfer.from.parse::<Address>() {
                addresses.insert(from);
                address_roles
                    .entry(from)
                    .or_default()
                    .push("source".into());
            }
            if let Ok(to) = transfer.to.parse::<Address>() {
                addresses.insert(to);
                address_roles
                    .entry(to)
                    .or_default()
                    .push("beneficiary".into());
            }
        }
    }

    // From contracts analysis
    if let Some(contracts) =
        storage.load_json::<crate::types::ContractsAnalysis>("contracts.json")?
    {
        for contract in &contracts.contracts {
            if let Ok(addr) = contract.address.parse::<Address>() {
                addresses.insert(addr);
                for role in &contract.roles {
                    address_roles.entry(addr).or_default().push(role.clone());
                }
            }
        }
    }

    let addr_list: Vec<Address> = addresses.into_iter().collect();

    // Prepare owned data for each address before spawning
    let tasks: Vec<(Address, Vec<String>)> = addr_list
        .iter()
        .map(|addr| {
            let roles = address_roles
                .get(addr)
                .cloned()
                .unwrap_or_default()
                .into_iter()
                .collect::<HashSet<_>>()
                .into_iter()
                .collect::<Vec<_>>();
            (*addr, roles)
        })
        .collect();

    // Concurrent RPC calls with buffer
    let results: Vec<AddressInfo> = stream::iter(tasks.into_iter())
        .map(|(addr, roles)| {
            let provider = provider.clone();
            async move {
                let balance = provider.get_balance(addr).await.unwrap_or_default();
                let tx_count = provider
                    .get_transaction_count(addr)
                    .await
                    .unwrap_or_default();
                let code = provider.get_code_at(addr).await.unwrap_or_default();
                let is_contract = !code.is_empty();

                AddressInfo {
                    address: format!("{:#x}", addr),
                    is_contract,
                    balance_wei: balance.to_string(),
                    balance_eth: format_ether(balance),
                    tx_count,
                    roles,
                }
            }
        })
        .buffer_unordered(5)
        .collect()
        .await;

    let mut addr_infos = Vec::new();
    let mut sender_count = 0;
    let mut receiver_count = 0;
    let mut contract_count = 0;
    let mut eoa_count = 0;

    for info in results {
        if info.roles.contains(&"sender".to_string()) {
            sender_count += 1;
        }
        if info.roles.contains(&"receiver".to_string()) {
            receiver_count += 1;
        }
        if info.is_contract {
            contract_count += 1;
        } else {
            eoa_count += 1;
        }
        addr_infos.push(info);
    }

    addr_infos.sort_by(|a, b| a.address.cmp(&b.address));

    let analysis = AddressAnalysis {
        tx_hash: format!("{:#x}", tx_id.hash),
        chain: tx_id.chain.to_string(),
        addresses: addr_infos.clone(),
        summary: AddressSummary {
            total_addresses: addr_infos.len(),
            senders: sender_count,
            receivers: receiver_count,
            contracts: contract_count,
            eoas: eoa_count,
        },
    };

    storage.save_json("addresses.json", &analysis)?;
    Ok(analysis)
}
