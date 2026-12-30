# Authorization and data exposure

A Sundancer installation is intended for devices whose administrators trust one another. Local processes with access to the worker account can affect that account's state. Treat a writable `SUNDANCER_HOME` or a compromised worker as an administrative incident. See [SECURITY.md](../SECURITY.md) for private reporting.

## Authority by operation

| Operation | Who authorizes it | Scope and expiry |
| --- | --- | --- |
| Pair a device | Both operators | Authenticated membership. No implicit scripts, shared files or model access |
| [Trust a personal controller](personal.md#connect-once) | Worker owner | Arbitrary native commands as this account, plus access to the caller's direct task logs. Tied to both membership revisions until revoked |
| Run [project CI](projects.md) | Controller and each worker owner or delegate | A temporary share of the reviewed files, then a separate exact snapshot, runner, arguments, output policy, attempt count and expiry on each worker |
| Pass [stage inputs](pipeline-inputs.md) | Producer and receiver owners | A named export to the receiving identity and a byte-limited import from the named source grant |
| Read a trusted project | Controller operator | The chosen directory, session or saved identity. The selected local agent provider can receive excerpts |
| Execute a program | Worker owner or delegate | Caller identity and membership revision, mission, grant ID, script digest, optional snapshot and execution target, argument rules, pool, timeout, expiry, outputs and remaining uses |
| Read a task or fetch its results | Original authorized caller | The same worker and mission. The worker checks current membership and grant access |
| Copy snapshot inputs | Snapshot owner | A separate share bound to one peer and expiration. External files and their host paths are excluded |
| Ask a provider | Local operator, plus agent owner for delegated work | Model/provider permissions and call limits are separate from execution grants |
| Dispatch a replicated mission | A majority of that mission's voters, then the worker | A committed assignment still needs the worker's current authorization |
| Access MCP tools | Owner of the local client process | The connected process acts as the local device within the exposed tool set |

## Cluster jobs and readers

In the [2.0 queue](cluster.md), the submitter authorizes a fixed program, samples, worker set, readers and attempt limits. The full request is private to the submitting workspace and provisioned workers. Those workers can see all batch arguments. Restrict `workers` explicitly for private workloads. The optional Personal command trust relationship cannot be used to schedule arbitrary commands through this queue.

Trust each voter with job IDs, submitting identity, candidate IDs, reader IDs, request fingerprint, counts, timing, exit evidence and artifact metadata. Voting alone gives no right to fetch files. For a second voter to inspect a job, it must be named in `readers`. Each producing worker separately controls file access through `cluster allow-read` and `cluster revoke-read`. The original grant must still be valid and the membership generations must match. Revocation cannot recall previous downloads. Only the original submitter may cancel the batch.

## Delegated approval

The worker owner may [authorize a paired reviewer](approvals.md) for a specific controller and mission. The reviewer can inspect source and authorize native code within an attempt budget, a timeout and an expiry. A designated controller can approve its own submissions. Automatic review discloses evidence to the selected provider. The optional `mcp --allow-approvals` tools can use existing remote delegations. Revoking a delegation leaves previously issued grants in force.

## Automatic behavior in 1.7

The terminal can restore saved read-only checks and replace an interrupted controller for previously approved work. A replacement can spend remaining script authorizations as it continues the original run. It cannot grant access to another device, authorize source changes or automatically resume an analysis pipeline. Use `sundancer recovery disable` to clear the controller index and keep future starts under manual recovery. Revocation and cancellation are separate operations.

A remembered project pins routing preferences. Sending a changed revision still requires review. `/team` checks scoped analyst grants before planning and requires another decision before starting the saved graph. Team planning cannot read the working directory. Inspect the proposed questions and shared brief for sensitive text.

Installing the [login service](operations.md#login-service) starts a worker and runs maintenance as the login user. Desktop delivery and cache retention are separate opt-ins. Inspect `service install --dry-run`, `notifications status` and `storage retention` on the affected host. Keep the home private. A person who controls that account can modify its state.

## Script approval

When possible, authorize one caller, an immutable input, one expected output and one attempt. The worker stores reviewed bytes. A changed source file requires a new grant to take effect. The script digest covers the entry file. A [snapshot](vfs.md) also pins copied inputs. An absolute interpreter path does not pin the interpreter binary or all its dependencies.

1. Verify the caller's **full** endpoint ID, the mission and the operation. Device aliases are local conveniences and can change.
2. Review source, interpreter, execution environment, arguments, timeout, output names, expiry and maximum uses. The source preview treats submitted text as untrusted. An agent's description is advisory.
3. Authorize the program on the worker. A review request is inert until accepted. The controller normally starts the plan separately. For a local-only master draft, **S** combines both decisions after the source review. An existing grant permits matching future requests, including from an authorized MCP client.
4. Check `/grants here` or `sundancer grant list` on the owner. Inspect an accepted attempt before deciding whether to allow more work. Keep the grant ledger intact during recovery.

A CLI grant accepts up to 32 positional rules. Commas separate exact choices, with at most 64 choices per rule. `1..5` permits an inclusive integer range. A grant can declare up to 64 distinct portable output names. An omitted native output list permits all eligible top-level files. Guest grants require explicit names. Set `--max-runs` for a finite ceiling. If omitted, attempts can continue until expiry or revocation. The default grant lifetime is 86,400 seconds. The maximum is 30 days.

The worker checks and charges a fresh attempt in local persistent state. A replay with the same identity and request returns the recorded attempt. Changing its grant or arguments is a conflict. Failure, cancellation and timeout do not restore consumed uses. A completed attempt may still be readable when the last use was spent. Expiry, revocation or loss of membership can block later reads.

## Native and isolated execution

**Native programs run with the worker account's permissions.** Their working directory, a file allowlist, a process group and a timeout do not provide OS isolation. Programs can read other accessible files, call network services, launch subprocesses or write secrets into allowed results or logs. Use a dedicated account and a reviewed environment. Avoid personal credentials in a worker's environment.

Review the [execution matrix](execution.md) before selecting a Docker image, running container or experimental BoxLite guest. An existing container can already have sensitive host mounts and network access. The worker owner controls the selected target. An unavailable target fails without switching to native execution.

## Project trust and models

The master starts with restricted project access unless a matching directory was trusted earlier. `/open PATH` changes the project directory. Inspect the directory before granting read access. `/trust session` lasts for the current session. `/trust always` saves directory identity. `/trust off` disables subsequent reads. A changed directory identity invalidates the saved decision.

The read broker accepts bounded relative requests. It walks filesystem components without following links, restricts regular files and rejects common hidden, generated and credential paths. It caps a file at 1 MiB and a returned text segment at 8 KiB. In a trusted turn there can be two follow-up read rounds of up to four requests each. The provider can therefore receive selected excerpts without prompting for each path. Filters cannot recognize every secret. Do not trust a project whose contents should stay off the selected provider.

A message send and a plan launch are separate operations. In the terminal **Y** remembers a matching mission, agent, model, requested effort, workspace scope and roster across Chat, Plan and Design. Team planning is a separate scope. **O** sends once. Local analysis has its own scope bound to the run, models and inclusion of prior context. Explicit file and stderr attachments are single-use. It does not authorize another device to execute scripts. Treat model output, repository instructions, logs and imported results as untrusted data. Removing trust cannot recall material already disclosed.

## Client and file access

MCP serves JSON-RPC over stdio. An untrusted local client can submit work through its exposed tools or read data the local identity can access. Start with read-only registration for inspection. Read-only tools can still retrieve sensitive information. Keep the launch configuration and agent environment private. A registered skill supplies instructions and cannot create grants.

Use `snapshot share` only for reviewed copied inputs. Inspect the full list before sharing a directory. Exclude credentials and local configuration. Log access is separate from the declared result-file list. A verified digest establishes byte integrity. Evaluate the file’s contents independently.

## Stop, revoke and investigate

| Intention | Operation |
| --- | --- |
| Stop following updates | `/tracking off`. The worker continues |
| Stop a direct task | Request cancellation on its original worker with `/cancel @arch MISSION ID`. Confirm its final state |
| Revoke a script grant | Run `sundancer grant revoke GRANT` on the worker |
| Revoke a personal controller | Run `sundancer personal revoke CONTROLLER_ID` on the worker. This also withdraws the controller's personal one-use grants |
| Close a snapshot share | Run `sundancer snapshot revoke SHARE` on the owner |
| Remove local analysis permission | Use `/agents list` and `/agents revoke AGENT` |
| Remove a peer | Review the membership change in [network operations](network.md). Allow for disconnected peers |

Cancel before revoking if the caller must retain access to the result of cancellation. Revocation prevents future authorized requests once observed. It neither kills a running process nor erases received data. Never delete a ledger, copy an identity between live devices or reuse a task ID for different work to bypass a refusal.
