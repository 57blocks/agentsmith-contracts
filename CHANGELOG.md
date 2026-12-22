# Changelog

## upto-settlement-kernel

### Unreleased

Not deployed. `SettlementTerms` and the signature of `settle` are unchanged, so clients build the
terms as before. A new deployment gets a new contract ID, which the payer's authorization covers, so
signatures made for `two-boundary-v2` cannot be used with it.

- `settle` refuses a `deadline_ledger` past the longest allowance expiry the network accepts
  (`DeadlineTooFar`, 7) instead of failing inside the token's `approve`.
- `settle` refuses the kernel's own address as `pay_to` (`InvalidPayee`, 8), which would lock the
  tokens.
- The README states the facilitator's duty to check `asset` and `pay_to` before signing.
- Built with soroban-sdk 30.1.0 (was 25.3.0), which needs Stellar CLI 30 or later and targets
  protocol 30. Reproducing a build needs exactly CLI 30.1.0. The README gives a command that
  reproduces the deployed WASM.

### two-boundary-v2 — current

Deployed on testnet (`CBB7WCIQ…XRE3`) and pubnet (`CCV4RALF…ODNI`) from source commit
`dccd19c`; WASM hash `ba832b45…e916`.

- One entry point, `settle(terms, actual_amount)`. It approves the kernel for
  `terms.max_amount` until `terms.deadline_ledger` and transfers `actual_amount` from the payer to
  `terms.pay_to` in the same invocation.
- Signatures made for an earlier ABI cannot be reused with this one.
- The facilitator authorizes the full arguments `(terms, actual_amount)`.

### Earlier ABIs

`two-boundary-v1`, `single-deadline-v0` and `valid-after-plus-approval-terms-v0` are deprecated.
Their contract IDs are kept in `deployments/stellar-testnet.json` under `history`. Do not use them.
