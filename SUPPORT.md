# Getting help

Start with the smallest example that shows the problem. A single device, a fresh home and the built-in CPU test are enough to check most installations. English and Chinese are both welcome.

| Situation | Start here |
| --- | --- |
| First run or pairing | [Walkthrough](docs/quick-start.md) · [中文快速开始](README.zh-CN.md#快速开始) |
| Worker unreachable, missing approval or stalled run | [Troubleshooting](docs/troubleshooting.md) |
| Understanding samples, retries or ratios | [Worked experiment](docs/experiments.md) |
| Unknown quota or failed handoff | [Pilot and usage accounting](docs/components/pilot.md#quota-and-accounting) |
| Migration or rollback | [Upgrade guide](docs/distribution.md#upgrade-from-14) |
| Possible permission bypass or data exposure | [Report privately](SECURITY.md) |
| Conduct or harassment | [Code of conduct](CODE_OF_CONDUCT.md#raising-a-concern) |

## Ask a question or report a problem

[Search existing issues](https://github.com/aeilot/sundancer/issues) first. If you find the same problem, add any new evidence there. Otherwise [open an issue](https://github.com/aeilot/sundancer/issues/new/choose) and include the version, operating systems, device roles, steps, expected outcome and observed outcome. State whether a worker, controller or terminal stopped. These processes have different lifetimes.

Useful checks on each affected device include `sundancer --version` and `sundancer doctor --no-mdns`. The second command skips multicast discovery, so a peer with no saved address may appear unreachable. Run `/doctor` in the terminal to compare. If a run already exists, use `sundancer matrix status RUN_ID` on the originating machine before trying another run.

For a bounded, local storage and recovery summary, use `sundancer diagnostics` or `sundancer diagnostics --save report.json` with a new filename. The report omits raw identifiers and content. Review counts before sharing and include only relevant fields. See [task recovery](docs/troubleshooting.md) before resubmitting a job.

## Share only the relevant lines

Remove invitations, keys, local control tokens, account and session identifiers, IP addresses, hostnames, private paths, prompts, source and result data. Use the same placeholder for the same device throughout. A short excerpt such as “controller received 5 of 6, worker A has one running job” is often more useful than raw JSON.

Please keep private workspaces, databases, full terminal recordings and provider transcripts off public issues. No support request requires access to your machine or a paid model account.
