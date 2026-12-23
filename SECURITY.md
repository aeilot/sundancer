# Security policy

**[Report a vulnerability privately on GitHub](https://github.com/aeilot/sundancer/security)** using **Report a vulnerability**. Please keep exploit details out of public issues, pull requests, logs and screenshots. If you cannot reach the form, [check GitHub's reporting instructions](https://docs.github.com/en/code-security/security-advisories/guidance-on-reporting-and-writing-information-about-vulnerabilities/privately-reporting-a-security-vulnerability). You can also open a public issue that says only that the private reporting channel is unavailable.

For a crash, setup problem or unexpected result without a security impact, use [Support](SUPPORT.md).

## What to send privately

- The affected commit or `sundancer --version`, operating systems, CPU architectures and which machine acted as controller.
- What an attacker needs, such as local access, a fleet membership, a grant, or access to a particular file.
- What you expected the permission check to prevent, what happened instead, and the smallest safe reproduction using disposable workspaces and synthetic data.
- The scope of exposure and any workaround you have tested.

Omit credentials even in private reports. Replace identifiers consistently with names such as `WORKER_A`. Never attach an entire Sundancer home. It can contain identity keys, a local control token, source code, history, job logs and private results.

## Scope and coordination

Include reports affecting current development builds, release candidates and older versions. Identify the oldest version you have actually tested. The project has no published long-term support schedule. An older version may need an upgrade to receive a fix.

Use the private advisory thread to coordinate reproduction, mitigation, a fix and public disclosure. A regression test should demonstrate the affected boundary with a harmless input. Keep any public fix description free of live credentials and private data.

## Trust boundaries

| Boundary | Expected behavior |
| --- | --- |
| Device pairing | LAN discovery exposes a device ID, a route and whether the worker supports nearby pairing. Nearby pairing requires the joining device and the fleet owner to confirm. A targeted invitation preapproves one ID. Pairing grants no access to scripts, files or agents. |
| MCP client | A local client inherits its controller's identity and active grants. `--read-only` permits reading available results, shared files and metadata and blocks starts, resumes and cancellation. Pipeline analysis requires `--allow-agents` and a separate worker grant. |
| Snapshot reads | A share is bound to a controller and membership revision. It exposes the snapshot's copied files. The MCP file tools exclude external bindings. Revocation cannot recall a received copy. |
| Delegated reviews | A worker owner can delegate script, fixed command and CI decisions to a paired device for one caller and mission. A controller designated as reviewer can approve its own code. Automatic review can disclose source to a provider and grant native execution. Check [scope, risks and revocation](docs/approvals.md) before enabling it. |
| Script review | An incoming proposal is inert text. The worker chooses the interpreter and resource pool. A grant authorizes its named caller within the approved scope until expiry, revocation or budget exhaustion. |
| Native execution | Scripts run with the worker account's filesystem and network access. Output filters restrict the files Sundancer returns. They do not isolate a process. |
| Guest execution | A worker can restrict a grant to a Docker image, a specific running container or an experimental BoxLite microVM. Trust the local engine and guest image. A running container retains its mounts and network. A missing dependency or changed approved target must never trigger automatic native execution. |
| Project directory | The selected master can request bounded text reads after local trust. Excerpts may be sent to its provider. A directory decision confers no write access through the reader and cannot authorize a remote task. |
| Coding workspaces | `--cow-project` delegates native commands and project sharing to the client. COW isolates project copies and restricts returned changes. It cannot restrict a native process to its working directory. Private Git history contains copies of all approved inputs. A conflict assignment can include local edits. Verify the recipient before sending. Approving an assigned agent also lets this controller send it a limited number of text instructions until its task ends. An agent's reply is untrusted text and starts nothing by itself. See [workspace boundaries](docs/coding-workspaces.md#limits-and-trust). |
| Result collection | Receipts and digests let the controller check the bytes it received. A compromised worker can still return dishonest measurements. |
| Mission chat | The chosen local CLI may send the question, recent mission exchanges, device and program metadata and task summaries to its provider. Check the plan, including every analysis question and recipient, before approval. The MCP catalog has no tool to read this transcript or approve a chat proposal. |
| Agent access | Workers authorize planning and analysis separately. Pipeline analysts receive the reviewed question and direct dependencies' metadata, measurements and prior analysis answers. Treat model replies as untrusted data. |
| Recovery | A worker may continue previously accepted work offline. Membership changes can take time to reach it. Revocation blocks future starts under that grant and leaves running processes alone. |

A script escaping its approved argument range, a stale identity inheriting a grant, or a remote peer receiving an unrelated file all warrant private reports. A trusted script reading a file that its OS account can access is inherent to native execution.

## Operating safely

Review [execution environments](docs/execution.md) and [project trust](docs/permissions.md#project-trust-and-models) before selecting a worker or provider. Use `/trust off` to stop new project reads. This cannot recall excerpts already sent. Review the contents of any diagnostic summary before sharing even a subset of it.

Use a private network and a dedicated, least-privileged worker account. Verify device IDs over a channel you trust. Read scripts, including generated scripts, before approval. Keep invitations, the contents of `SUNDANCER_HOME` and backups private. The local CLI, worker protocol and MCP server are trusted interfaces. Grant access to them as carefully as you would grant access to the account.

Use explicit `--output` names. Omitting them makes all eligible top-level task outputs available. Treat returned content and progress as untrusted data. They can contain instructions aimed at an agent. Check what the client will disclose to its provider. The default MCP service cannot grant execution. With `--allow-approvals`, a trusted MCP client can submit inert requests and use existing remote delegations. It cannot create delegations, add peers or approve shares.

Review `/grants here` on each worker and revoke unused grants with `/revoke ID`. Inspect file shares with `sundancer snapshot shares` and withdraw them with `sundancer snapshot revoke SHARE_ID`. If an approved job itself must stop, identify it on the worker with `sundancer job list` and request cancellation with `sundancer job cancel JOB_ID`. See [incident and recovery steps](docs/troubleshooting.md#stop-a-job-or-revoke-access).
