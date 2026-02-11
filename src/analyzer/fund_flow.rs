use alloy::consensus::Transaction as TxTrait;
use alloy::network::TransactionResponse;
use alloy::primitives::utils::format_ether;
use alloy::primitives::{Address, B256, U256};
use alloy::providers::ext::DebugApi;
use alloy::providers::Provider;
use alloy::sol;
use alloy::sol_types::SolEvent;
use eyre::Result;
use std::collections::HashSet;

use crate::chains::TxId;
use crate::storage::TaskStorage;
use crate::types::{Erc20Transfer, FlowSummary, FundFlow, InternalTransfer, NativeTransfer};

use super::AnalyzerContext;

// ERC20 Transfer event signature
sol! {
    event Transfer(address indexed from, address indexed to, uint256 value);
}

// ERC20 metadata interface
sol! {
    #[sol(rpc)]
    interface IERC20Meta {
        function symbol() external view returns (string);
        function decimals() external view returns (uint8);
    }
}

pub async fn analyze_fund_flow(
    ctx: &AnalyzerContext,
    tx_id: &TxId,
    include_traces: bool,
) -> Result<FundFlow> {
    let provider = ctx.provider(&tx_id.chain).await?;
    let storage = TaskStorage::for_tx(tx_id)?;

    // Fetch receipt for logs
    let receipt = provider
        .get_transaction_receipt(tx_id.hash)
        .await?
        .ok_or_else(|| eyre::eyre!("Receipt not found for: {:#x}", tx_id.hash))?;

    // Fetch transaction for native value
    let tx = provider
        .get_transaction_by_hash(tx_id.hash)
        .await?
        .ok_or_else(|| eyre::eyre!("Transaction not found: {:#x}", tx_id.hash))?;

    // Native ETH transfer
    let native_transfer = if !tx.value().is_zero() {
        Some(NativeTransfer {
            from: format!("{:#x}", tx.from()),
            to: tx.to().map(|a| format!("{:#x}", a)).unwrap_or_default(),
            value_wei: tx.value().to_string(),
            value_eth: format_ether(tx.value()),
        })
    } else {
        None
    };

    // ERC20 Transfer events
    let transfer_topic: B256 = Transfer::SIGNATURE_HASH;
    let mut erc20_transfers = Vec::new();
    let mut unique_tokens = HashSet::new();
    let mut unique_addresses = HashSet::new();

    for log in receipt.inner.logs() {
        let topics = log.topics();
        if topics.first() == Some(&transfer_topic) && topics.len() >= 3 {
            let from_topic = topics[1];
            let to_topic = topics[2];

            let from = Address::from_slice(&from_topic[12..]);
            let to = Address::from_slice(&to_topic[12..]);

            let value = if log.data().data.len() >= 32 {
                U256::from_be_slice(&log.data().data[..32])
            } else {
                U256::ZERO
            };

            let token_address = log.address();
            unique_tokens.insert(token_address);
            unique_addresses.insert(from);
            unique_addresses.insert(to);

            erc20_transfers.push(Erc20Transfer {
                token_address: format!("{:#x}", token_address),
                token_symbol: None,
                token_decimals: None,
                from: format!("{:#x}", from),
                to: format!("{:#x}", to),
                value_raw: value.to_string(),
                value_formatted: None,
                log_index: log.log_index.unwrap_or(0),
            });
        }
    }

    // Resolve token metadata for unique tokens
    for token_addr in &unique_tokens {
        let contract = IERC20Meta::new(*token_addr, &provider);

        let symbol = match contract.symbol().call().await {
            Ok(result) => Some(result),
            Err(_) => None,
        };

        let decimals = match contract.decimals().call().await {
            Ok(result) => Some(result),
            Err(_) => None,
        };

        // Update all transfers for this token
        let addr_str = format!("{:#x}", token_addr);
        for transfer in &mut erc20_transfers {
            if transfer.token_address == addr_str {
                transfer.token_symbol.clone_from(&symbol);
                transfer.token_decimals = decimals;

                if let Some(dec) = decimals {
                    if let Ok(raw) = transfer.value_raw.parse::<u128>() {
                        let formatted = format_token_amount(raw, dec);
                        transfer.value_formatted = Some(formatted);
                    }
                }
            }
        }
    }

    // Optional: internal transfers via traces
    let mut internal_transfers = Vec::new();
    if include_traces {
        internal_transfers = fetch_internal_transfers(ctx, tx_id).await.unwrap_or_default();
    }

    // Add native transfer addresses to unique set
    if let Some(ref nt) = native_transfer {
        if let Ok(addr) = nt.from.parse::<Address>() {
            unique_addresses.insert(addr);
        }
        if let Ok(addr) = nt.to.parse::<Address>() {
            unique_addresses.insert(addr);
        }
    }

    let flow = FundFlow {
        tx_hash: format!("{:#x}", tx_id.hash),
        chain: tx_id.chain.to_string(),
        native_transfer,
        erc20_transfers: erc20_transfers.clone(),
        internal_transfers,
        summary: FlowSummary {
            total_erc20_transfers: erc20_transfers.len(),
            unique_tokens: unique_tokens.len(),
            unique_addresses: unique_addresses.len(),
            has_internal_transfers: include_traces,
        },
    };

    storage.save_json("fund_flow.json", &flow)?;
    Ok(flow)
}

