use alloy::primitives::Address;
use eyre::{bail, Result};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

use crate::chains::Chain;
use crate::config::WachiConfig;

// === Alchemy getAssetTransfers response types ===

#[derive(Debug, Deserialize)]
struct AlchemyResponse {
    result: Option<AlchemyResult>,
    error: Option<AlchemyError>,
}

#[derive(Debug, Deserialize)]
struct AlchemyResult {
    transfers: Vec<AlchemyTransfer>,
}

#[derive(Debug, Deserialize)]
struct AlchemyError {
    message: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct AlchemyTransfer {
    hash: String,
    from: String,
    to: String,
    value: Option<f64>,
    asset: Option<String>,
    category: String,
    #[allow(dead_code)]
    raw_contract: Option<RawContract>,
    metadata: Option<TransferMetadata>,
    block_num: Option<String>,
}

#[derive(Debug, Deserialize)]
struct RawContract {
    #[allow(dead_code)]
    value: Option<String>,
    #[allow(dead_code)]
    address: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct TransferMetadata {
    block_timestamp: Option<String>,
}

// === Output types ===

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FundingTree {
    pub target_address: String,
    pub starting_chain: String,
    pub depth: u32,
    pub tree: FundingNode,
    pub summary: FundingSummary,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FundingNode {
    pub address: String,
    pub chain: String,
    pub is_contract: bool,
    pub label: Option<String>,
    pub incoming_transfers: Vec<FundingTransfer>,
    pub outgoing_transfers: Vec<FundingTransfer>,
    pub children: Vec<FundingNode>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FundingTransfer {
    pub tx_hash: String,
    pub from: String,
    pub to: String,
    pub value: f64,
    pub asset: String,
    pub category: String,
    pub chain: String,
    pub timestamp: Option<String>,
    pub block_number: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FundingSummary {
    pub total_addresses_traced: usize,
    pub total_transfers_found: usize,
    pub max_depth_reached: u32,
    pub chains_traced: Vec<String>,
    pub funding_sources: Vec<FundingSource>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FundingSource {
    pub address: String,
    pub chain: String,
    pub is_contract: bool,
    pub label: Option<String>,
    pub total_eth_sent: f64,
    pub transfer_count: usize,
}

/// Known contract labels and bridge detection
struct AddressInfo {
    label: Option<String>,
    /// If this is a bridge, what's the origin chain to trace on
    bridge_origin_chain: Option<Chain>,
    /// Is this a terminal node (mixer, exchange) — don't recurse
    is_terminal: bool,
}

fn classify_address(addr: &str, current_chain: &Chain) -> AddressInfo {
    let addr_lower = addr.to_lowercase();
    match addr_lower.as_str() {
        // === Tornado Cash (Ethereum L1 only) ===
        "0x12d66f87a04a9e220743712ce6d9bb1b5616b8fc" => AddressInfo {
            label: Some("Tornado Cash (0.1 ETH)".into()),
            bridge_origin_chain: None,
            is_terminal: true,
        },
        "0x47ce0c6ed5b0ce3d3a51fdb1c52dc66a7c3c2936" => AddressInfo {
            label: Some("Tornado Cash (1 ETH)".into()),
            bridge_origin_chain: None,
            is_terminal: true,
        },
        "0x910cbd523d972eb0a6f4cae4618ad62622b39dbf" => AddressInfo {
            label: Some("Tornado Cash (10 ETH)".into()),
            bridge_origin_chain: None,
            is_terminal: true,
        },
        "0xa160cdab225685da1d56aa342ad8841c3b53f291" => AddressInfo {
            label: Some("Tornado Cash (100 ETH)".into()),
            bridge_origin_chain: None,
            is_terminal: true,
        },
        "0xd90e2f925da726b50c4ed8d0fb90ad053324f31b" => AddressInfo {
            label: Some("Tornado Cash Router".into()),
            bridge_origin_chain: None,
            is_terminal: true,
        },

        // === Bridge contracts (cross-chain traces) ===
        // LiFi Diamond - deployed on multiple chains
        "0x1231deb6f5749ef6ce6943a275a1d3e7486f4eae" => AddressInfo {
            label: Some("LiFi Diamond (Bridge Aggregator)".into()),
            bridge_origin_chain: None, // Don't auto-trace, it's an aggregator
            is_terminal: true,
        },
        "0x3a23f943181408eac424116af7b7790c94cb97a5" => AddressInfo {
            label: Some("Socket Gateway (Bridge)".into()),
            bridge_origin_chain: None,
            is_terminal: true,
        },
        // Arbitrum L1 → L2 bridge: if we see this on Arbitrum, trace L1
        "0x4dbd4fc535ac27206064b68ffcf827b0a60bab3f" => AddressInfo {
            label: Some("Arbitrum Delayed Inbox (L1→L2)".into()),
            bridge_origin_chain: Some(Chain::Ethereum),
            is_terminal: false,
        },
        "0x8315177ab297ba92a06054ce80a67ed4dbd7ed3a" => AddressInfo {
            label: Some("Arbitrum Bridge (L1)".into()),
            bridge_origin_chain: Some(Chain::Ethereum),
            is_terminal: false,
        },
        // Arbitrum L2 aliased addresses (when L1 sender appears on L2 with offset)
        "0x1111111111111111111111111111111111111111" => AddressInfo {
            label: Some("Arbitrum Retryable Ticket".into()),
            bridge_origin_chain: Some(Chain::Ethereum),
            is_terminal: false,
        },
        // Base / Optimism bridge
        "0x3154cf16ccdb4c6d922629664174b904d80f2c35" => AddressInfo {
            label: Some("Base Bridge (L1)".into()),
            bridge_origin_chain: Some(Chain::Ethereum),
            is_terminal: false,
        },
        "0x49048044d57e1c92a77f79988d21fa8faf74e97e" => AddressInfo {
            label: Some("Base Portal (L1→L2)".into()),
            bridge_origin_chain: Some(Chain::Ethereum),
            is_terminal: false,
        },
        "0x99c9fc46f92e8a1c0dec1b1747d010903e884be1" => AddressInfo {
            label: Some("Optimism Gateway (L1→L2)".into()),
            bridge_origin_chain: Some(Chain::Ethereum),
            is_terminal: false,
        },

        // === CEX hot wallets (terminal) ===
        "0x28c6c06298d514db089934071355e5743bf21d60" => AddressInfo {
            label: Some("Binance Hot Wallet".into()),
            bridge_origin_chain: None,
            is_terminal: true,
        },
        "0x21a31ee1afc51d94c2efccaa2092ad1028285549" => AddressInfo {
            label: Some("Binance Hot Wallet 2".into()),
            bridge_origin_chain: None,
            is_terminal: true,
        },
        "0xdfd5293d8e347dfe59e90efd55b2956a1343963d" => AddressInfo {
            label: Some("Binance Hot Wallet 3".into()),
            bridge_origin_chain: None,
            is_terminal: true,
        },
        "0x56eddb7aa87536c09ccc2793473599fd21a8b17f" => AddressInfo {
            label: Some("Binance Hot Wallet 4".into()),
            bridge_origin_chain: None,
            is_terminal: true,
        },
        "0x9696f59e4d72e237be84ffd425dcad154bf96976" => AddressInfo {
            label: Some("Binance Hot Wallet 5".into()),
            bridge_origin_chain: None,
            is_terminal: true,
        },
        "0x4976a4a02f38326660d17bf34b431dc6e2eb2327" => AddressInfo {
            label: Some("Binance Hot Wallet 6".into()),
            bridge_origin_chain: None,
            is_terminal: true,
        },
        "0xf977814e90da44bfa03b6295a0616a897441acec" => AddressInfo {
            label: Some("Binance Wallet".into()),
            bridge_origin_chain: None,
            is_terminal: true,
        },
        "0x71660c4005ba85c37ccec55d0c4493e66fe775d3" => AddressInfo {
            label: Some("Coinbase".into()),
            bridge_origin_chain: None,
            is_terminal: true,
        },
        "0xa9d1e08c7793af67e9d92fe308d5697fb81d3e43" => AddressInfo {
            label: Some("Coinbase Commerce".into()),
            bridge_origin_chain: None,
            is_terminal: true,
        },
        "0x503828976d22510aad0201ac7ec88293211d23da" => AddressInfo {
            label: Some("Coinbase 3".into()),
            bridge_origin_chain: None,
            is_terminal: true,
        },
        "0xddfabcdc4d8ffc6d5beaf154f18b778f892a0740" => AddressInfo {
            label: Some("Coinbase 4".into()),
            bridge_origin_chain: None,
            is_terminal: true,
        },
        "0x6cc5f688a315f3dc28a7781717a9a798a59fda7b" => AddressInfo {
            label: Some("OKX".into()),
            bridge_origin_chain: None,
            is_terminal: true,
        },
        "0x236f233db3f9270f8b4b93dd35cc3ceb2d2850e7" => AddressInfo {
            label: Some("OKX 2".into()),
            bridge_origin_chain: None,
            is_terminal: true,
        },
        "0x6fc82a5fe25a5cdb58bc74600a40a69c065263f8" => AddressInfo {
            label: Some("Kraken".into()),
            bridge_origin_chain: None,
            is_terminal: true,
        },
        "0x2910543af39aba0cd09dbb2d50200b3e800a63d2" => AddressInfo {
            label: Some("Kraken 2".into()),
            bridge_origin_chain: None,
            is_terminal: true,
        },
        "0xae2fc483527b8ef99eb5d9b44875f005ba1fae13" => AddressInfo {
            label: Some("Kraken 3".into()),
            bridge_origin_chain: None,
            is_terminal: true,
        },
        "0x53d284357ec70ce289d6d64134dfac8e511c8a3d" => AddressInfo {
            label: Some("Kraken 4".into()),
            bridge_origin_chain: None,
            is_terminal: true,
        },
        "0x2b5634c42055806a59e9107ed44d43c426e58258" => AddressInfo {
            label: Some("KuCoin".into()),
            bridge_origin_chain: None,
            is_terminal: true,
        },
        "0x689c56aef474df92d44a1b70850f808488f9769c" => AddressInfo {
            label: Some("KuCoin 2".into()),
            bridge_origin_chain: None,
            is_terminal: true,
        },
        "0xd24400ae8bfebb18ca49be86258a3c749cf46853" => AddressInfo {
            label: Some("Gemini".into()),
            bridge_origin_chain: None,
            is_terminal: true,
        },
        "0x0d0707963952f2fba59dd06f2b425ace40b492fe" => AddressInfo {
            label: Some("Gate.io".into()),
            bridge_origin_chain: None,
            is_terminal: true,
        },
        "0xba214c1c1928a32bffe790263e38b4af9bfcd659" => AddressInfo {
            label: Some("Railgun".into()),
            bridge_origin_chain: None,
            is_terminal: true,
        },

        _ => {
            // Check if this might be an L2 deposit on the destination chain
            // (funds appearing from the zero address on L2 = bridge deposit)
            if addr_lower == "0x0000000000000000000000000000000000000000" {
                let origin = match current_chain {
                    Chain::Arbitrum | Chain::Base | Chain::Optimism => Some(Chain::Ethereum),
                    _ => None,
                };
                AddressInfo {
                    label: Some("Native Bridge Deposit".into()),
                    bridge_origin_chain: origin,
                    is_terminal: origin.is_none(),
                }
            } else {
                AddressInfo {
                    label: None,
                    bridge_origin_chain: None,
                    is_terminal: false,
                }
            }
        }
    }
}

async fn fetch_transfers(
    rpc_url: &str,
    address: &str,
    direction: &str,
) -> Result<Vec<AlchemyTransfer>> {
    let client = reqwest::Client::new();

    let mut params = serde_json::Map::new();
    match direction {
        "incoming" => {
            params.insert("toAddress".into(), serde_json::json!(address));
        }
        "outgoing" => {
            params.insert("fromAddress".into(), serde_json::json!(address));
        }
        _ => bail!("Invalid direction"),
    }
    params.insert(
        "category".into(),
        serde_json::json!(["external", "internal"]),
    );
    params.insert("withMetadata".into(), serde_json::json!(true));
    params.insert("order".into(), serde_json::json!("asc"));
    params.insert("maxCount".into(), serde_json::json!("0x64"));

    let body = serde_json::json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "alchemy_getAssetTransfers",
        "params": [params]
    });

    let resp = client
        .post(rpc_url)
        .json(&body)
        .send()
        .await?
        .json::<AlchemyResponse>()
        .await?;

    if let Some(err) = resp.error {
        bail!("Alchemy API error: {}", err.message);
    }

    Ok(resp.result.map(|r| r.transfers).unwrap_or_default())
}

async fn is_contract_rpc(rpc_url: &str, address: &str) -> bool {
    let client = reqwest::Client::new();
    let body = serde_json::json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "eth_getCode",
        "params": [address, "latest"]
    });

    match client.post(rpc_url).json(&body).send().await {
        Ok(r) => match r.json::<serde_json::Value>().await {
            Ok(v) => {
                if let Some(code) = v["result"].as_str() {
                    code != "0x" && code.len() > 2
                } else {
                    false
                }
            }
            Err(_) => false,
        },
        Err(_) => false,
    }
}

fn trace_address_recursive<'a>(
    config: &'a WachiConfig,
    chain: &'a Chain,
    address: &'a str,
    depth: u32,
    max_depth: u32,
    visited: &'a mut HashSet<String>,
    chains_traced: &'a mut HashSet<String>,
) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<FundingNode>> + Send + 'a>> {
    Box::pin(async move {
    let visit_key = format!("{}:{}", chain.prefix(), address.to_lowercase());
    visited.insert(visit_key);
    chains_traced.insert(chain.to_string());

    let rpc_url = config.rpc_url(chain);
    let addr_lower = address.to_lowercase();
    let contract = is_contract_rpc(&rpc_url, address).await;
    let info = classify_address(&addr_lower, chain);

    // Fetch incoming transfers
    let transfers = fetch_transfers(&rpc_url, address, "incoming").await?;
    let incoming: Vec<FundingTransfer> = transfers
        .iter()
        .filter(|t| t.value.unwrap_or(0.0) > 0.0)
        .map(|t| FundingTransfer {
            tx_hash: t.hash.clone(),
            from: t.from.clone(),
            to: t.to.clone(),
            value: t.value.unwrap_or(0.0),
            asset: t.asset.clone().unwrap_or_else(|| "ETH".into()),
            category: t.category.clone(),
            chain: chain.to_string(),
            timestamp: t.metadata.as_ref().and_then(|m| m.block_timestamp.clone()),
            block_number: t.block_num.clone(),
        })
        .collect();

    // Fetch outgoing transfers
    let out_transfers = fetch_transfers(&rpc_url, address, "outgoing").await?;
    let outgoing: Vec<FundingTransfer> = out_transfers
        .iter()
        .filter(|t| t.value.unwrap_or(0.0) > 0.0)
        .map(|t| FundingTransfer {
            tx_hash: t.hash.clone(),
            from: t.from.clone(),
            to: t.to.clone(),
            value: t.value.unwrap_or(0.0),
            asset: t.asset.clone().unwrap_or_else(|| "ETH".into()),
            category: t.category.clone(),
            chain: chain.to_string(),
            timestamp: t.metadata.as_ref().and_then(|m| m.block_timestamp.clone()),
            block_number: t.block_num.clone(),
        })
        .collect();

    // Recurse into funders
    let mut children = Vec::new();
    if depth < max_depth {
        let mut funder_addrs: Vec<String> = incoming
            .iter()
            .map(|t| t.from.to_lowercase())
            .collect::<HashSet<_>>()
            .into_iter()
            .collect();
        funder_addrs.sort();

        for funder in &funder_addrs {
            let funder_visit_key = format!("{}:{}", chain.prefix(), funder);
            if visited.contains(&funder_visit_key) {
                continue;
            }

            let funder_info = classify_address(funder, chain);

            if funder_info.is_terminal {
                // Terminal node — just add label, don't recurse
                let funder_contract = is_contract_rpc(&rpc_url, funder).await;
                visited.insert(funder_visit_key);
                children.push(FundingNode {
                    address: funder.clone(),
                    chain: chain.to_string(),
                    is_contract: funder_contract,
                    label: funder_info.label,
                    incoming_transfers: vec![],
                    outgoing_transfers: vec![],
                    children: vec![],
                });
                continue;
            }

            // Cross-chain: if this is a bridge, trace on the origin chain
            if let Some(origin_chain) = &funder_info.bridge_origin_chain {
                let origin_rpc = config.rpc_url(origin_chain);
                if origin_rpc.contains("alchemy.com") {
                    // Trace the TARGET address on the origin chain (the same address bridged from L1)
                    let origin_visit_key =
                        format!("{}:{}", origin_chain.prefix(), address.to_lowercase());
                    if !visited.contains(&origin_visit_key) {
                        tracing::info!(
                            "Cross-chain trace: {} on {} → tracing {} on {}",
                            funder,
                            chain,
                            address,
                            origin_chain
                        );
                        match trace_address_recursive(
                            config,
                            origin_chain,
                            address,
                            depth + 1,
                            max_depth,
                            visited,
                            chains_traced,
                        )
                        .await
                        {
                            Ok(cross_chain_node) => {
                                // Add bridge label
                                let funder_contract = is_contract_rpc(&rpc_url, funder).await;
                                let bridge_node = FundingNode {
                                    address: funder.clone(),
                                    chain: chain.to_string(),
                                    is_contract: funder_contract,
                                    label: funder_info.label,
                                    incoming_transfers: vec![],
                                    outgoing_transfers: vec![],
                                    children: vec![cross_chain_node],
                                };
                                children.push(bridge_node);
                                continue;
                            }
                            Err(e) => {
                                tracing::warn!(
                                    "Cross-chain trace failed for {} on {}: {}",
                                    address,
                                    origin_chain,
                                    e
                                );
                            }
                        }
                    }
                }
            }

            // Normal same-chain recursion
            match trace_address_recursive(
                config,
                chain,
                funder,
                depth + 1,
                max_depth,
                visited,
                chains_traced,
            )
            .await
            {
                Ok(child) => children.push(child),
                Err(e) => {
                    tracing::warn!("Failed to trace {}: {}", funder, e);
                    visited.insert(funder_visit_key);
                    children.push(FundingNode {
                        address: funder.clone(),
                        chain: chain.to_string(),
                        is_contract: false,
                        label: Some(format!("trace_error: {}", e)),
                        incoming_transfers: vec![],
                        outgoing_transfers: vec![],
                        children: vec![],
                    });
                }
            }
        }
    }

    Ok(FundingNode {
        address: addr_lower,
        chain: chain.to_string(),
        is_contract: contract,
        label: info.label,
        incoming_transfers: incoming,
        outgoing_transfers: outgoing,
        children,
    })
    }) // close Box::pin(async move {
}

