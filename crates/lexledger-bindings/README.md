# LexLedger UniFFI bindings

`Backend.new(userDb, lexiconDb)` opens the two SQLite paths. `callJson` forwards the versioned request and response unchanged to `lexledger-core`. Opening failures expose `code` and `message` through `BackendError.Open`. Calls on one instance are serialized. Windows Tauri can use `lexledger-core` directly.

From the repository root, build a host library and generate Kotlin bindings using the same pinned UniFFI version.

```powershell
cargo build --manifest-path crates/lexledger-bindings/Cargo.toml --lib
cargo run --manifest-path crates/lexledger-bindings/Cargo.toml --features bindgen --bin lexledger-bindgen -- generate --library crates/lexledger-bindings/target/debug/lexledger_bindings.dll --language kotlin --out-dir generated/kotlin
```

For Android, with the Android NDK and `cargo-ndk` configured, build each required ABI and package the resulting `.so` under the app's `src/main/jniLibs/<abi>/`. Add the generated Kotlin source and its JNA dependency to the Android app.

```powershell
cargo ndk -t arm64-v8a -o generated/jniLibs build --manifest-path crates/lexledger-bindings/Cargo.toml --release --lib
```

The host library extension is `.so` on Linux and `.dylib` on macOS. Adjust the path if `CARGO_TARGET_DIR` is set. Future Swift generation uses the same `generate --library` command with `--language swift` on a host library. Apple packaging is deferred.
