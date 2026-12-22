# Working on Monadns

Keep changes readable, follow domain-driven design (DDD), and avoid repeating knowledge (DRY). Use the same names for the same concepts across Rust, SQL, and Svelte.

## Where code belongs

- Put policy identity, normalization, matching rules, and subnet precedence in `resolver/src/domain`. Keep decisions deterministic and test them without a database or network.
- Put use cases in `resolver/src/app`. Coordinate configuration, health checks, storage, and routing here. Keep lock order, transaction boundaries, and recovery visible.
- Keep HTTP parsing, status codes, and OpenAPI declarations in `resolver/src/api`. Keep DNS protocol handling and upstream recovery in `resolver/src/handler`.
- Keep SQL and row handling in `resolver/src/storage` and Linux networking in `resolver/src/route_controller`. Use the existing DomainMatcher, LeaseStore, and RouteController interfaces where these responsibilities meet.
- Keep frontend requests in `frontend/src/lib/api.ts`. Share rule and list state transitions in `policyManager.svelte.ts`. Leave form fields, presentation, and list ordering controls in their components.

## Readability and DRY

- Prefer short functions with one purpose, descriptive names, early returns, and explicit types for distinct outcomes. Explain why an invariant exists when the code alone cannot show it.
- Give each validation rule, conversion, and workflow a single owner. Extract shared behavior when callers must change together. Keep independent behavior separate even if its shape is similar.
- Prefer a focused module or function over an extra layer of indirection. Introduce a trait when it expresses a meaningful boundary.
- Preserve HTTP payloads, configuration compatibility, and stored data during refactors. Add a migration for schema changes and leave applied migrations intact.

## Invariants to preserve

- Policy IDs include their kind. Edits and reordering must preserve identity. Keep marks for policies with unexpired leases.
- Acquire the application change lock before the DNS write gate when both are needed. Install the routing mark before committing a policy. Release both locks before downloading feeds.
- Replace cached entries transactionally after validating a download and rechecking the source URL. Changing the URL invalidates the old cache. Editing the interface alone preserves it.
- A fake address must remain valid for the DNS TTL plus the request deadline. Keep IPv4 and IPv6 behavior consistent.
- Bind SQL values. Only use trusted static identifiers when constructing dynamic SQL.

## Verification

Add regression tests near the behavior they protect. Run the relevant checks from the repository root. Build the frontend before compiling the resolver so the embedded assets are current.

```sh
(cd frontend && pnpm check && pnpm build)
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
cargo build --locked
python3 tests/network.py
```

The resolver modifies nftables and policy routing. Use the isolated network namespace in the Linux integration test for live DNS and routing checks. Avoid starting it on the host network for routine testing.