fn collect_sources(node: &FundingNode, sources: &mut Vec<FundingSource>) {
    let mut funder_map: std::collections::HashMap<String, (f64, usize, String)> =
        std::collections::HashMap::new();
    for t in &node.incoming_transfers {
        let key = format!("{}:{}", t.chain, t.from.to_lowercase());
        let entry = funder_map
            .entry(key)
            .or_insert((0.0, 0, t.chain.clone()));
        if t.asset == "ETH" {
            entry.0 += t.value;
        }
        entry.1 += 1;
    }

    for (key, (eth, count, chain_name)) in &funder_map {
        if !sources.iter().any(|s| format!("{}:{}", s.chain, s.address) == *key) {
            let addr = key.split(':').nth(1).unwrap_or("").to_string();
            // Determine chain enum for classification
            let chain_for_classify = if chain_name.contains("Arbitrum") {
                Chain::Arbitrum
            } else if chain_name.contains("Base") {
                Chain::Base
            } else if chain_name.contains("Optimism") {
                Chain::Optimism
            } else {
                Chain::Ethereum
            };
            let info = classify_address(&addr, &chain_for_classify);
            sources.push(FundingSource {
                address: addr,
                chain: chain_name.clone(),
                is_contract: node
                    .children
                    .iter()
                    .find(|c| c.address == key.split(':').nth(1).unwrap_or(""))
                    .map(|c| c.is_contract)
                    .unwrap_or(false),
                label: info.label,
                total_eth_sent: *eth,
                transfer_count: *count,
            });
        }
    }

    for child in &node.children {
        collect_sources(child, sources);
    }
}