fn format_token_amount(raw: u128, decimals: u8) -> String {
    let divisor = 10u128.pow(decimals as u32);
    let whole = raw / divisor;
    let frac = raw % divisor;
    if decimals == 0 {
        return whole.to_string();
    }
    let frac_str = format!("{:0>width$}", frac, width = decimals as usize);
    let trimmed = frac_str.trim_end_matches('0');
    if trimmed.is_empty() {
        whole.to_string()
    } else {
        format!("{}.{}", whole, trimmed)
    }
}

async fn fetch_internal_transfers(
    ctx: &AnalyzerContext,
    tx_id: &TxId,
) -> Result<Vec<InternalTransfer>> {
    let provider = ctx.provider(&tx_id.chain).await?;

    let trace_opts = alloy::rpc::types::trace::geth::GethDebugTracingOptions {
        config: alloy::rpc::types::trace::geth::GethDefaultTracingOptions::default(),
        tracer: Some(alloy::rpc::types::trace::geth::GethDebugTracerType::BuiltInTracer(
            alloy::rpc::types::trace::geth::GethDebugBuiltInTracerType::CallTracer,
        )),
        tracer_config: alloy::rpc::types::trace::geth::GethDebugTracerConfig::default(),
        timeout: None,
    };

    let trace_result = provider
        .debug_trace_transaction(tx_id.hash, trace_opts)
        .await;

    match trace_result {
        Ok(trace) => {
            let mut transfers = Vec::new();
            extract_internal_transfers(&trace, &mut transfers);
            Ok(transfers)
        }
        Err(e) => {
            tracing::warn!("Trace not available (RPC may not support it): {}", e);
            Ok(Vec::new())
        }
    }
}

fn extract_internal_transfers(
    trace: &alloy::rpc::types::trace::geth::GethTrace,
    transfers: &mut Vec<InternalTransfer>,
) {
    use alloy::rpc::types::trace::geth::GethTrace;

    if let GethTrace::CallTracer(frame) = trace {
        if let Some(value) = frame.value {
            if !value.is_zero() {
                transfers.push(InternalTransfer {
                    from: format!("{:#x}", frame.from),
                    to: frame.to.map(|a| format!("{:#x}", a)).unwrap_or_default(),
                    value_wei: value.to_string(),
                    value_eth: format_ether(value),
                    call_type: frame.typ.clone(),
                });
            }
        }
        for sub_call in &frame.calls {
            extract_internal_transfers(&GethTrace::CallTracer(sub_call.clone()), transfers);
        }
    }
}
