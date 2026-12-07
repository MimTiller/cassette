# Verify c2 teardown merge (bbec89b)

Verification of `bbec89bbfad52cd62479500a956e1de0f727d156` ("Merge teardown: the app is idea-chat only", branch `crew/c2-land-teardown`), run from a clean checkout of that commit on `crew/c2-verify-teardown`. Report-only: no commits, pushes or merges were made to the tree under test.

## Verdict

PASS. All three checks pass:

1. Native lib tests: 350 passed, 0 failed, 1 ignored.
2. Wasm-target check (`wasm32-unknown-unknown`): compiles clean, 0 errors, no new warnings vs the pre-teardown parent.
3. Leftover references to the removed instance-settings/InstanceApi symbols: none.

## Test results

Command (from `discord-clone/`, same flags the prior claim used):

```
RUSTFLAGS="--cfg=web_sys_unstable_apis" cargo test --lib
```

Result: `test result: ok. 350 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out` — matches the prior native-only claim exactly.

## Wasm check

Plain `cargo check --target wasm32-unknown-unknown` fails on a dependency, not on this tree:

```
error: web-transport-wasm requires `--cfg=web_sys_unstable_apis` because web-sys
gates the WebTransport bindings behind it. This flag cannot be enabled by a
dependency; add it to your own build, for example in `.cargo/config.toml`:
error: could not compile `web-transport-wasm` (lib) due to 1 previous previous
```

(`web-transport-wasm v0.6.0`, from the registry; exit code 101.) The tracked `.cargo/config.toml` does not set this flag and was left untouched per instructions; the flag must come from the build environment. Re-running with the same cfg the project uses elsewhere:

```
RUSTFLAGS="--cfg=web_sys_unstable_apis" cargo check --target wasm32-unknown-unknown
```

Result: compiles, `Finished dev profile ... in 11.89s`, 0 errors, 47 warnings.

Warning comparison against the pre-teardown parent `042db5f` (checked out in the same worktree, same flags): the parent produced 49 warnings, the merge 47. The diff shows only removals — `fields url and api_key are never read` and `function secret_field_id is never used` disappeared with the removed code. No new warnings were introduced by the teardown.

## Leftover symbols

Grepped `discord-clone/src/` (and `discord-clone/tests/`) for every symbol the merge removed:

```
grep -rn "InstanceApi\|instance_settings\|InstanceSettings\|instance_region\|on_instance_settings\|instance_visible" discord-clone/src/ discord-clone/tests/
```

Result: no matches (exit 1). A broader case-insensitive sweep for "instance" finds only unrelated comment usage ("a single instance", "one instance alive"), no references to the removed instance-settings screen, the `InstanceApi` trait, or the `settings-nav-instance-settings` nav id. `components/instance_settings_panel.rs` no longer exists, and `lib.rs` no longer declares its module.
