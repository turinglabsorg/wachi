# Wachi Investigation Skill

## Purpose

Run a full blockchain transaction forensics investigation using the Wachi MCP server. This skill enables any LLM agent to analyze suspicious transactions, trace fund flows, and identify attacker funding origins.

## Prerequisites

- Wachi binary built: `./target/release/wachi`
- Alchemy API key configured in `~/.wachi/config.toml` (required for traces and funding tracing)

## Calling a Wachi Tool

```bash
TMPF=$(mktemp)
{
  echo '{"jsonrpc":"2.0","id":0,"method":"initialize","params":{"protocolVersion":"2024-11-05","capabilities":{},"clientInfo":{"name":"agent","version":"1.0"}}}'
  echo '{"jsonrpc":"2.0","method":"notifications/initialized"}'
  echo '{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"TOOL_NAME","arguments":ARGS_JSON}}'
  sleep 300
} | /path/to/wachi 2>/dev/null > "$TMPF" &
PID=$!
while [ "$(wc -l < "$TMPF" 2>/dev/null)" -lt 2 ]; do sleep 1; done
kill $PID 2>/dev/null; wait $PID 2>/dev/null
RESULT=$(sed -n '2p' "$TMPF" | python3 -c "import sys,json; d=json.load(sys.stdin); print(d['result']['content'][0]['text'])" 2>/dev/null)
rm -f "$TMPF"
echo "$RESULT"
```

## Full Investigation Playbook

Given a suspicious transaction `CHAIN:0xHASH` and an attacker address:

### Step 1: Parallel Transaction Analysis (spawn 4 subagents)

Each subagent runs one tool and saves results:

| Subagent | Tool | Args |
|----------|------|------|
| A | `wachi_analyze_tx` | `{"tx_id":"CHAIN:0xHASH"}` |
| B | `wachi_fund_flow` | `{"tx_id":"CHAIN:0xHASH","include_traces":true}` |
| C | `wachi_contracts` | `{"tx_id":"CHAIN:0xHASH"}` |
| D | `wachi_address_analysis` | `{"tx_id":"CHAIN:0xHASH"}` |

### Step 2: Funding Origin Trace (can run in parallel with Step 1)

| Subagent | Tool | Args |
|----------|------|------|
| E | `wachi_trace_funding` | `{"address":"0xATTACKER","chain":"eth","depth":3}` |

### Step 3: Synthesis (main LLM)

Read all results from `~/.wachi/tasks/` and synthesize into a single report file:

```
~/.wachi/tasks/<chain>_<tx_hash_prefix>/REPORT.md
```

The report must cover all of the following sections:

1. **Transaction Summary**: What happened? Which protocol? What was the impact?
2. **Fund Flow Analysis**: How did tokens move? Who profited? What was drained?
3. **Contract Analysis**: Which contracts are involved? Any proxies? Unverified contracts?
4. **Attacker Profile**: EOA or contract? Funding source? Known mixer/CEX involvement?
5. **Funding Tree**: Where did the attacker's initial funds come from? Cross-chain activity?
6. **Attack Vector**: What vulnerability was exploited? How was it executed?

## Output Format

Write the final analysis to `REPORT.md` inside the task folder. This is the single deliverable of every investigation. The file must be a complete, standalone markdown document with:

```markdown
# Investigation Report: <short description>

## Executive Summary
1-2 sentence overview of the incident.

## Timeline
| Time (UTC) | Event | Chain |
|---|---|---|

## Transaction Details
| Field | Value |
|---|---|

## Attack Mechanism
Step-by-step description of how the exploit worked.

## Victim Assets
| Target | Asset | Amount Stolen |
|---|---|---|

## Total Stolen Value
| Asset | Amount |
|---|---|

## Fund Flow
Description of how tokens moved, with key intermediaries identified.
- Total ERC20 transfers: N
- Unique tokens: N
- Internal ETH transfers: ...

## Key Contracts & Addresses
| Address | Role | Identity |
|---|---|---|

## Funding Origin Tree
```
└── attacker (EOA)
    └── source [Label]
```

## Risk Indicators
- Bullet list of red flags (Tornado Cash, fresh wallets, bridges, etc.)

## Recommendations
- Actionable next steps (if applicable)
```

After writing the report, print the file path so the user knows where to find it.
