# Wachi - Blockchain Transaction OSINT MCP Server

## What is Wachi?

Wachi is a Rust-based MCP (Model Context Protocol) server for blockchain transaction forensics. It analyzes EVM transactions, traces fund flows, identifies contracts, and traces funding origins across chains.

## Binary Location

```
./target/release/wachi
```

Build with: `cargo build --release`

## How to Call Wachi Tools

Wachi runs as an MCP stdio server. To call a tool, pipe three JSON-RPC lines into the binary:

```bash
{
  echo '{"jsonrpc":"2.0","id":0,"method":"initialize","params":{"protocolVersion":"2024-11-05","capabilities":{},"clientInfo":{"name":"agent","version":"1.0"}}}'
  echo '{"jsonrpc":"2.0","method":"notifications/initialized"}'
  echo '{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"TOOL_NAME","arguments":ARGS_JSON}}'
  sleep 120
} | ./target/release/wachi 2>/dev/null > /tmp/result.json
```

The result is the **second line** of stdout. Extract it with `sed -n '2p'`. Parse the tool output from `.result.content[0].text`.

**Important**: The `sleep` keeps stdin open so the server doesn't exit before processing. Kill the background process once you have 2 lines of output.

## Available Tools (6)

### 1. `wachi_analyze_tx`
Basic transaction info: from, to, value, gas, status, timestamp, method_id.
```json
{"tx_id": "arb:0x1234..."}
```

### 2. `wachi_fund_flow`
ERC20 transfers from receipt logs + optional internal ETH transfers via traces.
```json
{"tx_id": "arb:0x1234...", "include_traces": true}
```

### 3. `wachi_contracts`
Identifies contracts vs EOAs, detects EIP-1967 proxies, assigns roles.
```json
{"tx_id": "arb:0x1234..."}
```

### 4. `wachi_address_analysis`
Balance, nonce, code presence, and role assignment for every address in the tx.
```json
{"tx_id": "arb:0x1234..."}
```

### 5. `wachi_trace_funding`
Traces where an address got its funds from, recursively. Cross-chain aware (detects bridges). Labels known addresses (Tornado Cash, CEXs, Railgun).
```json
{"address": "0xattacker...", "chain": "eth", "depth": 3}
```

### 6. `wachi_list_tasks` / `wachi_get_task`
List all investigation folders or load all results for a specific tx.
```json
{}
```
```json
{"tx_id": "arb:0x1234..."}
```

## Supported Chains

| Prefix | Chain |
|--------|-------|
| `arb` | Arbitrum One |
| `eth` | Ethereum |
| `base` | Base |
| `opt` | Optimism |

## Task Folder

Results are saved to `~/.wachi/tasks/<chain>_<tx_hash_prefix>/`. Each tool writes its own JSON file. Tools can read prior results from the folder to enrich their analysis.

## Config

`~/.wachi/config.toml` — override RPC URLs (Alchemy recommended for trace support):
```toml
[rpc_overrides]
arb = "https://arb-mainnet.g.alchemy.com/v2/YOUR_KEY"
eth = "https://eth-mainnet.g.alchemy.com/v2/YOUR_KEY"
```

## Investigation Workflow

For a full transaction investigation, run these tools in parallel:
1. `wachi_analyze_tx` — get basic tx info
2. `wachi_fund_flow` (with `include_traces: true`) — trace all token/ETH movements
3. `wachi_contracts` — identify all contracts involved
4. `wachi_address_analysis` — analyze all addresses

Then separately:
5. `wachi_trace_funding` — trace the attacker/sender's funding origin on L1

After all tools complete, read the results from `~/.wachi/tasks/` and synthesize findings into a single markdown report file:

```
~/.wachi/tasks/<chain>_<tx_hash_prefix>/REPORT.md
```

The report must contain all sections defined in SKILL.md (executive summary, timeline, addresses, fund flow, funding tree, risk indicators). This is the final deliverable of every investigation — one file with the complete analysis.
