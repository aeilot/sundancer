# Network and device membership

[Beacon](components/beacon.md) uses the same QUIC application protocol on a private LAN and on an existing routed network such as Tailscale. Sundancer has no SSH requirement, public device directory or hosted relay. The endpoint starts with iroh's minimal configuration and disables iroh relays. The underlying network can still use its own relay.

A device persists its private identity locally. The authenticated endpoint ID identifies the peer. A nickname, hostname or address only helps locate it. Changing networks leaves ownership, mission membership and grants unchanged.

## Find a device

A worker normally advertises the `sundancer-v1` service over mDNS on eligible private or link-local IPv4 interfaces. An isolated LAN can work without a default route. The advertisement carries the endpoint ID, candidate addresses and an optional `nearby=1` capability flag. It carries no invitation credential, approval state, account, task or grant.

| Operation | What it establishes |
| --- | --- |
| `sundancer node discover --seconds 5` | Other advertisements received in the observation period. Check `nearby_pairing` before trying invitation-free pairing. |
| `/pair` | Candidates on the LAN and the local pairing window. A capable worker can appear while its window is closed. |
| `/fleet` or MCP `list_devices` | Known membership. A row can belong to a device that is currently offline. |
| `sundancer task --device @arch programs` | An authenticated read of permissions currently available to this controller. An empty list can mean that no grant was issued. |

Discovery filters the local identity and all local interface addresses, ignoring ports and normalizing IPv4-mapped addresses. It checks local addresses again before nearby pairing. Two homes on the same computer therefore require a manual invitation with an explicit loopback route. For an independent multicast check follow [LAN discovery](quick-start.md#check-lan-discovery). A successful join using a cached address alone does not test multicast.

## Pair once

1. Open `/pair` on both devices. The joining device selects the owner and presses Enter to inspect the identity, then Y to request admission.
2. The owner presses R to review the request. Compare both full device IDs through a trusted channel, then press Y to accept or N to decline. An approval is bound to the selected identity, connection, roster revision and request. List reordering cannot redirect the approval.
3. Check membership on both devices. The fleet owner signs the roster. New members can recognize each other after roster synchronization.

The owner's nearby window lasts at most five minutes. Closing it, timing out, losing the live request or changing the roster invalidates the request. If the UI says `Invitation only`, use M and transmit the invitation privately or upgrade and restart both workers. A manual invitation contains a credential and addresses. Do not paste one into an issue, shared log or agent prompt.

For a targeted invitation, bind the joining ID with `sundancer fleet invite --for ID`. The joiner can enter `/join --via HOST:PORT` and paste the invitation. For approvals requiring manual review, use `/fleet` or `/approve PREFIX`. See [pairing instructions](quick-start.md#pair-once) and the [isolated pairing test](../dev/v1/nearby.py).

## Refresh a route

A normal dial tries known paths and can rediscover by device ID. `--via` specifies an explicit address for the operation. `--no-mdns` disables multicast for that operation. Use an existing reachable IP or a hostname resolvable by the operating system. A private overlay alone grants no access.

```sh
sundancer remote --to "$DEVICE_ID" --via "$HOST_PORT" ping
sundancer task --device @arch --via "$HOST_PORT" programs
```

Set `DEVICE_ID` to the complete peer ID and `HOST_PORT` to its current host and UDP port. In the TUI use `/route @arch HOST:PORT` to validate and cache a new address. A matrix without a fixed `--route` can re-read cached addresses while reconnecting. An explicitly pinned route remains fixed. Reopen the original task and preserve its attempt ID and event cursor.

## Membership and authority

Joining a fleet confers no right to read a workspace, run a program, call a model, vote or invite others. A third computer in the fleet cannot retrieve an existing mission's outputs by virtue of joining. A share covers selected snapshot reads. Script grants and analyst grants have different scopes.

When requesting a new program, each remote owner checks the caller, source, arguments, output names, execution target, lifetime and uses in `/review`. The initiating user reviews the run separately. After approval the named caller can use the grant directly from CLI or MCP. A new attempt consumes another authorized use. Reconnecting to the same accepted identity does not. A disconnected worker learns about changes to the roster when they reach it. For immediate action on that worker, revoke locally and check active processes separately.

An MCP client connects over local stdio. There is no public MCP listening port. The server uses the local controller identity and can specify a `via` address on supported calls. A client can reconnect to an accepted task with the same workspace and task ID.

## Transport and recovery checks

Pairing and node traffic have separate ALPN identifiers. Control calls, event subscriptions and binary object transfers use separate streams. A worker persists acceptance before replying. An ambiguous timeout requires reconciliation by ID. An expired event cursor requires a fresh authorized view. No model is needed for reconnection.

Check the following conditions when changing [transport](https://github.com/aeilot/sundancer-beacon/blob/main/src/transport.rs) or the [protocol](protocol.md).

* Pair without internet connectivity. Then test a network with multicast disabled and an explicit route.
* Confirm denial for expired, replayed and wrong-identity invitations. Check that an unrelated third member cannot read an unshared file.
* Interrupt an acknowledgement and restore the route. Confirm one attempt, correct results and unchanged model usage.
* Test sleep, address changes and worker restarts independently. Record actual downtime separately from simulated time in unit tests.

See [two-machine acceptance](acceptance.md), [replication](state.md) and [permissions](permissions.md).
