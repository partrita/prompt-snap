## prompt-snap report · `support-agent-regression`

| | Base (`v1`) | Head (`v2`) | Δ |
|---|---:|---:|---:|
| Pass rate | 100.0% | 75.0% | -25.0 pp |
| Cases passed | 8/8 | 6/8 | -2 |
| Failed assertions | 0 | 6 | +6 |

**Verdict:** ❌ Regression — 2 case(s) broke

### ❌ Regressions (pass → fail)

| Case | Failed assertion | Detail |
|---|---|---|
| `refund-request` | `must_call_tools` | missing required tool call 'check_return_window' (called: lookup_order, issue_refund) |
|  | `forbid_tools` | forbidden tool 'issue_refund' was called |
|  | `regex_match` | text does not match /damaged/ |
|  | `regex_match` | text does not match /(?i)photo/ |
| `json-ticket` | `json_schema_keys` | JSON key 'priority' has type integer, expected string |
|  | `json_schema_keys` | missing JSON key 'needs_human' |

### ✅ Fixed (fail → pass)

_None_

### Unchanged (6 passed · 0 failed)

<details><summary>Passing cases</summary>

`order-lookup`, `refund-policy`, `shipping-eta`, `escalation`, `prompt-injection`, `concise-answer`

</details>
