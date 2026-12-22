# Provider limits and usage accounting

Sundancer tracks three independent quantities. A **script use** pays for an accepted attempt on a worker. An **agent call** permits a provider invocation. A **provider window** records an observed service limit. An available subscription cannot replenish a spent grant. Running native or guest scripts does not consume a provider call unless the approved code itself contacts a service.

## Inspect the local view

```sh
sundancer quota show
sundancer quota refresh
```

In the terminal, use `/usage` for recorded data and `/refresh` for a local Codex quota query. Starting Sundancer checks installed executables. It does not send a blank inference request to discover an account balance.

| Display | Meaning | Action |
| --- | --- | --- |
| Available | At least one live window and no known exhausted window | Review the provider and account as usual |
| Exhausted | A live window reported exhaustion or 100% usage | Wait for that window or select another permitted pool |
| Unknown or no quota data | No current observation is usable | Check installation and sign-in, then use the provider's supported refresh path |
| Partial | A call did not report all required counters | Treat totals as a lower bound. Never infer zero use from a missing measurement |

A daily or weekly limit may remain exhausted when a shorter window resets. Once a reset timestamp passes the old observation ceases to determine availability. Only a fresh observation can establish a new balance. An unobserved pool can still incur charges.

## Observation sources

* Codex uses the local signed-in app server on demand. Refresh is throttled for 30 seconds per pool, including failed probes. A quota query does not submit an inference prompt.
* Claude Code can report `rate_limit_event` in a normal turn. An existing status-line integration may pipe a copy of its JSON into `sundancer quota claude-status`. Sundancer consumes the `rate_limits` portion. It does not install or replace the status line.
* Gemini CLI and OpenCode can provide token counters through their event streams. Never infer a subscription balance from a token count. Some installations provide no reset or balance information.
* `sundancer quota record --help` documents manual observations. Check the pool, window, source and Unix millisecond reset time. This modifies local selection data only.

Keep timestamps reasonably aligned across devices. Do not publish raw provider events or status-line payloads. They may contain paths, account details or conversation content.

## Counting and selection

[Provider adapters](https://github.com/aeilot/sundancer-pilot/blob/main/src/lib.rs) normalize ordinary input, cached input, cache writes and output. For Codex, cache reads and writes are included in total input and separated during normalization. Claude reports them separately. Reasoning tokens can be a subset of output. Avoid adding a component a second time. A partial or invalid event cannot justify a precise total.

A local model override never creates a new account pool. When two devices use the same subscription, configure the same explicit `SUNDANCER_CODEX_POOL` or `SUNDANCER_CLAUDE_POOL` on both before launching the controller and workers. Use a non-secret label. Sharing a label helps associate observations. It does not synchronize logins or provide a distributed provider-side reservation.

The [quota store](https://github.com/aeilot/sundancer-pilot/blob/main/src/quota.rs) drops known exhausted pools from automatic selection and prefers confirmed availability to unknown status. For small requests, a nearer reset with sufficient headroom can take precedence. Manual agent selection constrains the candidates. An ambiguous network outcome remains unresolved. Inspect the recorded call before authorizing further work.

## Failure handling

If the terminal shows no balance, first confirm that the CLI runs under the same user and `SUNDANCER_HOME`. Ask the owner of a remote worker to inspect that account locally. Use `sundancer agent list` to distinguish expired authorization from provider throttling. Never transmit credentials or an authentication URL to another worker. Reading `/history`, `/activity`, `/alerts` and `/diagnostics` incurs no inference call.
