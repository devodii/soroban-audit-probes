# Soroban audit probes

[![ci](https://github.com/devodii/soroban-audit-probes/actions/workflows/ci.yml/badge.svg)](https://github.com/devodii/soroban-audit-probes/actions/workflows/ci.yml)

Attack probes built from real Soroban audit findings, run against compiled contract WASM. Live page: https://devodii.github.io/soroban-audit-probes/

The findings come from the [Stellar Security Portal](https://stellarsecurityportal.com) by Inferara. The look of the page follows the portal's design system. The tokens and logo are copied from their repository, and `design/SOURCE.json` records the commit they came from.

## How a probe works

`harness/` loads a compiled contract, reads its spec, builds typed arguments and runs each function in the Soroban test environment. A function is first run with valid input and authorisation mocked, to prove it works. Then exactly one thing changes: authorisation is removed, or a signed amount is set to -1. A probe flags something only if that single change turns a working call into a bad one. If the first call already fails, the result is `inconclusive`, never `clean`.

| Probe | State |
|---|---|
| unauthenticated write | enabled |
| wrong principal, a stranger who signs as themselves can change the contract's code (finding 305) | enabled |
| initialise twice | enabled |
| negative amount | enabled |
| zero or empty input | removed, it flagged legitimate functions |
| time-warp re-initialisation, self interaction, budget and bloat | planned |

## Use it in your workflow

Add one step after your contract is built.

```yaml
- run: stellar contract build
- uses: devodii/soroban-audit-probes@b6d482a4b1124e3f1aa9062484528161d5ab1fff # v0.1.7
```

Pin it to a commit hash like this, so a tag can never be moved under you. It finds the built WASM, runs the probes, writes a summary on the run page with the calls that show each flag, and adds an annotation for every flag.

| Input | Default | What it does |
|---|---|---|
| `wasm` | `target/wasm32v1-none/release/*.wasm` | Which compiled contracts to probe. Several globs can be separated by spaces, and `**` matches nested folders. |
| `fail-on` | `certain` | `certain` fails the build only on a flag the probes can prove: a stranger changing the contract's code, a second initialisation by a stranger, or a flagged write on a contract that cannot authenticate anyone. `flagged` fails on any flag. `never` only reports. |
| `version` | `latest` | The release of the probe runner to download. Its build attestation is checked first. |

## What it can and cannot claim today

- Every enabled probe flags its vulnerable control contract and stays quiet on the fixed twin, one control per probe. CI checks this on every push through `scripts/gate.sh`, and the probes are listed in `catalog/probes.yaml`.
- A flag is a candidate for a human to check. Precision on real contracts has not been established.
- The probes can only exercise part of a contract. On contracts found in public repositories that is about a third to a half of the functions, and on audited protocols it is 35%, because most functions need tokens, balances or other contracts that the test environment does not have.
- Measured against audit findings that name a function, the probes found none of the audited bugs. Only 1 of the 8 named functions could be exercised at all. The wrong principal probe reproduces finding 305 on a control contract and has not been seen on a real audited one.
- A contract that never imports a host authorisation function cannot authenticate anyone, so a flagged write on it is certain rather than a candidate.

## Licence

Apache-2.0, the same as the portal.
