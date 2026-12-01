# Wika runtime weight benchmarks

Build the benchmark-enabled runtime and run it with Omni Bencher 0.25.0 from
[Polkadot SDK stable2609](https://github.com/paritytech/polkadot-sdk/releases/tag/polkadot-stable2609).
The build needs the `wasm32v1-none` Rust target and the `rust-src` component.
The benchmark feature exposes the runtime API and fixture setup. Production
builds use the default feature set.

```sh
cargo build --locked --release -p wika-runtime --features runtime-benchmarks
wasm=target/release/wbuild/wika-runtime/wika_runtime.compact.compressed.wasm
frame-omni-bencher v1 benchmark pallet \
  --runtime "$wasm" --genesis-builder runtime --list
```

Run these commands on the reference machine. Keep the JSON, stdout, runtime
hash, toolchain version, CPU, and operating system with the results. FRAME checks
the state changes before timing the repeated samples.

```sh
for case in full_claim_tally_and_cleanup full_policy_tally_and_cleanup \
  full_replacement_tally_and_cleanup full_delayed_cleanup; do
  frame-omni-bencher v1 benchmark pallet \
    --runtime "$wasm" --genesis-builder runtime \
    --pallet pallet_owners --extrinsic "$case" \
    --repeat 20 --json-file "$case.json" --output "$case.rs"
done

frame-omni-bencher v1 benchmark pallet \
  --runtime "$wasm" --genesis-builder runtime \
  --pallet pallet_likes --extrinsic like_with_referral \
  --steps 20 --repeat 20 --json-file signed-referral.json
```

- The owners benchmark measures the combined `on_initialize` and `on_finalize`
  work for a full safe-claim agenda with 64 URLs and 16 enabled verifiers.
  Each URL starts with funded unclaimed rewards and ends with an approved
  ownership period. The benchmark verifies that the requests, rounds, commits,
  and reveals have been cleared. Additional full agendas measure first claims
  that apply a payout policy and cooperative replacements that close the old
  ownership period and release the candidate's bond. A separate delayed
  cleanup benchmark fills all 64 entries with retained round data.
- The likes benchmark covers the version 2 economic terms, a signed referral
  using the last of four host authorizations, pruning 64 expired replay
  entries, and between 1 and 100 distinct supporter transfers. It uses a
  one-round policy and a queue that can be formed by paying off one large
  endorsement with single likes. It verifies the replay cleanup, host payment,
  and every supporter's payment and remaining queue credit.

A personal referral uses the same payment fixture and a wallet-signed
maximum-length share authorization. Run `--extrinsic like_with_personal_referral`
with the likes benchmark command to verify its payment and measure its weight.

Compare time in picoseconds and proof size in bytes with the declared weights
separately. The owners pallet reserves both hooks' weight in `on_initialize`.
Compare the full 64-request tally and cleanup charges with the corresponding
samples. The current coefficients are conservative candidates based on local
measurements. Repeat on reference hardware before selecting production limits.
The signed-referral call
adds a referral surcharge to its count-dependent payment weight. Preserve the
raw endpoint samples when reviewing the regression fit.

Page tags (runtime 409): owners `set_page_tags` benchmark covers a maximum-length URL, maximum proof, replacing three topics and sorting three IDs. Its dispatch weight is a conservative development allowance. Generate and review hardware-specific production weights before a public deployment. New metadata uses a separate map; ownership period encodings and existing event indices are preserved.
