use alloy::consensus::Transaction as TxTrait;
use alloy::network::TransactionResponse;
use alloy::primitives::utils::format_ether;
use alloy::providers::Provider;
use eyre::Result;

use crate::chains::TxId;
use crate::storage::TaskStorage;
use crate::types::TxInfo;

use super::AnalyzerContext;

pub async fn analyze_tx(ctx: &AnalyzerContext, tx_id: &TxId) -> Result<TxInfo> {
    let provider = ctx.provider(&tx_id.chain).await?;

    // Fetch transaction
    let tx = provider
        .get_transaction_by_hash(tx_id.hash)
        .await?
        .ok_or_else(|| eyre::eyre!("Transaction not found: {:#x}", tx_id.hash))?;

    // Fetch receipt
    let receipt = provider
        .get_transaction_receipt(tx_id.hash)
        .await?
        .ok_or_else(|| eyre::eyre!("Receipt not found for: {:#x}", tx_id.hash))?;

    // Fetch block for timestamp
    let block_number = receipt.block_number.unwrap_or(0);
    let block = provider
        .get_block_by_number(block_number.into())
        .await?
        .ok_or_else(|| eyre::eyre!("Block {} not found", block_number))?;

    let timestamp = block.header.timestamp;
    let datetime = chrono::DateTime::from_timestamp(timestamp as i64, 0)
        .map(|dt| dt.format("%Y-%m-%d %H:%M:%S UTC").to_string())
        .unwrap_or_else(|| format!("{}", timestamp));

    // Extract method ID (first 4 bytes of input)
    let input = tx.input();
    let method_id = if input.len() >= 4 {
        Some(format!("0x{}", hex::encode(&input[..4])))
    } else {
        None
    };

    let gas_used = receipt.gas_used;
    let gas_price = receipt.effective_gas_price;
    let gas_cost_wei = gas_used as u128 * gas_price;

    let value = tx.value();
    let status = if receipt.status() {
        "success"
    } else {
        "reverted"
    };

    let info = TxInfo {
        chain: tx_id.chain.to_string(),
        tx_hash: format!("{:#x}", tx_id.hash),
        block_number,
        timestamp: datetime,
        from: format!("{:#x}", tx.from()),
        to: tx.to().map(|a| format!("{:#x}", a)),
        value_wei: value.to_string(),
        value_eth: format_ether(value),
        gas_used,
        gas_price_gwei: format!("{:.4}", gas_price as f64 / 1_000_000_000.0),
        gas_cost_eth: format_ether(alloy::primitives::U256::from(gas_cost_wei)),
        method_id,
        status: status.to_string(),
        log_count: receipt.inner.logs().len(),
        nonce: tx.nonce(),
        explorer_url: format!("{}/tx/{:#x}", tx_id.chain.explorer_url(), tx_id.hash),
    };

    // Save to task folder
    let storage = TaskStorage::for_tx(tx_id)?;
    storage.save_json("tx_info.json", &info)?;

    Ok(info)
}
