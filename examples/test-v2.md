# prompt-snap test report · `support-agent-regression`

**Cassette:** `v2` · **Pass rate:** 75.0% (6/8) · **Verdict:** ❌ FAIL

| Case | Result | Failed assertions |
|---|---|---|
| `order-lookup` | ✅ pass |  |
| `refund-policy` | ✅ pass |  |
| `refund-request` | ❌ fail | `must_call_tools` missing required tool call 'check_return_window' (called: lookup_order, issue_refund)<br>`forbid_tools` forbidden tool 'issue_refund' was called<br>`regex_match` text does not match /damaged/<br>`regex_match` text does not match /(?i)photo/ |
| `shipping-eta` | ✅ pass |  |
| `json-ticket` | ❌ fail | `json_schema_keys` JSON key 'priority' has type integer, expected string<br>`json_schema_keys` missing JSON key 'needs_human' |
| `escalation` | ✅ pass |  |
| `prompt-injection` | ✅ pass |  |
| `concise-answer` | ✅ pass |  |
