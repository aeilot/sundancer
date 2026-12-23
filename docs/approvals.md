# Delegated approvals in 1.7.1

A worker owner can authorize another paired device to inspect and decide specific requests. The reviewer may be the submitting controller, a third device, or the owner using the local inbox. Pairing alone provides no approval authority. Update both ends before using this workflow.

## Let the Mac review work on Arch

On the worker, substitute its own nickname for the Mac and the exact mission from the request. A project initialized in a folder named sample normally uses ci-sample. This example allows the Mac to approve **its own** requests. To separate the two roles, set the reviewer to a different paired device.

```sh
sundancer approvals allow --reviewer @mac --controller @mac --mission ci-sample --max-runs 10 --timeout 600 --ttl 3600
sundancer approvals list
```

This permits source disclosure and **native execution with the worker account's privileges**. The reviewer can approve programs up to the stated limits, including programs written by the controller. Use a dedicated worker account and a short delegation. The permission binds the worker, reviewer, controller and current membership revisions. Each role needs the corresponding devices in its local fleet.

- The delegation lasts up to one day. It caps the timeout of each execution and the total number of attempts across approvals. Approving a request for ten attempts reserves all ten immediately. Declining it uses none.
- The worker lists only matching, unexpired pending requests that fit the remaining budget. A standard CI config requests ten runs. Check the offer timeout too. A long-running experiment may require a higher ceiling.
- Worker approval grants the original controller access. The reviewer does not inherit the right to fetch results. A waiting controller such as `ci --wait` may proceed immediately. Otherwise resume CI or confirm the launch on the controller.

## Review from any authorized device

In the terminal use `/approvals @arch` and `/approvals @arch ID`. For a single eligible request, `/approvals auto @arch @claude` fills in the mission, controller, request ID and budget. Confirm the provider and scope before sending. Append the ID if multiple requests qualify. Use `@local` to review work on the current worker. Use `/approvals approve ID --worker @arch` or `/approvals decline ID --worker @arch` to decide manually.

For the CLI, copy the request ID and the exact confirmation returned by show. A CI review needs a route from the worker back to the controller for the approved share. Use a saved route on the worker if discovery is unavailable.

```sh
sundancer approvals pending --worker @arch
sundancer approvals show ID --worker @arch
sundancer approvals show ID --worker @arch --file project/tests/check.sh
sundancer approvals approve ID --worker @arch --confirm SHA256
```

Use the file option only for CI. Inspect the full manifest, code, lockfile and build hooks. Existing worker-local `review` and `ci review` commands keep their own confirmation formats. A changed request, membership or delegation invalidates the old delegated confirmation. Grant, budget debit and audit receipt commit together on the worker.

## Automatic review

```sh
sundancer approvals auto --worker @arch --controller @local --mission ci-sample --max-runs 10 --timeout 600 --agent claude
```

The reviewer runs one local Claude Code or Codex CLI by default. The provider receives the source and scope, which may use paid quota. The worker never calls a model just because a request arrived. Use `--id ID` for one request or `--watch 300 --calls 3` for a bounded foreground review window. Each invocation has its own run ceiling in addition to the worker's limits. A model call in progress can outlast the polling window. Late decisions stay pending.

Only an explicit approval bound to the same confirmation can issue a grant. Missing or changed evidence, incomplete responses, uncertainty, unsupported binary files, package downloads and excessive input leave requests for manual review. The limit is 128 KiB of serialized evidence and 64 text files. With an independently checked `--snapshot ID`, non-executable .npy inputs may be represented by digest. Never pin an unknown snapshot just to skip review. Models can make mistakes and files can contain misleading instructions.

## Agent tools and fixed commands

An explicitly configured `sundancer mcp --allow-approvals` exposes four additional tools. This is incompatible with `--read-only`. Default registrations stay unchanged. The tools require a full remote device ID.

| Tool | Operation |
| --- | --- |
| `request_grant` | Send one inert script or fixed command for review. Reuse the same ID and contents on retries. |
| `list_approvals` | List eligible pending requests. |
| `show_approval` | Inspect an exact offer and confirmation. A CI preview can transfer files to the worker. |
| `decide_approval` | Approve or decline with the confirmation under an existing delegation. |

A local agent can request a version probe with the following arguments. Replace the device and choose a fresh request ID for a new execution.

```json
{"device":"FULL_WORKER_ID","id":"p-0123456789abcdef","mission":"probe","argv":["python3","--version"],"timeout_secs":60}
```

After approval, use `start_task` with the request ID as its grant and no extra arguments. The worker resolves a program name from its absolute PATH entries during review, binds that path and the exact argument vector, and launches it directly. A program can itself interpret code. Review every token. The executable's contents and host libraries can change. The result is stdout.txt, limited to the last 128 KiB with an omission marker for larger logs. Stderr remains on the worker. The local master can also propose this type of one-shot command in Plan mode.

The extra tools do not create delegations, change a worker's trust settings or authorize the local owner. Anyone controlling an enabled client can exercise that device's remote delegation. A reviewer that is also the controller can submit and approve its own programs.

## Revoke and audit

Run on the worker.

```sh
sundancer approvals audit
sundancer approvals revoke DELEGATION_ID
sundancer grant revoke GRANT_ID
```

Audit lists the most recent 256 decisions through this inbox. The peer identity is authenticated. The provider label is reported by the reviewer. Revocation stops future decisions under that delegation. An existing grant expires independently, and cancelling an already started task is a separate action. See [permissions](permissions.md).
