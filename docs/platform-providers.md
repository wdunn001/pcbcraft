# Platform providers

Shared crates reach the machine only through traits in `crates/platform`. The
desktop and browser apps build a [`Providers`](../crates/platform/src/lib.rs)
bundle and pass it into shells that need files, HTTP, secrets, dialogs or time.

## Layer

`pcbcraft-platform` sits at layer 0, depending on `pcbcraft-clock` only. See
`cargo xtask layers` in [ci.md](ci.md).

## Traits and implementations

| Provider | Trait module | Implementations today |
| --- | --- | --- |
| Files | [`FileStore`](../crates/platform/src/store.rs) | [`MemFs`](../crates/platform/src/memfs.rs) (tests and browser fallback). Desktop native paths move in a follow-up issue. |
| HTTP | [`HttpClient`](../crates/platform/src/http.rs) | [`RecordedHttp`](../crates/library/src/http_client.rs), [`WebHttp`](../crates/library/src/web_http.rs), [`DistributorHttp`](../apps/pcbcraft/src/distributor_http.rs), [`UreqClient`](../apps/pcbcraft/src/providers.rs). |
| Secrets | [`SecretStore`](../crates/platform/src/secret.rs) | [`MemoryKeyStore`](../crates/library/src/credentials.rs) for tests. Desktop keychain routes still use [`KeyStore`](../crates/library/src/credentials.rs) until migrated. |
| Dialogs | [`FilePicker`](../crates/platform/src/picker.rs) | None wired yet; desktop and browser shells will supply routes. |
| Time | [`Clock`](../crates/platform/src/clock.rs) | [`SystemClock`](../crates/library/src/rate_limit.rs) and [`FixedClock`](../crates/library/src/rate_limit.rs) (tests). Distributor HTTP uses [`ClockProxy`](../crates/library/src/digikey.rs) in digikey, element14, jlcpcb, lcsc and mouser. Wall clock helpers re-export from `pcbcraft-clock`. |

## Logical paths

[`FileStore`](../crates/platform/src/store.rs) keys are project-relative strings
such as `project/main.pcbcraft`. They must not be OS absolute paths. Validation
lives in [`check_logical_path`](../crates/platform/src/path.rs).

## Re-exports

`crates/library/src/http_client.rs` re-exports HTTP types and keeps test helpers
such as [`RecordedHttp`](../crates/library/src/http_client.rs).
`crates/library/src/rate_limit.rs` re-exports [`Clock`](../crates/platform/src/clock.rs).