fn count_transfers(node: &FundingNode) -> usize {
    let mut count = node.incoming_transfers.len() + node.outgoing_transfers.len();
    for child in &node.children {
        count += count_transfers(child);
    }
    count
}

fn max_depth_reached(node: &FundingNode, current: u32) -> u32 {
    let mut max = current;
    for child in &node.children {
        let child_depth = max_depth_reached(child, current + 1);
        if child_depth > max {
            max = child_depth;
        }
    }
    max
}

pub async fn trace_funding(
    chain: &Chain,
    address: &str,
    depth: u32,
) -> Result<FundingTree> {
    let config = WachiConfig::load()?;
    let rpc_url = config.rpc_url(chain);

    if !rpc_url.contains("alchemy.com") {
        bail!(
            "Funding trace requires an Alchemy RPC endpoint. Current RPC for {} is: {}. \
             Set an Alchemy URL in ~/.wachi/config.toml under [rpc_overrides].",
            chain,
            rpc_url
        );
    }

    let _addr: Address = address
        .parse()
        .map_err(|e| eyre::eyre!("Invalid address '{}': {}", address, e))?;
    let addr_str = format!("{:#x}", _addr);

    let mut visited = HashSet::new();
    let mut chains_traced = HashSet::new();
    let tree = trace_address_recursive(
        &config,
        chain,
        &addr_str,
        0,
        depth,
        &mut visited,
        &mut chains_traced,
    )
    .await?;

    let mut sources = Vec::new();
    collect_sources(&tree, &mut sources);
    sources.sort_by(|a, b| b.total_eth_sent.partial_cmp(&a.total_eth_sent).unwrap());

    let total_transfers = count_transfers(&tree);
    let max_depth = max_depth_reached(&tree, 0);

    let mut chains_list: Vec<String> = chains_traced.into_iter().collect();
    chains_list.sort();

    let summary = FundingSummary {
        total_addresses_traced: visited.len(),
        total_transfers_found: total_transfers,
        max_depth_reached: max_depth,
        chains_traced: chains_list,
        funding_sources: sources,
    };

    Ok(FundingTree {
        target_address: addr_str,
        starting_chain: chain.to_string(),
        depth,
        tree,
        summary,
    })
}
