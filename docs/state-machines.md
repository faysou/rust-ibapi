# State machines

Interactive Brokers documents what each TWS message means, not the order TWS sends messages in,
so a client that recovers streams or tracks connectivity has to encode what TWS was seen to do.
Where this client's behaviour depends on that order, the behaviour is a table on this page. Each
row says what the client does on one event in one state, and cites a recording in
[`docs/wire-facts`](wire-facts/README.md) or the probe that would settle it. A test compares
every row with what the code does, and fails when they disagree or when this page does not hold
the table the test renders. A message no row expects logs a warning that starts with `spec gap:`.

To read a row: in these states, on this event, the next state and the action are the ones given.
`any` covers every value of its column, and `same` keeps the state.

Each item in an Evidence column is one of:

- a link to a heading in `docs/wire-facts`: behaviour recorded on a live TWS or IB Gateway;
- `ASSUMED:` with a link to a probe in [`docs/block-issues.md`](block-issues.md#state-machines-open-assumptions):
  not yet recorded; the probe says what to run to settle it;
- `LIBRARY:` with a reason: an event the library itself produces, or a choice that makes no claim
  about TWS.

A gap is logged in one shape for every machine:

```text
spec gap: <machine>: state <state>, event <event>
```

It means the client met something the tables do not cover, most often a message from TWS that no
recording describes. Report it in an issue with the notices around it: it is the next recording,
and the next row.

## Resubscribing streams

[`Client::resubscribing`](https://docs.rs/ibapi/latest/ibapi/client/struct.Client.html#method.resubscribing)
(and the [blocking client's](https://docs.rs/ibapi/latest/ibapi/client/blocking/struct.Client.html#method.resubscribing))
keeps a stream going across a lost connection, a 10182 that ended a keep-up-to-date bar request,
and a 1101 (connectivity restored, data lost). The caller sees the stream's items, a marker where
each gap is (`Gap::Reconnected` after a reconnect, the 10182 notice, or the 1101 notice), then the
items of the reopened request. The loop is one function, `step` in `src/subscriptions/resubscribe.rs`; the
blocking iterator and the async stream only carry out its actions and report what happened next.
The table lives in `resubscribe_tests.rs`, and a test runs every pair of state and event through
`step`: each pair is one row, or one of the pairs no driver produces.

**States:**

- `opening`: about to send the request, the first time or after cancelling the old one.
- `reopening after a reconnect`: the connection was lost; once it is back, the request is sent
  again and `Gap::Reconnected` goes before its first item.
- `reopening unconfirmed`: a farm wait ended before TWS confirmed the historical-data farms back,
  and the request is sent anyway.
- `reading`: the client is reading the subscription for the caller.
- `holding`: the caller has the last item, and the client holds the subscription until the next
  poll.
- `waiting (farm down)` and `waiting (no farm down)`: a 10182 ended the request, and the client
  waits for the historical-data farms. The wait starts from a mark: the link state when the 10182
  arrived, or when the read returned for a subscription that took none. It is `farm down` when a
  historical-data farm was down at the mark.
- `ended`.

A request is unconfirmed when it went out before TWS confirmed the historical-data farms back and
no bar has arrived on it: `reading unconfirmed` and `holding unconfirmed`. In the Next state
column, `(unconfirmed kept)` keeps it as it was.

**Events:** the caller polls; the request was sent, failed, or met a lost connection; the
subscription returned data, a notice, a gap, an error, a lost connection, a 10182, or its end; the farm
watch woke the read with a 1101 or a confirmation; the cancel was written; the farm wait ended; the
reconnect ended. A listed notice or error is one from TWS that the code table below lists, or a
routine warning or data advisory. An unlisted one is any other from TWS. A lag gap is the
`Gap::Lagged` an async subscription yields when its consumer fell behind; a library error is the
client's own, such as a shutdown.

**What reopens a stream:** a 1101 reopens every stream; a 1100 none. A 1102 reopens only a
request sent before TWS confirmed the historical-data farms back; other streams resumed on their
own request ids across it
([streams across an internet outage](wire-facts/market-data.md#streams-across-an-internet-outage)).
The [farm wait](#farm-wait) tables say when the farms count as confirmed.

**Left to the drivers:** a wake-up is reported before an item already queued, since the item
belongs to a request the 1101 voided, and a driver can report only one of the two. Sorting what a
subscription returned into an event is `Read::new`.

| In states | On event | Next state | Action | Evidence |
| --- | --- | --- | --- | --- |
| opening, reopening after a reconnect, reopening unconfirmed | caller polls | same | send the request | LIBRARY: the caller asks for the next item |
| holding, holding unconfirmed | caller polls | reading (unconfirmed kept) | read; wake on a 1101, and on a confirmation if unconfirmed | LIBRARY: the caller asks for the next item |
| waiting (farm down) | caller polls | same | wait for the farms, up to 15 min | [Streams across an internet outage](wire-facts/market-data.md#streams-across-an-internet-outage)<br>LIBRARY: a bound on a wait no notice may end; a reopen sent before the farms return is reopened again at their OK |
| waiting (no farm down) | caller polls | same | wait for the farms, up to 30 s | ASSUMED: [a 10182 with no historical-data farm reported down](block-issues.md#a-10182-with-no-historical-data-farm-reported-down) |
| ended | caller polls | ended | end the stream | LIBRARY: the stream has ended |
| opening | request sent | reading | read; wake on a 1101 | LIBRARY: a first open, or a reopen after a cancel |
| reopening unconfirmed | request sent | reading unconfirmed | read; wake on a 1101 or a confirmation | [Streams across an internet outage](wire-facts/market-data.md#streams-across-an-internet-outage) |
| reopening after a reconnect | request sent | holding | yield `Gap::Reconnected` | [TWS restart and reconnect](wire-facts/protocol.md#tws-restart-and-reconnect) |
| opening, reopening after a reconnect, reopening unconfirmed | connection lost while sending | same | wait for the reconnect | LIBRARY: a request refused or cut off by a lost connection reached no live session |
| opening, reopening after a reconnect, reopening unconfirmed | send failed | ended | yield the error | LIBRARY: an error opening the request is the caller's |
| opening, reopening after a reconnect, reopening unconfirmed | reconnected | same | send the request | LIBRARY: the connection is back |
| opening, reopening after a reconnect, reopening unconfirmed | reconnect failed | ended | yield the error | LIBRARY: the reconnect gave up |
| opening | cancel written (1101 kept) | same | yield the 1101 | LIBRARY: the cancel is written before the reopen's request; the 1101 marks the gap |
| opening | cancel written | same | send the request | LIBRARY: the cancel is written before the reopen's request |
| reading, reading unconfirmed | woken by a 1101, woken by a 1101 and a confirmation | opening | cancel, then yield the 1101 | ASSUMED: [an outage that ends in 1101](block-issues.md#an-outage-that-ends-in-1101) |
| reading unconfirmed | woken by a confirmation | opening | cancel | [Streams across an internet outage](wire-facts/market-data.md#streams-across-an-internet-outage) |
| reading | woken by a confirmation | reading | read; wake on a 1101; log a spec gap | LIBRARY: a confirmation the read did not watch for; the subscription comes back, so the read goes on |
| reading, reading unconfirmed | woken for nothing | reading (unconfirmed kept) | read; wake on a 1101, and on a confirmation if unconfirmed | LIBRARY: a farm change that concerns no wake-up of this request |
| reading, reading unconfirmed | data | holding | yield the item | [Streams across an internet outage](wire-facts/market-data.md#streams-across-an-internet-outage) |
| reading, reading unconfirmed | listed notice | holding (unconfirmed kept) | yield the item | LIBRARY: the code is in the stream code table below, with its evidence |
| reading, reading unconfirmed | unlisted notice | holding (unconfirmed kept) | yield the item; log a spec gap | LIBRARY: no wire fact describes the code, so it is passed on and reported |
| reading, reading unconfirmed | lag gap | holding (unconfirmed kept) | yield the item | LIBRARY: a gap the library itself reports (`Gap::Lagged`) |
| reading, reading unconfirmed | a snapshot's last item | ended | yield the item | LIBRARY: nothing follows a snapshot's last item |
| reading, reading unconfirmed | connection lost | reopening after a reconnect | wait for the reconnect | [TWS restart and reconnect](wire-facts/protocol.md#tws-restart-and-reconnect) |
| reading, reading unconfirmed | 10182 | waiting (marked at the 10182) | yield the 10182 | [Streams across an internet outage](wire-facts/market-data.md#streams-across-an-internet-outage) |
| reading, reading unconfirmed | 10182 with no mark | waiting (marked at the read) | yield the 10182 | LIBRARY: a subscription routed no mark, so the wait starts at the read |
| reading, reading unconfirmed | listed error | ended | yield the error | LIBRARY: the code is in the stream code table below, with its evidence |
| reading, reading unconfirmed | unlisted error | ended | yield the error; log a spec gap | LIBRARY: no wire fact describes the code, so it ends the stream for the caller to see, and is reported |
| reading, reading unconfirmed | library error | ended | yield the error | LIBRARY: the library's own error (a shutdown, a parse failure) ends the stream |
| reading, reading unconfirmed | subscription ended | ended | end the stream | LIBRARY: the subscription ended |
| waiting (farm down), waiting (no farm down) | wait ends: confirmed | opening | send the request | [Streams across an internet outage](wire-facts/market-data.md#streams-across-an-internet-outage) |
| waiting (farm down), waiting (no farm down) | wait ends: farm inactive | reopening unconfirmed | send the request | ASSUMED: [2107 on a historical-data farm that reported broken](block-issues.md#2107-on-a-historical-data-farm-that-reported-broken) |
| waiting (farm down), waiting (no farm down) | wait ends: timed out | reopening unconfirmed | send the request | [Streams across an internet outage](wire-facts/market-data.md#streams-across-an-internet-outage) |
| waiting (farm down), waiting (no farm down) | wait ends: session ended | reopening after a reconnect | wait for the reconnect | [TWS restart and reconnect](wire-facts/protocol.md#tws-restart-and-reconnect) |

Every other pair of state and event is one no driver produces. It logs a spec gap, and the loop
goes on as if the caller polled, or ends while the driver holds the subscription.

<details>
<summary>The 26 groups of pairs no driver produces</summary>

| In states | On events | Why no driver produces it |
| --- | --- | --- |
| opening, reopening after a reconnect, reopening unconfirmed | data, a snapshot's last item, listed notice, unlisted notice, lag gap, connection lost, 10182, 10182 with no mark, listed error, unlisted error, library error, subscription ended | no subscription is open |
| opening, reopening after a reconnect, reopening unconfirmed | woken by a 1101, woken by a 1101 and a confirmation, woken by a confirmation, woken for nothing | no subscription is open |
| opening, reopening after a reconnect, reopening unconfirmed | wait ends: confirmed, wait ends: farm inactive, wait ends: timed out, wait ends: session ended | no farm wait runs |
| reopening after a reconnect, reopening unconfirmed | cancel written (1101 kept), cancel written | only a reopen after a 1101 or a confirmation cancels |
| holding, holding unconfirmed | request sent, connection lost while sending, send failed | the subscription is held between items; only a poll goes on |
| holding, holding unconfirmed | data, a snapshot's last item, listed notice, unlisted notice, lag gap, connection lost, 10182, 10182 with no mark, listed error, unlisted error, library error, subscription ended | the subscription is held between items; only a poll goes on |
| holding, holding unconfirmed | woken by a 1101, woken by a 1101 and a confirmation, woken by a confirmation, woken for nothing | the subscription is held between items; only a poll goes on |
| holding, holding unconfirmed | cancel written (1101 kept), cancel written | the subscription is held between items; only a poll goes on |
| holding, holding unconfirmed | wait ends: confirmed, wait ends: farm inactive, wait ends: timed out, wait ends: session ended | the subscription is held between items; only a poll goes on |
| holding, holding unconfirmed | reconnected, reconnect failed | the subscription is held between items; only a poll goes on |
| reading, reading unconfirmed | caller polls | the driver holds the subscription |
| reading, reading unconfirmed | request sent, connection lost while sending, send failed | the driver holds the subscription |
| reading, reading unconfirmed | cancel written (1101 kept), cancel written | the driver holds the subscription |
| reading, reading unconfirmed | wait ends: confirmed, wait ends: farm inactive, wait ends: timed out, wait ends: session ended | the driver holds the subscription |
| reading, reading unconfirmed | reconnected, reconnect failed | the driver holds the subscription |
| waiting (farm down), waiting (no farm down) | request sent, connection lost while sending, send failed | no request is open |
| waiting (farm down), waiting (no farm down) | data, a snapshot's last item, listed notice, unlisted notice, lag gap, connection lost, 10182, 10182 with no mark, listed error, unlisted error, library error, subscription ended | no request is open |
| waiting (farm down), waiting (no farm down) | woken by a 1101, woken by a 1101 and a confirmation, woken by a confirmation, woken for nothing | no request is open |
| waiting (farm down), waiting (no farm down) | cancel written (1101 kept), cancel written | no request is open |
| waiting (farm down), waiting (no farm down) | reconnected, reconnect failed | no reconnect wait runs |
| ended | request sent, connection lost while sending, send failed | the stream has ended |
| ended | data, a snapshot's last item, listed notice, unlisted notice, lag gap, connection lost, 10182, 10182 with no mark, listed error, unlisted error, library error, subscription ended | the stream has ended |
| ended | woken by a 1101, woken by a 1101 and a confirmation, woken by a confirmation, woken for nothing | the stream has ended |
| ended | cancel written (1101 kept), cancel written | the stream has ended |
| ended | wait ends: confirmed, wait ends: farm inactive, wait ends: timed out, wait ends: session ended | the stream has ended |
| ended | reconnected, reconnect failed | the stream has ended |

</details>

**Stream codes:** a code from TWS in this table is passed on with no spec gap. An unlisted notice
is yielded and an unlisted error ends the stream, as before, and each also logs a spec gap with its
code and text.

| Code from TWS | Read as | Evidence |
| --- | --- | --- |
| 165 | notice: yielded | [Streams across an internet outage](wire-facts/market-data.md#streams-across-an-internet-outage) |
| 2151 | notice: yielded | [A positions request during an internet outage gets 2151, then nothing](wire-facts/accounts.md#a-positions-request-during-an-internet-outage-gets-2151-then-nothing) |
| 10167 | notice: yielded | [Market data type and permission notices](wire-facts/market-data.md#market-data-type-and-permission-notices) |
| 10197 | notice: yielded | [Streams across an internet outage](wire-facts/market-data.md#streams-across-an-internet-outage) |
| 10299 | notice: yielded | [10299 `whatToShow` substitution](wire-facts/market-data.md#10299-whattoshow-substitution) |
| 162 | error: ends the stream | [Cancel after a request-bound terminal error](wire-facts/protocol.md#cancel-after-a-request-bound-terminal-error) |
| 200 | error: ends the stream | [Cancel after a request-bound terminal error](wire-facts/protocol.md#cancel-after-a-request-bound-terminal-error)<br>[Internet outage: notices and timing](wire-facts/protocol.md#internet-outage-notices-and-timing) |
| 321 | error: ends the stream | [Cancel after a request-bound terminal error](wire-facts/protocol.md#cancel-after-a-request-bound-terminal-error) |
| 354 | error: ends the stream | [Cancel after a request-bound terminal error](wire-facts/protocol.md#cancel-after-a-request-bound-terminal-error) |
| 420 | error: ends the stream | [Cancel after a request-bound terminal error](wire-facts/protocol.md#cancel-after-a-request-bound-terminal-error) |
| 2151 | error: ends the stream | [A positions request during an internet outage gets 2151, then nothing](wire-facts/accounts.md#a-positions-request-during-an-internet-outage-gets-2151-then-nothing) |
| 10089 | error: ends the stream | [Market data type and permission notices](wire-facts/market-data.md#market-data-type-and-permission-notices) |
| 10092 | error: ends the stream | [Cancel after a request-bound terminal error](wire-facts/protocol.md#cancel-after-a-request-bound-terminal-error) |
| 10168 | error: ends the stream | [Cancel after a request-bound terminal error](wire-facts/protocol.md#cancel-after-a-request-bound-terminal-error) |
| 10189 | error: ends the stream | [Cancel after a request-bound terminal error](wire-facts/protocol.md#cancel-after-a-request-bound-terminal-error) |
| 10314 | error: ends the stream | [Cancel after a request-bound terminal error](wire-facts/protocol.md#cancel-after-a-request-bound-terminal-error) |
| any warning or data advisory (`Notice::category()`) | notice: yielded | LIBRARY: the crate classifies the code as a warning or a data advisory, after which TWS goes on with the request |

## Farm wait

`Client::resubscribing` compares the link state when the stream's request went out (or a 10182
ended it) with now, and asks three questions, one table each: does a 1101 since then wake the
read; has TWS confirmed the historical-data farms back; how does a farm wait end. The answers are
`data_lost_since`, `confirmed` and `recovery` in `src/transport/farm_watch.rs`, and the tables
live in `farm_watch_tests.rs`. A test runs all 108 reachable combinations through the three
functions: every combination is exactly one row of each table, and the answer is compared.

The columns: the historical-data farm at the mark (not down, broken, or inactive after broken);
whether one broke since; the farm now; whether a 1101 or 1102 came since; and whether the session
ended, by a lost connection or by the client closing. A farm is inactive after broken when it went
inactive (2107) after reporting broken, with no OK, 1101 or 1102 since; nothing says it serves
again, so it counts as down. A lost connection forgets every farm, so after one the farm is never
down.

A session that ended confirms nothing: its requests are gone, so the stream reopens behind
`Gap::Reconnected`, and nothing is cancelled.

| Historical farm at the mark | Broke since | Now | Restored since | Session ended | Read woken by a 1101 | Evidence |
| --- | --- | --- | --- | --- | --- | --- |
| any | any | any | 1101 | any | yes | ASSUMED: [an outage that ends in 1101](block-issues.md#an-outage-that-ends-in-1101) |
| any | any | any | no, 1102 | any | no | [Streams across an internet outage](wire-facts/market-data.md#streams-across-an-internet-outage) |

| Historical farm at the mark | Broke since | Now | Restored since | Session ended | Confirmed | Evidence |
| --- | --- | --- | --- | --- | --- | --- |
| any | any | any | any | connection lost | no | [TWS restart and reconnect](wire-facts/protocol.md#tws-restart-and-reconnect) |
| any | any | any | any | client closed | no | LIBRARY: the client shut down; its requests are gone |
| any | any | any | 1102, 1101 | no | yes | [Internet outage: notices and timing](wire-facts/protocol.md#internet-outage-notices-and-timing)<br>ASSUMED: [a 1101 or 1102 while a historical-data farm still reports broken](block-issues.md#a-1101-or-1102-while-a-historical-data-farm-still-reports-broken) |
| broken, inactive after broken | any | not down | no | no | yes | [Streams across an internet outage](wire-facts/market-data.md#streams-across-an-internet-outage) |
| not down | yes | not down | no | no | yes | [Streams across an internet outage](wire-facts/market-data.md#streams-across-an-internet-outage) |
| not down | no | not down | no | no | no | ASSUMED: [a 10182 with no historical-data farm reported down](block-issues.md#a-10182-with-no-historical-data-farm-reported-down) |
| any | any | broken | no | no | no | [Streams across an internet outage](wire-facts/market-data.md#streams-across-an-internet-outage) |
| any | any | inactive after broken | no | no | no | ASSUMED: [2107 on a historical-data farm that reported broken](block-issues.md#2107-on-a-historical-data-farm-that-reported-broken) |

| Historical farm at the mark | Broke since | Now | Restored since | Session ended | Farm wait ends | Evidence |
| --- | --- | --- | --- | --- | --- | --- |
| any | any | any | any | connection lost | session ended | [TWS restart and reconnect](wire-facts/protocol.md#tws-restart-and-reconnect) |
| any | any | any | any | client closed | session ended | LIBRARY: the client shut down |
| any | any | any | 1102, 1101 | no | confirmed | [Internet outage: notices and timing](wire-facts/protocol.md#internet-outage-notices-and-timing)<br>ASSUMED: [a 1101 or 1102 while a historical-data farm still reports broken](block-issues.md#a-1101-or-1102-while-a-historical-data-farm-still-reports-broken) |
| broken, inactive after broken | any | not down | no | no | confirmed | [Streams across an internet outage](wire-facts/market-data.md#streams-across-an-internet-outage) |
| not down | yes | not down | no | no | confirmed | [Streams across an internet outage](wire-facts/market-data.md#streams-across-an-internet-outage) |
| any | any | inactive after broken | no | no | farm inactive | ASSUMED: [2107 on a historical-data farm that reported broken](block-issues.md#2107-on-a-historical-data-farm-that-reported-broken) |
| any | any | broken | no | no | keeps waiting until its deadline | [Streams across an internet outage](wire-facts/market-data.md#streams-across-an-internet-outage) |
| not down | no | not down | no | no | keeps waiting until its deadline | ASSUMED: [a 10182 with no historical-data farm reported down](block-issues.md#a-10182-with-no-historical-data-farm-reported-down) |

## Link state

[`Client::link_state()`](https://docs.rs/ibapi/latest/ibapi/client/struct.Client.html#method.link_state)
returns a [`LinkState`](https://docs.rs/ibapi/latest/ibapi/struct.LinkState.html): TWS's link to
IB as a [`TwsLink`](https://docs.rs/ibapi/latest/ibapi/enum.TwsLink.html) (`Up`, `Lost { since }`
or `Unknown { since }`), the last status of each data farm this session, and three counters:
`epoch` (1101s and 1102s seen), `data_losses` (1101s seen) and `session` (connections lost). TWS
sends 1100 when its link to IB is lost (2110 to a session that connects during the outage), 1101
or 1102 when it is back, and a farm notice when a data farm breaks, recovers, connects or goes
idle. It sends nothing while the link is up, so a healthy
session stays `Unknown`. The client applies each notice before the notice stream delivers it, and
the farm wait above reads the same state.

The machine is `LinkMachine::step` in `src/transport/link_state.rs`, and its table lives in
`link_state_tests.rs`. A test runs all 3792 reachable inputs through `step`: every input is
exactly one row, and the whole state after the step is compared, including what the farm wait
reads.

The columns: `tws` before the event; the kind and last status of the farm a farm notice reports on;
whether the client was closed; the event: a notice, the client opening a socket to TWS before the
handshake (on the connect and on every reconnect), a lost connection, or the client closing. Which
statuses a farm kind can have comes from its notice codes. Whether the farm is named, and other
farms, are not columns: no row depends on them. Then gives what changes, in `LinkState` fields;
"historical breaks" counts the historical-data farms that reported broken, which the farm wait
reads.

A 1101 or 1102 while the link is up means the 1100 was missed or never sent. The machine logs a
spec gap and still applies the notice: the link is up, and a 1101 still counts as data lost, so
streams reopen.

A session that connects during an outage gets no 1100: TWS sends 2110 in its handshake, then the
same 1102 as the older sessions at the restore. `Unknown` and a 1100 still holds for a session's
own first outage, but a session that connects mid-outage leaves `Unknown` on the 2110. A 2110 on a
session whose link a notice already reported has not been seen: `Lost` keeps its first `since`,
and `Up` goes to `Lost` with a spec gap.

| Link | Farm kind | Farm before | Client closed | Event | Then | Evidence |
| --- | --- | --- | --- | --- | --- | --- |
| Up | any | any | any | 1100 (link lost) | `tws` Lost since now | [Internet outage: notices and timing](wire-facts/protocol.md#internet-outage-notices-and-timing) |
| Unknown | any | any | any | 1100 (link lost) | `tws` Lost since now | [Internet outage: notices and timing](wire-facts/protocol.md#internet-outage-notices-and-timing)<br>[A session that connects during an internet outage](wire-facts/protocol.md#a-session-that-connects-during-an-internet-outage) |
| Lost | any | any | any | 1100 (link lost) | nothing changes | [Internet outage: notices and timing](wire-facts/protocol.md#internet-outage-notices-and-timing) |
| Lost | any | any | any | 1102 (restored, data kept) | `tws` Up; no farm inactive after broken; `epoch` + 1 | [Internet outage: notices and timing](wire-facts/protocol.md#internet-outage-notices-and-timing) |
| Unknown | any | any | any | 1102 (restored, data kept) | `tws` Up; no farm inactive after broken; `epoch` + 1 | [A session that connects during an internet outage](wire-facts/protocol.md#a-session-that-connects-during-an-internet-outage) |
| Up | any | any | any | 1102 (restored, data kept) | no farm inactive after broken; `epoch` + 1; logs a spec gap | ASSUMED: [a 1101 or 1102 with no 1100 before it on the session](block-issues.md#a-1101-or-1102-with-no-1100-before-it-on-the-session) |
| Lost | any | any | any | 1101 (restored, data lost) | `tws` Up; no farm inactive after broken; `epoch` + 1; `data_losses` + 1 | [Internet outage: notices and timing](wire-facts/protocol.md#internet-outage-notices-and-timing)<br>ASSUMED: [an outage that ends in 1101](block-issues.md#an-outage-that-ends-in-1101) |
| Unknown | any | any | any | 1101 (restored, data lost) | `tws` Up; no farm inactive after broken; `epoch` + 1; `data_losses` + 1 | [Internet outage: notices and timing](wire-facts/protocol.md#internet-outage-notices-and-timing)<br>[A session that connects during an internet outage](wire-facts/protocol.md#a-session-that-connects-during-an-internet-outage)<br>ASSUMED: [an outage that ends in 1101](block-issues.md#an-outage-that-ends-in-1101) |
| Up | any | any | any | 1101 (restored, data lost) | no farm inactive after broken; `epoch` + 1; `data_losses` + 1; logs a spec gap | [Internet outage: notices and timing](wire-facts/protocol.md#internet-outage-notices-and-timing)<br>ASSUMED: [an outage that ends in 1101](block-issues.md#an-outage-that-ends-in-1101)<br>ASSUMED: [a 1101 or 1102 with no 1100 before it on the session](block-issues.md#a-1101-or-1102-with-no-1100-before-it-on-the-session) |
| Unknown | any | any | any | 2110 | `tws` Lost since now | [A session that connects during an internet outage](wire-facts/protocol.md#a-session-that-connects-during-an-internet-outage) |
| Lost | any | any | any | 2110 | nothing changes | ASSUMED: [a 2110 on a session whose link a notice already reported](block-issues.md#a-2110-on-a-session-whose-link-a-notice-already-reported) |
| Up | any | any | any | 2110 | `tws` Lost since now; logs a spec gap | ASSUMED: [a 2110 on a session whose link a notice already reported](block-issues.md#a-2110-on-a-session-whose-link-a-notice-already-reported) |
| any | any | any | any | 1300 | nothing changes | [Internet outage: notices and timing](wire-facts/protocol.md#internet-outage-notices-and-timing)<br>ASSUMED: [a 1300 during an outage or a TWS restart](block-issues.md#a-1300-during-an-outage-or-a-tws-restart) |
| any | any | any | any | any other notice | nothing changes | LIBRARY: the machine reads 1100, 1101, 1102, 2110 and the farm codes only |
| Up, Unknown | any | any | any | connection lost | `tws` Unknown since now; every farm forgotten; no farm inactive after broken; `session` + 1 | [TWS restart and reconnect](wire-facts/protocol.md#tws-restart-and-reconnect) |
| Lost | any | any | any | connection lost | `tws` Unknown since now; every farm forgotten; no farm inactive after broken; `session` + 1 | [Internet outage: notices and timing](wire-facts/protocol.md#internet-outage-notices-and-timing)<br>ASSUMED: [an outage that drops the API socket](block-issues.md#an-outage-that-drops-the-api-socket) |
| Unknown | any | any | any | socket opened | `tws` Unknown since now; every farm forgotten; no farm inactive after broken | [TWS restart and reconnect](wire-facts/protocol.md#tws-restart-and-reconnect) |
| Up, Lost | any | any | any | socket opened | `tws` Unknown since now; every farm forgotten; no farm inactive after broken | LIBRARY: a connect or reconnect attempt failed in its handshake after TWS sent notices, and the next attempt opens a socket |
| any | any | any | no | client closed | the client is closed | LIBRARY: the client shut down |
| any | any | any | yes | client closed | nothing changes | LIBRARY: the client shut down already |
| any | market data, sec-def | not reported | any | farm OK | the farm takes the notice's status | [Data-farm notices](wire-facts/protocol.md#data-farm-notices) |
| any | market data, sec-def | not reported | any | farm broken | the farm takes the notice's status | [TWS restart and reconnect](wire-facts/protocol.md#tws-restart-and-reconnect) |
| any | market data | not reported | any | farm inactive | the farm takes the notice's status | ASSUMED: [record every data-farm notice through outages and TWS restarts](block-issues.md#record-every-data-farm-notice-through-outages-and-tws-restarts) |
| any | market data | not reported | any | farm connecting | the farm takes the notice's status | [Data-farm notices](wire-facts/protocol.md#data-farm-notices) |
| any | market data, sec-def | OK | any | farm broken | the farm takes the notice's status | [Internet outage: notices and timing](wire-facts/protocol.md#internet-outage-notices-and-timing) |
| any | market data | OK | any | farm inactive | the farm takes the notice's status | [Data-farm notices](wire-facts/protocol.md#data-farm-notices) |
| any | market data | OK | any | farm connecting | the farm takes the notice's status | ASSUMED: [record every data-farm notice through outages and TWS restarts](block-issues.md#record-every-data-farm-notice-through-outages-and-tws-restarts) |
| any | market data, sec-def | broken | any | farm OK | the farm takes the notice's status | [Data-farm notices](wire-facts/protocol.md#data-farm-notices)<br>[Internet outage: notices and timing](wire-facts/protocol.md#internet-outage-notices-and-timing) |
| any | market data | broken | any | farm inactive | the farm takes the notice's status | [Internet outage: notices and timing](wire-facts/protocol.md#internet-outage-notices-and-timing) |
| any | market data | broken | any | farm connecting | the farm takes the notice's status | ASSUMED: [record every data-farm notice through outages and TWS restarts](block-issues.md#record-every-data-farm-notice-through-outages-and-tws-restarts) |
| any | market data | inactive | any | farm OK, farm broken, farm connecting | the farm takes the notice's status | ASSUMED: [record every data-farm notice through outages and TWS restarts](block-issues.md#record-every-data-farm-notice-through-outages-and-tws-restarts) |
| any | market data | connecting | any | farm OK | the farm takes the notice's status | [Data-farm notices](wire-facts/protocol.md#data-farm-notices) |
| any | market data | connecting | any | farm broken, farm inactive | the farm takes the notice's status | ASSUMED: [record every data-farm notice through outages and TWS restarts](block-issues.md#record-every-data-farm-notice-through-outages-and-tws-restarts) |
| any | market data | inactive | any | farm inactive | nothing changes | [Data-farm notices](wire-facts/protocol.md#data-farm-notices) |
| any | market data, sec-def | OK | any | farm OK | nothing changes | ASSUMED: [record every data-farm notice through outages and TWS restarts](block-issues.md#record-every-data-farm-notice-through-outages-and-tws-restarts) |
| any | market data, sec-def | broken | any | farm broken | nothing changes | ASSUMED: [record every data-farm notice through outages and TWS restarts](block-issues.md#record-every-data-farm-notice-through-outages-and-tws-restarts) |
| any | market data | connecting | any | farm connecting | nothing changes | ASSUMED: [record every data-farm notice through outages and TWS restarts](block-issues.md#record-every-data-farm-notice-through-outages-and-tws-restarts) |
| any | historical data | not reported | any | farm OK | the farm takes the notice's status | [Data-farm notices](wire-facts/protocol.md#data-farm-notices) |
| any | historical data | not reported | any | farm broken | the farm takes the notice's status; historical breaks + 1 | ASSUMED: [record every data-farm notice through outages and TWS restarts](block-issues.md#record-every-data-farm-notice-through-outages-and-tws-restarts) |
| any | historical data | OK | any | farm broken | the farm takes the notice's status; historical breaks + 1 | [Internet outage: notices and timing](wire-facts/protocol.md#internet-outage-notices-and-timing) |
| any | historical data | not reported, OK | any | farm inactive | the farm takes the notice's status | ASSUMED: [record every data-farm notice through outages and TWS restarts](block-issues.md#record-every-data-farm-notice-through-outages-and-tws-restarts) |
| any | historical data | OK | any | farm OK | nothing changes | ASSUMED: [record every data-farm notice through outages and TWS restarts](block-issues.md#record-every-data-farm-notice-through-outages-and-tws-restarts) |
| any | historical data | broken | any | farm OK | the farm takes the notice's status | [Internet outage: notices and timing](wire-facts/protocol.md#internet-outage-notices-and-timing) |
| any | historical data | broken | any | farm broken | nothing changes | ASSUMED: [record every data-farm notice through outages and TWS restarts](block-issues.md#record-every-data-farm-notice-through-outages-and-tws-restarts) |
| any | historical data | broken | any | farm inactive | the farm takes the notice's status; the farm is inactive after broken | ASSUMED: [2107 on a historical-data farm that reported broken](block-issues.md#2107-on-a-historical-data-farm-that-reported-broken) |
| any | historical data | inactive | any | farm broken | the farm takes the notice's status; historical breaks + 1 | ASSUMED: [record every data-farm notice through outages and TWS restarts](block-issues.md#record-every-data-farm-notice-through-outages-and-tws-restarts) |
| any | historical data | inactive | any | farm OK | the farm takes the notice's status | ASSUMED: [record every data-farm notice through outages and TWS restarts](block-issues.md#record-every-data-farm-notice-through-outages-and-tws-restarts) |
| any | historical data | inactive | any | farm inactive | nothing changes | ASSUMED: [record every data-farm notice through outages and TWS restarts](block-issues.md#record-every-data-farm-notice-through-outages-and-tws-restarts) |
| any | historical data | inactive after broken | any | farm broken | the farm takes the notice's status; no longer inactive after broken; historical breaks + 1 | ASSUMED: [2107 on a historical-data farm that reported broken](block-issues.md#2107-on-a-historical-data-farm-that-reported-broken) |
| any | historical data | inactive after broken | any | farm OK | the farm takes the notice's status; no longer inactive after broken | ASSUMED: [2107 on a historical-data farm that reported broken](block-issues.md#2107-on-a-historical-data-farm-that-reported-broken) |
| any | historical data | inactive after broken | any | farm inactive | nothing changes | ASSUMED: [2107 on a historical-data farm that reported broken](block-issues.md#2107-on-a-historical-data-farm-that-reported-broken) |

## First connect while TWS restarts

[`ClientBuilder::connect_retry_for`](https://docs.rs/ibapi/latest/ibapi/client/struct.ClientBuilder.html#method.connect_retry_for)
(and the [blocking builder's](https://docs.rs/ibapi/latest/ibapi/client/blocking/struct.ClientBuilder.html#method.connect_retry_for))
retries the first connect while TWS turns it away as a restarting TWS did: a refused port, then a
reset handshake after notice 10141 ("Paper trading disclaimer must first be accepted for API
connection."), with no disclaimer dialog shown. A caller gets a connected client, or the error
that ended the retry. This is a policy rather than a machine: after each failed attempt,
`ConnectRetry::delay` in `src/connection/common.rs` gives the wait before the next attempt, or the
error to fail with. Waits follow the reconnect's backoff (1, 2, 3, 5 s ... up to 30 s), the last
cut so the last attempt starts as the budget ends; each attempt runs to its own limits, and both
clients return the same error.

Only a paper account sends 10141. Any failure of an attempt that delivered it is retried, whatever
the close looks like. After a weekend restart, a paper TWS waited at its disclaimer dialog and sent
10141 on every attempt for at least 19 minutes, so a `connect_retry_for(90 s)` client spent its
whole budget. When the budget ends after any attempt delivered a 10141, the error is that notice,
not the reset or end of file after it. A client cannot tell this form from the one that clears
within 15 s. A live account never sends 10141, so there only a refused port and a reset are
retried.

Unlike the machines above, this table does not cover every input: its rows are samples of the
policy (each kind of error, and the budget's edges), and a test runs each row through `delay`
(table in `common_tests.rs`). The retry loops are tested on a fake clock (blocking) and a paused
clock (async).

| Attempt failed with | Notice 10141 | Seconds since the first attempt (budget 10 s) | Then | Evidence |
| --- | --- | --- | --- | --- |
| port refused (also TWS not running, or its API disabled) | none | 0 | wait 1 s, try again | [TWS restart and reconnect](wire-facts/protocol.md#tws-restart-and-reconnect)<br>[A paper TWS waiting at its disclaimer after a restart](wire-facts/protocol.md#a-paper-tws-waiting-at-its-disclaimer-after-a-restart)<br>ASSUMED: [connect to TWS with its API disabled, and from a host it does not trust, and record each error](block-issues.md#connect-to-tws-with-its-api-disabled-and-from-a-host-it-does-not-trust-and-record-each-error) |
| reset in the handshake | none | 0 | wait 1 s, try again | [TWS restart and reconnect](wire-facts/protocol.md#tws-restart-and-reconnect)<br>ASSUMED: [start a client with connect_retry_for while TWS restarts, and record each attempt's error](block-issues.md#start-a-client-with-connect_retry_for-while-tws-restarts-and-record-each-attempts-error) |
| the reset met on a write | none | 0 | wait 1 s, try again | ASSUMED: [start a client with connect_retry_for while TWS restarts, and record each attempt's error](block-issues.md#start-a-client-with-connect_retry_for-while-tws-restarts-and-record-each-attempts-error) |
| a broken socket (the async socket after a write the reset cut off) | none | 0 | wait 1 s, try again | ASSUMED: [start a client with connect_retry_for while TWS restarts, and record each attempt's error](block-issues.md#start-a-client-with-connect_retry_for-while-tws-restarts-and-record-each-attempts-error) |
| reset in the handshake | this attempt | 0 | wait 1 s, try again | [A paper TWS waiting at its disclaimer after a restart](wire-facts/protocol.md#a-paper-tws-waiting-at-its-disclaimer-after-a-restart) |
| end of file | this attempt | 0 | wait 1 s, try again | [TWS restart and reconnect](wire-facts/protocol.md#tws-restart-and-reconnect)<br>ASSUMED: [start a client with connect_retry_for while TWS restarts, and record each attempt's error](block-issues.md#start-a-client-with-connect_retry_for-while-tws-restarts-and-record-each-attempts-error) |
| handshake closed | this attempt | 0 | wait 1 s, try again | [TWS restart and reconnect](wire-facts/protocol.md#tws-restart-and-reconnect)<br>ASSUMED: [start a client with connect_retry_for while TWS restarts, and record each attempt's error](block-issues.md#start-a-client-with-connect_retry_for-while-tws-restarts-and-record-each-attempts-error) |
| handshake closed | none | 0 | fail with the error | ASSUMED: [connect to TWS with its API disabled, and from a host it does not trust, and record each error](block-issues.md#connect-to-tws-with-its-api-disabled-and-from-a-host-it-does-not-trust-and-record-each-error) |
| end of file after the handshake ack | none | 0 | fail with the error | ASSUMED: [start a client with connect_retry_for while TWS restarts, and record each attempt's error](block-issues.md#start-a-client-with-connect_retry_for-while-tws-restarts-and-record-each-attempts-error) |
| connection aborted | none | 0 | fail with the error | ASSUMED: [start a client with connect_retry_for while TWS restarts, and record each attempt's error](block-issues.md#start-a-client-with-connect_retry_for-while-tws-restarts-and-record-each-attempts-error) |
| client id in use (326) | none | 0 | fail with the error | [Duplicate client id (326)](wire-facts/protocol.md#duplicate-client-id-326) |
| client id in use (326) | an earlier attempt | 0 | fail with the error | [Duplicate client id (326)](wire-facts/protocol.md#duplicate-client-id-326)<br>LIBRARY: an error not retried is this attempt's, whatever came before |
| bad address | none | 0 | fail with the error | LIBRARY: waiting does not fix it |
| no startup reply in time | none | 0 | fail with the error | ASSUMED: [start a client with connect_retry_for while TWS restarts, and record each attempt's error](block-issues.md#start-a-client-with-connect_retry_for-while-tws-restarts-and-record-each-attempts-error) |
| port refused, wait ends at the budget | none | 9 | wait 1 s, try again | LIBRARY: the budget bounds when attempts start |
| port refused, last wait cut to the budget | none | 9.5 | wait 0.5 s, try again | [A paper TWS waiting at its disclaimer after a restart](wire-facts/protocol.md#a-paper-tws-waiting-at-its-disclaimer-after-a-restart)<br>LIBRARY: the last attempt starts as the budget ends, and runs to its own limits |
| port refused, no budget left | none | 10 | fail with the error | LIBRARY: the budget is spent; the error is the last attempt's |
| end of file, no budget left | this attempt | 10 | fail with notice 10141 | LIBRARY: a reset or end of file after notice 10141 says less than the notice<br>ASSUMED: [start a client with connect_retry_for while TWS restarts, and record each attempt's error](block-issues.md#start-a-client-with-connect_retry_for-while-tws-restarts-and-record-each-attempts-error) |
| reset in the handshake, no budget left | this attempt | 10 | fail with notice 10141 | [A paper TWS waiting at its disclaimer after a restart](wire-facts/protocol.md#a-paper-tws-waiting-at-its-disclaimer-after-a-restart)<br>LIBRARY: a reset or end of file after notice 10141 says less than the notice |
| port refused, no budget left | an earlier attempt | 10 | fail with notice 10141 | LIBRARY: a reset or end of file after notice 10141 says less than the notice |

## Cancel replies

[`Notice::cancel_reply()`](https://docs.rs/ibapi/latest/ibapi/struct.Notice.html#method.cancel_reply)
returns a [`CancelReply`](https://docs.rs/ibapi/latest/ibapi/enum.CancelReply.html) for a notice
that answers a cancel: what that one notice says about the order. The codes say less than they
seem. A 161 follows a cancel that ended the order as well as one that changed nothing, and a 10148
names the order's state only in its text. What became of the order can need the order's status
updates too: a Cancelled status ends it, a 161 alone is inconclusive, and a reply to one cancel can
reach another cancel's subscription. On IB Gateway, read the order lists before treating a 10147
as an order never created.

This is a classifier, not a machine, so the table has no states: each row is a notice's code and
text, and the reply `cancel_reply` returns for it (table in `notice_tests.rs`). The rows are
samples, the texts TWS sent and the edge cases of the 10148 text, not every input. A test runs
each row through `cancel_reply`, and a row marked as TWS sent it must have its text recorded under
a cited wire fact.

| Code | Text | As TWS sent it | Reply | Evidence |
| --- | --- | --- | --- | --- |
| 202 | Order Canceled - reason:Order was discarded. | yes | `Cancelled { discarded: true }` | [Held orders: listings, cancel sequence, other clients, release](wire-facts/orders.md#held-orders-listings-cancel-sequence-other-clients-release)<br>[`transmit` absent means held](wire-facts/orders.md#transmit-absent-means-held)<br>[Orders TWS discards (461 and 10311)](wire-facts/orders.md#orders-tws-discards-461-and-10311) |
| 202 | Order Canceled - reason: | yes | `Cancelled { discarded: false }` | [161 after a discard, and a cancel while one is in flight](wire-facts/orders.md#161-after-a-discard-and-a-cancel-while-one-is-in-flight) |
| 10147 | OrderId 52 that needs to be cancelled is not found. | yes | `NotFound` | [Cancel refusals](wire-facts/orders.md#cancel-refusals)<br>[Orders TWS names in 1104](wire-facts/orders.md#orders-tws-names-in-1104)<br>ASSUMED: [cancel from a new connection an order filled on an earlier one (TWS and Gateway), and on Gateway one cancelled on an earlier one](block-issues.md#cancel-from-a-new-connection-an-order-filled-on-an-earlier-one-tws-and-gateway-and-on-gateway-one-cancelled-on-an-earlier-one) |
| 10147 | OrderId 3 that needs to be cancelled is not found. | yes | `NotFound` | [Held orders: listings, cancel sequence, other clients, release](wire-facts/orders.md#held-orders-listings-cancel-sequence-other-clients-release) |
| 10148 | OrderId 1 that needs to be cancelled cannot be cancelled, state: Filled. | yes | `InState { state: Some(Filled) }` | [Cancel refusals](wire-facts/orders.md#cancel-refusals) |
| 10148 | OrderId 1 that needs to be cancelled cannot be cancelled, state: Cancelled. | yes | `InState { state: Some(Cancelled) }` | [Held orders: listings, cancel sequence, other clients, release](wire-facts/orders.md#held-orders-listings-cancel-sequence-other-clients-release)<br>[Cancel from a new connection of an order finished on an earlier one](wire-facts/orders.md#cancel-from-a-new-connection-of-an-order-finished-on-an-earlier-one) |
| 10148 | OrderId 5 that needs to be cancelled cannot be cancelled, state: PendingCancel. | yes | `InState { state: Some(PendingCancel) }` | [161 after a discard, and a cancel while one is in flight](wire-facts/orders.md#161-after-a-discard-and-a-cancel-while-one-is-in-flight)<br>[`ext_operator` and `manual_order_indicator` on orders and cancels](wire-facts/orders.md#ext_operator-and-manual_order_indicator-on-orders-and-cancels) |
| 161 | Cancel attempted when order is not in a cancellable state.  Order permId =1567012359 | yes | `Inconclusive` | [Held orders: listings, cancel sequence, other clients, release](wire-facts/orders.md#held-orders-listings-cancel-sequence-other-clients-release)<br>[161 after a discard, and a cancel while one is in flight](wire-facts/orders.md#161-after-a-discard-and-a-cancel-while-one-is-in-flight)<br>[`ext_operator` and `manual_order_indicator` on orders and cancels](wire-facts/orders.md#ext_operator-and-manual_order_indicator-on-orders-and-cancels) |
| 10363 | Non-ASCII symbol in field CancelOrderRequest.orderCancel.extOperator | no | `Refused` | [`ext_operator` and `manual_order_indicator` on orders and cancels](wire-facts/orders.md#ext_operator-and-manual_order_indicator-on-orders-and-cancels) |
| 10363 | Non-ASCII symbol in field PlaceOrderRequest.order.extOperator | yes | none: not a cancel reply | [`ext_operator` and `manual_order_indicator` on orders and cancels](wire-facts/orders.md#ext_operator-and-manual_order_indicator-on-orders-and-cancels) |
| 10242 | Fractional-sized order cannot be modified via API. | no | none: not a cancel reply | [Refused modifies leave the order working](wire-facts/orders.md#refused-modifies-leave-the-order-working) |
| 10148 | OrderId 1 that needs to be cancelled cannot be cancelled, state: Filled. Order permId =1 | no | `InState { state: Some(Filled) }` | LIBRARY: the state is the word after "state:" |
| 10148 | OrderId 1 that needs to be cancelled cannot be cancelled, state: Frozen. | no | `InState { state: Some(Unknown("Frozen")) }` | LIBRARY: a state the crate does not know is kept as Unknown |
| 10148 | Order 1 cannot be cancelled. | no | `InState { state: None }` | LIBRARY: a text with no state |

## Order frames

[`orders::order_meaning`](https://docs.rs/ibapi/latest/ibapi/orders/fn.order_meaning.html) says
what a frame TWS sent about an order means, as an
[`OrderMeaning`](https://docs.rs/ibapi/latest/ibapi/orders/enum.OrderMeaning.html). A frame is a
notice, an `OrderStatus`, or a row of an open-orders or completed-orders reply. A frame's code or
status often does not settle the order: a 201 rejects a new order and also refuses a change to a
working one, a 161 follows a cancel that ended the order as well as one that changed nothing, and
an `Inactive` status is a rejection, a hold for a locate, or neither yet known. The caller passes an
[`OrderContext`](https://docs.rs/ibapi/latest/ibapi/orders/struct.OrderContext.html): the last
status TWS sent for the order, and the request of its own that is still open. For a cancel code
the function calls [`Notice::cancel_reply`](#cancel-replies) and adds the meanings that need the
context.

This is a classifier, not a machine: it has no state, and the tables have no next state. A row
claims a definite meaning only for what a recording shows. It covers the product of its columns,
and the evidence says which combinations the recordings show. Every other combination of a listed
code or status is `Unsettled`: the caller reads the order lists, which costs one look-up, where a
wrong definite meaning treats a live order as dead or a dead one as live. A caller that already
holds a terminal meaning keeps it: an `Unsettled` frame after `Filled`, `Cancelled`, or `Rejected`
does not reopen the order, and neither does an `Inactive` status that follows a 201. A definite meaning for a combination no recording shows is its own row,
marked `ASSUMED` with a probe. A test runs every listed code and status, and a sample of other
codes, against every last status and every pending request, and fails when a combination meets no
row or more than one, or when the function returns another meaning than the row (tables in
`meaning_tests.rs`). An example of each row is tested, and tests walk sequences of frames for a
plain fill, a rejection, a warning before the first status, a refused new order, a cancel, a
discarded held order, a refused and an accepted modify, a modify replaced by a cancel, a
reconnecting caller, and an exercise. They keep the context with a caller that follows the rules
below; one of them, a 201 before the `Inactive` status, walks an order of arrival no recording
shows. A row that rests on no recording and cannot be forced, the 201 for a working order with
nothing pending and the 135, logs `spec gap: order frames` when it meets a frame, so a log shows
the next recording.

**Pending request**: an order has one pending slot, and a request the caller sends replaces the open
one. A notice refuses a request when `order_meaning` answers it with `ModifyRefused` or
`CancelRefused`. A request is open from the moment the caller sends it.

- `Place` (a new order, or an exercise): until the first status for the order, or the first notice
  for it, arrives. A status that follows a notice finds nothing pending.
- `Modify`: until a notice refuses it, a `Cancelled`, `ApiCancelled` or `Inactive` status arrives,
  the first notice after a `Filled` status arrives, or the caller sends another request. An accepted
  modify draws no positive answer, and a status that echoes it proves nothing: TWS refused modifies
  with a 201 after echoing statuses
  ([Refused modifies leave the order working](wire-facts/orders.md#refused-modifies-leave-the-order-working)),
  and after `Filled` ([Modifying an order](wire-facts/orders.md#modifying-an-order)). A caller can
  end `Modify` after a bounded wait of its choosing: a late refusal then reads `Unsettled`. The probe
  on the delay between a modify's echoed status and its refusal will size that wait. A status or row that a pending modify
  cannot change gets its meaning with `Modify` pending too, and each such row without a recording is
  marked `ASSUMED`.
- `Cancel`: until a `Filled`, `Cancelled` or `ApiCancelled` status arrives, a notice refuses it, or the
  caller sends another request. A 202 or a 161 that follows the terminal status finds nothing pending.

In the Last status column, working means `PendingSubmit`, `PreSubmitted`, or `Submitted`.

**Not an input**: TWS's link to IB. No recorded row changes with it. Three rows were recorded
with the link lost and read the same: a held order's discard, a 10147 for an order placed after
the 1100, and `ApiCancelled` for an order cancelled before creation
([Orders during an internet outage](wire-facts/orders.md#orders-during-an-internet-outage)).

**Silence**: TWS sends no frame for these orders, and the function reads no absence.

- A held order (`transmit` false) sends nothing and is in no order list. Its cancel draws
  `Cancelled`, a 202 with a discard, and a 161
  ([Held orders](wire-facts/orders.md#held-orders-listings-cancel-sequence-other-clients-release)).
  What a missing row means depends on when the caller read the lists, so the caller decides.
- An order a 1104 names was never created when it was placed before the 1100, and was rejected with
  200 or created at the restore when placed after it
  ([Orders TWS names in 1104](wire-facts/orders.md#orders-tws-names-in-1104)). Pass the 1104 only
  for an order it names: the notice carries the ids in its text and nowhere else.
- A 355 or a 10242 arrives under request id 0 and names no order. Pass it to an order only when the
  caller has exactly one request pending across all its orders and that request is a `Modify`;
  otherwise it cannot be attributed, and the caller reads the order lists. A modify can stay pending
  for hours after TWS accepted it, so a 355 for a newly placed order would otherwise read as a
  refusal of the old modify.

**Texts**: three rows read the English text of a notice (the 202 reason, the 10148 state, and the
`Warning:` line of a 399), and the 10363 row reads the name of the request. A text that nearly
matches, such as `state:PendingCancel` with no space, is a combination no recording shows, and is
`Unsettled`. The 202 row reads the discard as `Notice::cancel_reply` does, in any case. A 161 after
a `Cancelled` status gives `discarded: true`: every recorded 161 after a `Cancelled` status followed
a 202 that named a discard. The 10363 recording is from IB Gateway, and the 321 row rests on a
Gateway recording too. A TWS set to another language is not probed.

### Notices

| Row | Notice | Text | Last status | Pending | Meaning | Evidence |
| --- | --- | --- | --- | --- | --- | --- |
| 1104 before any status | 1104 | any | none | none, `Place` | `AwaitingCreation` | [Orders TWS names in 1104](wire-facts/orders.md#orders-tws-names-in-1104) |
| 1104 after ApiPending | 1104 | any | `ApiPending` | none | `AwaitingCreation` | [Orders TWS names in 1104](wire-facts/orders.md#orders-tws-names-in-1104) |
| 200 before creation | 200 | any | none | none, `Place` | `Rejected { created: false }` | [Modify and directed routing refusals](wire-facts/orders.md#modify-and-directed-routing-refusals)<br>[Orders during an internet outage](wire-facts/orders.md#orders-during-an-internet-outage)<br>[Orders TWS names in 1104](wire-facts/orders.md#orders-tws-names-in-1104) |
| refused at entry | 110, 10244, 10317 | any | none | `Place` | `Rejected { created: false }` | [Order rejections outside the 200-399 band](wire-facts/orders.md#order-rejections-outside-the-200-399-band) |
| duplicate id on a new order | 103 | any | none | `Place` | `Rejected { created: false }` | [Order rejections outside the 200-399 band](wire-facts/orders.md#order-rejections-outside-the-200-399-band) |
| duplicate id on a change | 103 | any | none | `Modify` | `ModifyRefused { finished: false }` | [Modifying an order](wire-facts/orders.md#modifying-an-order) |
| discarded at entry | 461, 10311 | any | none | `Place` | `Rejected { created: true }` | [Orders TWS discards (461 and 10311)](wire-facts/orders.md#orders-tws-discards-461-and-10311) |
| 201 after Inactive | 201 | any | `Inactive` | none | `Rejected { created: true }` | [Order rejected with 201: events and listings](wire-facts/orders.md#order-rejected-with-201-events-and-listings)<br>[OCA groups](wire-facts/orders.md#oca-groups) |
| 201 or 321 on a change to a working order | 201, 321 | any | working | `Modify` | `ModifyRefused { finished: false }` | [Refused modifies leave the order working](wire-facts/orders.md#refused-modifies-leave-the-order-working) |
| 201 after Filled | 201 | any | `Filled` | `Modify` | `ModifyRefused { finished: true }` | [Modifying an order](wire-facts/orders.md#modifying-an-order) |
| 201 on a working order with nothing pending | 201 | any | working | none | `Unsettled` | ASSUMED: [A 201 for a working order with no request of the caller pending](block-issues.md#a-201-for-a-working-order-with-no-request-of-the-caller-pending) |
| 201 before any status | 201 | any | none | `Place` | `Rejected { created: true }` | ASSUMED: [A 201 that arrives before any status for the order](block-issues.md#a-201-that-arrives-before-any-status-for-the-order) |
| 321 on a new order (IB Gateway) | 321 | any | none | `Place` | `Rejected { created: false }` | [`adjusted_order_type` and `delta_neutral_order_type` echo](wire-facts/orders.md#adjusted_order_type-and-delta_neutral_order_type-echo) |
| 104 on a change | 104 | any | `Filled`, `Cancelled`, `Inactive` | `Modify` | `ModifyRefused { finished: true }` | [Modifying an order](wire-facts/orders.md#modifying-an-order)<br>[Refused modifies leave the order working](wire-facts/orders.md#refused-modifies-leave-the-order-working) |
| change refused, order working | 105, 329, 434, 10067, 10241 | any | working | `Modify` | `ModifyRefused { finished: false }` | [Modifying an order](wire-facts/orders.md#modifying-an-order)<br>[Refused modifies leave the order working](wire-facts/orders.md#refused-modifies-leave-the-order-working) |
| change refused under request id 0 | 355, 10242 | any | working | `Modify` | `ModifyRefused { finished: false }` | [Modifying an order](wire-facts/orders.md#modifying-an-order)<br>[Refused modifies leave the order working](wire-facts/orders.md#refused-modifies-leave-the-order-working) |
| 202 with a discard | 202 | the reason contains `discarded`, in any case | `Cancelled` | none | `Cancelled { discarded: true }` | [Held orders: listings, cancel sequence, other clients, release](wire-facts/orders.md#held-orders-listings-cancel-sequence-other-clients-release)<br>[Orders TWS discards (461 and 10311)](wire-facts/orders.md#orders-tws-discards-461-and-10311) |
| 202 with an empty reason | 202 | the reason is empty | `Cancelled` | none | `Cancelled { discarded: false }` | [Cancel replies, and a cancel that races a fill](wire-facts/orders.md#cancel-replies-and-a-cancel-that-races-a-fill)<br>[161 after a discard, and a cancel while one is in flight](wire-facts/orders.md#161-after-a-discard-and-a-cancel-while-one-is-in-flight) |
| 10147 for an order TWS never created | 10147 | any | none, `ApiPending` | `Cancel` | `CancelRefused(NotFound)` | [Cancel refusals](wire-facts/orders.md#cancel-refusals)<br>[Orders TWS names in 1104](wire-facts/orders.md#orders-tws-names-in-1104)<br>[Held orders: listings, cancel sequence, other clients, release](wire-facts/orders.md#held-orders-listings-cancel-sequence-other-clients-release) |
| 10147 after a status | 10147 | any | working, `PendingCancel`, `Filled`, `Cancelled`, `Inactive`, `ApiCancelled` or unknown | `Cancel` | `CancelRefused(NotFound)` | [Non-US orders outside and during the trading session](wire-facts/orders.md#non-us-orders-outside-and-during-the-trading-session)<br>ASSUMED: [Cancel from a new connection an order filled on an earlier one (TWS and Gateway), and on Gateway one cancelled on an earlier one](block-issues.md#cancel-from-a-new-connection-an-order-filled-on-an-earlier-one-tws-and-gateway-and-on-gateway-one-cancelled-on-an-earlier-one) |
| 10148 for a cancel in flight | 10148 | the state is `PendingCancel` | working, `PendingCancel` | `Cancel` | `CancelInFlight` | [161 after a discard, and a cancel while one is in flight](wire-facts/orders.md#161-after-a-discard-and-a-cancel-while-one-is-in-flight) |
| 10148 for a filled order | 10148 | the state is `Filled` | `Filled` | `Cancel` | `CancelRefused(InState { state: Some(Filled) })` | [Cancel refusals](wire-facts/orders.md#cancel-refusals) |
| 10148 for a cancelled order | 10148 | the state is `Cancelled` | none, `Cancelled` | `Cancel` | `CancelRefused(InState { state: Some(Cancelled) })` | [Held orders: listings, cancel sequence, other clients, release](wire-facts/orders.md#held-orders-listings-cancel-sequence-other-clients-release)<br>[Cancel from a new connection of an order finished on an earlier one](wire-facts/orders.md#cancel-from-a-new-connection-of-an-order-finished-on-an-earlier-one) |
| 10148 with an unknown or missing state | 10148 | the text names no state, or one that is not an order status | any | `Cancel` | `CancelRefused(InState { state })`, the state the text names | LIBRARY: a state the crate does not know is kept as Unknown, and a text with no state names none |
| 161 after Cancelled | 161 | any | `Cancelled` | none | `Cancelled { discarded: true }` | [Held orders: listings, cancel sequence, other clients, release](wire-facts/orders.md#held-orders-listings-cancel-sequence-other-clients-release)<br>[Orders TWS discards (461 and 10311)](wire-facts/orders.md#orders-tws-discards-461-and-10311) |
| 10363 about a cancel (IB Gateway, text paraphrased) | 10363 | the text names `CancelOrderRequest` | working | `Cancel` | `CancelRefused(Refused)` | [`ext_operator` and `manual_order_indicator` on orders and cancels](wire-facts/orders.md#ext_operator-and-manual_order_indicator-on-orders-and-cancels) |
| 399 with a Warning line | 399 | a line starts with `Warning:` | none | `Place` | `Advisory` | [Non-US orders outside and during the trading session](wire-facts/orders.md#non-us-orders-outside-and-during-the-trading-session) |
| 399 otherwise | 399 | no line starts with `Warning:` | any | any | `Unsettled` | [Cash quantity](wire-facts/orders.md#cash-quantity) |
| 10349 on an exercise_options request | 10349 | any | none | `Place` | `Advisory` | [`exercise_options` replies](wire-facts/orders.md#exercise_options-replies) |
| 2109 | 2109 | any | any | any | `Advisory` | ASSUMED: [A 2109 for an order that outside_rth does not suit](block-issues.md#a-2109-for-an-order-that-outside_rth-does-not-suit) |
| 404 | 404 | any | none, `ApiPending`, working | any | `Working { hold: Some(Locate) }` | ASSUMED: [A 404 and a locate hold on the short sale of a hard-to-borrow stock](block-issues.md#a-404-and-a-locate-hold-on-the-short-sale-of-a-hard-to-borrow-stock) |
| 135 | 135 | any | any | any | `Unsettled` | ASSUMED: [A 135 for an order id TWS does not know](block-issues.md#a-135-for-an-order-id-tws-does-not-know) |
| a listed code in another context | a code of a row above | any | any | any | `Unsettled` | LIBRARY: no recording shows this combination, so it settles nothing; read the order lists |
| another code of the order or error categories | another code, category OrderRejection, OrderChangeRejection, Error | any | any | any | `Unsettled` | LIBRARY: a code no row lists proves nothing about an order |
| another code of no order category | another code, category Cancellation, Warning, SystemMessage, RequestError, DataAdvisory | any | any | any | none: not about an order | LIBRARY: connectivity, data farm, request and data advisory notices concern no order |

### Statuses

An `OrderStatus` frame carries the status, `why_held`, and `filled`. Recorded `why_held` values are
the empty text (every status on a recorded order that works, a cancelled order, and a short sale off
hours), `trigger` (a simulated trailing order, `PreSubmitted`), and `child` (a bracket child,
`PreSubmitted`); `locate` is IB's documented value and was never recorded. A `why_held` must match
a recorded value whole: `Trigger`, `trigger,locate`, or any other text is `Unsettled`. Nothing
recorded shows a status with `filled` above 0 except the rows that list it. An `Inactive` status
alone is `Inactive`: a recorded rejection is a 201 that accompanies it (4 to 19 ms apart), the
notice rows turn the 201 into a rejection, and a locate hold, which was never recorded, may carry an
empty `why_held`. A cancel the caller did not send is recorded: an OCA group cancels its members,
and TWS cancels the rest of an order sized in cash.

| Row | Status | `why_held` | Filled | Last status | Pending | Meaning | Evidence |
| --- | --- | --- | --- | --- | --- | --- | --- |
| ApiPending | `ApiPending` | empty | nothing | none | `Place` | `AwaitingCreation` | [Orders during an internet outage](wire-facts/orders.md#orders-during-an-internet-outage)<br>[Orders TWS names in 1104](wire-facts/orders.md#orders-tws-names-in-1104) |
| PendingSubmit, first status | `PendingSubmit` | empty | nothing | none | `Place` | `Working { hold: Some(Unacknowledged) }` | [Option orders acknowledged late](wire-facts/orders.md#option-orders-acknowledged-late) |
| PendingSubmit after a change | `PendingSubmit` | empty | any | working | `Modify` | `Working { hold: Some(Unacknowledged) }` | [Modifying an order](wire-facts/orders.md#modifying-an-order) |
| PreSubmitted or Submitted, first status | `PreSubmitted`, `Submitted` | empty | any | none | none, `Place` | `Working { hold: None }` | [Cancel replies, and a cancel that races a fill](wire-facts/orders.md#cancel-replies-and-a-cancel-that-races-a-fill)<br>[Non-US orders outside and during the trading session](wire-facts/orders.md#non-us-orders-outside-and-during-the-trading-session)<br>[`why_held` values](wire-facts/orders.md#why_held-values)<br>[Cash quantity](wire-facts/orders.md#cash-quantity) |
| PreSubmitted or Submitted after a status | `PreSubmitted`, `Submitted` | empty | any | working | none, `Modify` | `Working { hold: None }` | [Non-US orders outside and during the trading session](wire-facts/orders.md#non-us-orders-outside-and-during-the-trading-session)<br>[Modifying an order](wire-facts/orders.md#modifying-an-order)<br>[Refused modifies leave the order working](wire-facts/orders.md#refused-modifies-leave-the-order-working)<br>[Cash quantity](wire-facts/orders.md#cash-quantity) |
| PreSubmitted or Submitted after ApiPending | `PreSubmitted`, `Submitted` | empty | nothing | `ApiPending` | none | `Working { hold: None }` | [Orders TWS names in 1104](wire-facts/orders.md#orders-tws-names-in-1104)<br>ASSUMED: [A status after ApiPending for an order created at the restore of an outage](block-issues.md#a-status-after-apipending-for-an-order-created-at-the-restore-of-an-outage) |
| PreSubmitted, trigger, first status | `PreSubmitted` | `trigger` | nothing | none | none, `Place` | `Working { hold: Some(Trigger) }` | [`why_held` values](wire-facts/orders.md#why_held-values) |
| PreSubmitted, trigger, after a status | `PreSubmitted` | `trigger` | nothing | working | none | `Working { hold: Some(Trigger) }` | [`why_held` values](wire-facts/orders.md#why_held-values) |
| PreSubmitted, trigger, change pending | `PreSubmitted` | `trigger` | nothing | working | `Modify` | `Working { hold: Some(Trigger) }` | ASSUMED: [Statuses and listed rows of an order with an accepted modify](block-issues.md#statuses-and-listed-rows-of-an-order-with-an-accepted-modify) |
| PreSubmitted, child | `PreSubmitted` | `child` | nothing | none | `Place` | `Working { hold: Some(Child) }` | [Bracket child quantity follows the parent](wire-facts/orders.md#bracket-child-quantity-follows-the-parent) |
| PendingCancel after a status | `PendingCancel` | empty | any | working | none, `Cancel` | `CancelInFlight` | [Cancel replies, and a cancel that races a fill](wire-facts/orders.md#cancel-replies-and-a-cancel-that-races-a-fill)<br>[Option orders acknowledged late](wire-facts/orders.md#option-orders-acknowledged-late)<br>[Cash quantity](wire-facts/orders.md#cash-quantity)<br>[OCA groups](wire-facts/orders.md#oca-groups) |
| PendingCancel after a status, change pending | `PendingCancel` | empty | any | working | `Modify` | `CancelInFlight` | ASSUMED: [Statuses and listed rows of an order with an accepted modify](block-issues.md#statuses-and-listed-rows-of-an-order-with-an-accepted-modify) |
| PendingCancel, first status | `PendingCancel` | empty | any | none | `Cancel` | `CancelInFlight` | [Cancel replies, and a cancel that races a fill](wire-facts/orders.md#cancel-replies-and-a-cancel-that-races-a-fill) |
| Filled from working | `Filled` | empty | something | working | none, `Modify` | `Filled` | [Modifying an order](wire-facts/orders.md#modifying-an-order)<br>[`exercise_options` replies](wire-facts/orders.md#exercise_options-replies)<br>[Commission report timing and values](wire-facts/orders.md#commission-report-timing-and-values)<br>[Completed order `totalQuantity` is the unfilled quantity](wire-facts/orders.md#completed-order-totalquantity-is-the-unfilled-quantity)<br>[Cash quantity](wire-facts/orders.md#cash-quantity) |
| Filled from PendingCancel | `Filled` | empty | something | `PendingCancel` | none, `Cancel` | `Filled` | [Cancel replies, and a cancel that races a fill](wire-facts/orders.md#cancel-replies-and-a-cancel-that-races-a-fill)<br>[Cash quantity](wire-facts/orders.md#cash-quantity) |
| Filled from PendingCancel, change pending | `Filled` | empty | something | `PendingCancel` | `Modify` | `Filled` | ASSUMED: [Statuses and listed rows of an order with an accepted modify](block-issues.md#statuses-and-listed-rows-of-an-order-with-an-accepted-modify) |
| Cancelled from working | `Cancelled` | empty | any | working | `Cancel` | `Cancelled { discarded: false }` | [Cancel replies, and a cancel that races a fill](wire-facts/orders.md#cancel-replies-and-a-cancel-that-races-a-fill)<br>[Modifying an order](wire-facts/orders.md#modifying-an-order) |
| Cancelled from PendingCancel | `Cancelled` | empty | any | `PendingCancel` | none, `Cancel` | `Cancelled { discarded: false }` | [Option orders acknowledged late](wire-facts/orders.md#option-orders-acknowledged-late)<br>[OCA groups](wire-facts/orders.md#oca-groups) |
| Cancelled from PendingCancel, change pending | `Cancelled` | empty | any | `PendingCancel` | `Modify` | `Cancelled { discarded: false }` | ASSUMED: [Statuses and listed rows of an order with an accepted modify](block-issues.md#statuses-and-listed-rows-of-an-order-with-an-accepted-modify) |
| ApiCancelled | `ApiCancelled` | empty | nothing | none, `ApiPending` | `Cancel` | `Cancelled { discarded: false }` | [Orders during an internet outage](wire-facts/orders.md#orders-during-an-internet-outage)<br>[Modifying an order](wire-facts/orders.md#modifying-an-order) |
| Inactive, first status | `Inactive` | empty | nothing | none | none, `Place` | `Inactive` | [Order rejected with 201: events and listings](wire-facts/orders.md#order-rejected-with-201-events-and-listings)<br>[OCA groups](wire-facts/orders.md#oca-groups)<br>[`exercise_options` replies](wire-facts/orders.md#exercise_options-replies) |
| Inactive after a status | `Inactive` | empty | nothing | working | none | `Inactive` | [Order rejected with 201: events and listings](wire-facts/orders.md#order-rejected-with-201-events-and-listings) |
| Inactive, locate | `Inactive` | `locate` | nothing | none, `ApiPending`, working | any | `Working { hold: Some(Locate) }` | ASSUMED: [A 404 and a locate hold on the short sale of a hard-to-borrow stock](block-issues.md#a-404-and-a-locate-hold-on-the-short-sale-of-a-hard-to-borrow-stock) |
| Inactive after a refused modify | `Inactive` | empty | any | working | `Modify` | `Unsettled` | ASSUMED: [An Inactive status after a refused modify of a working order](block-issues.md#an-inactive-status-after-a-refused-modify-of-a-working-order) |
| a status the crate does not model | `Unknown` | any | any | any | any | `Unmodeled` | LIBRARY: a status string this version of the crate does not model |
| another combination | any | any | any | any | any | `Unsettled` | LIBRARY: no recording shows this combination, so it settles nothing; read the order lists |

### Listed rows

A row of an open-orders or completed-orders reply carries the status, the quantity filled, and, on a
completed row, `completed_status` text. It carries no `why_held`.

- **Open rows**: TWS follows each open row with the order's `OrderStatus`, in the same reply and when it
  lists the open orders at connect ([Overlapping open-order requests](wire-facts/orders.md#overlapping-open-order-requests),
  [`auto_open_orders` draws no reply](wire-facts/orders.md#auto_open_orders-draws-no-reply): a
  `reqAllOpenOrders` reply drew an order, its status and an end marker, and at connect TWS sent the
  resting order, its status and an `OpenOrderEnd`), and the status carries the `why_held`. Pass that status to `order_meaning` too. A caller that reconnects
  has no last status, and the status that follows the row meets the first-status rows of the status
  table. An open row alone, with no status known, says the order is listed and not whether it is
  held, so it is `Unsettled`. In the Its `why_held` column, the `why_held` of the last status.
- **Completed rows**: a completed row is final, so the rows ignore the last status and the pending
  request, and a completed row no row reads is `Finished`, never `Unsettled`. A completed row cancelled
  by the trader or by the system, or rejected by the system, is read from its `completed_status`. The
  rejection text is recorded on this project's paper TWS for every order a 201 rejected, 21 of them
  in a crypto run ([Crypto orders on PAXOS](wire-facts/orders.md#crypto-orders-on-paxos-time-in-force-and-cash-quantity)).
- **Open `Inactive` row**: the 201 recording lists the order in one poll that the recording says may
  have shown frames pushed to the client rather than rows of a reply.

| Row | Listing | Status | `completed_status` | Filled | Last status | Its `why_held` | Pending | Meaning | Evidence |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| open: PendingSubmit | open | `PendingSubmit` | n/a | nothing | none | empty, or no last status | `Place` | `Working { hold: Some(Unacknowledged) }` | [Option orders acknowledged late](wire-facts/orders.md#option-orders-acknowledged-late) |
| open: working, not held | open | `PreSubmitted`, `Submitted` | n/a | nothing | working | empty | none | `Working { hold: None }` | [`open_orders` excludes finished orders](wire-facts/orders.md#open_orders-excludes-finished-orders) |
| open: working, not held, change pending | open | `PreSubmitted`, `Submitted` | n/a | nothing | working | empty | `Modify` | `Working { hold: None }` | ASSUMED: [Statuses and listed rows of an order with an accepted modify](block-issues.md#statuses-and-listed-rows-of-an-order-with-an-accepted-modify) |
| open: PreSubmitted, trigger | open | `PreSubmitted` | n/a | nothing | working | `trigger` | none | `Working { hold: Some(Trigger) }` | [Refused modifies leave the order working](wire-facts/orders.md#refused-modifies-leave-the-order-working)<br>[`why_held` values](wire-facts/orders.md#why_held-values) |
| open: PreSubmitted, trigger, change pending | open | `PreSubmitted` | n/a | nothing | working | `trigger` | `Modify` | `Working { hold: Some(Trigger) }` | ASSUMED: [Statuses and listed rows of an order with an accepted modify](block-issues.md#statuses-and-listed-rows-of-an-order-with-an-accepted-modify) |
| open: PendingCancel | open | `PendingCancel` | n/a | nothing | none, working | empty, or no last status | `Cancel` | `CancelInFlight` | [Weekend cancel of a PreSubmitted ES order wedges in PendingCancel](wire-facts/orders.md#weekend-cancel-of-a-presubmitted-es-order-wedges-in-pendingcancel)<br>[Non-US orders outside and during the trading session](wire-facts/orders.md#non-us-orders-outside-and-during-the-trading-session) |
| open: PendingCancel, change pending | open | `PendingCancel` | n/a | nothing | none, working | empty, or no last status | `Modify` | `CancelInFlight` | ASSUMED: [Statuses and listed rows of an order with an accepted modify](block-issues.md#statuses-and-listed-rows-of-an-order-with-an-accepted-modify) |
| open: Inactive (the recording may show pushed frames) | open | `Inactive` | n/a | nothing | `Inactive` | empty | none | `Inactive` | [Order rejected with 201: events and listings](wire-facts/orders.md#order-rejected-with-201-events-and-listings) |
| open: Inactive, locate | open | `Inactive` | n/a | nothing | `Inactive` | `locate` | any | `Working { hold: Some(Locate) }` | ASSUMED: [A 404 and a locate hold on the short sale of a hard-to-borrow stock](block-issues.md#a-404-and-a-locate-hold-on-the-short-sale-of-a-hard-to-borrow-stock) |
| completed: Filled | completed | `Filled` | any | something | any | any | any | `Filled` | [Completed order `totalQuantity` is the unfilled quantity](wire-facts/orders.md#completed-order-totalquantity-is-the-unfilled-quantity) |
| completed: cancelled by the trader or the system | completed | `Cancelled` | `Cancelled by Trader`, starts `Cancelled by System:` | any | any | any | any | `Cancelled { discarded: false }` | [Completed order ids can be `0`](wire-facts/orders.md#completed-order-ids-can-be-0)<br>[`adjusted_order_type` and `delta_neutral_order_type` echo](wire-facts/orders.md#adjusted_order_type-and-delta_neutral_order_type-echo) |
| completed: rejected by the system | completed | `Cancelled` | starts `Rejected by System:` | nothing | any | any | any | `Rejected { created: true }` | [Crypto orders on PAXOS: time in force and cash quantity](wire-facts/orders.md#crypto-orders-on-paxos-time-in-force-and-cash-quantity)<br>[Order rejected with 201: events and listings](wire-facts/orders.md#order-rejected-with-201-events-and-listings) |
| completed: another row | completed | any | any | any | any | any | any | `Finished` | LIBRARY: a completed row is final; no row of the table reads how this one ended |
| open: a status the crate does not model | open | `Unknown` | n/a | any | any | any | any | `Unmodeled` | LIBRARY: a status string this version of the crate does not model |
| another open row | open | any | n/a | any | any | any | any | `Unsettled` | LIBRARY: no recording shows this combination, so it settles nothing; read the order lists |

## Fill matcher

[`FillMatcher`](https://docs.rs/ibapi/latest/ibapi/orders/struct.FillMatcher.html) joins each
execution to its commission report. TWS sends the two as separate messages that share only the
execution id, and a reply to `executions` lists a fill's execution again with its report inside
the reply. The matcher is a set of methods on a struct, not one step function, so its tables
live in `src/orders/fills_table_tests.rs`. Tests run every row through the real matcher.

**Coverage**: the first table covers one execution and its report, every state and every event.
The second covers a combo of the recorded shape (a combo-level execution and two legs of ratio 1,
each with a report) as sequences of arrivals: the recorded order, the other orders and the expiry
points the matcher handles differently, replies, and a revised leg. It does not cover:

- every combination of combo parts, combos of more than two legs, a leg filled by several
  executions, fills of one order interleaved, or a custom `expects_report` rule;
- an expiry that counts from a combo's first part while its other parts are younger: in the
  table every arrival of a sequence happens at one instant;
- a leg or a report that arrives after the expiry handed out its combo, other than the rows
  shown;
- the bounded memory of combos: an evicted announcement, or `memory(0)`, which turns
  announcements off;
- a reply that arrives before the live copies of a combo.

### One execution and its report

The table describes what the matcher does with one execution id, `e1`, when nothing is announced
as a combo. The test applies each event to a matcher in each state and compares the next state
of `e1` and the call's result, as text, with the row. Every pair of state and event is exactly one
row.

**States of `e1`**:

- `unknown`: the matcher holds nothing for `e1`, or its memory dropped it.
- `execution waiting`: the execution is held for its report.
- `report waiting`: the report is held for its execution.
- `handed out, no report`: the matcher returned the execution without a report, from
  `take_expired` or because its rule expects none. It remembers the id, so the first report is
  `Late`.
- `handed out, reported`: the matcher returned the fill with its report. A later report is a
  `Duplicate`.

**Events**: an execution; an execution whose rule expects no report; a report; a pending report;
the expiry (`take_expired` after `max_wait`); a call before the expiry; `put_back`; a reply
(`pair_executions`) that lists the execution, the report, a pending report, or the execution
and a pending report; and eviction, when newer
hand-outs push `e1` out of the bounded memory
([`DEFAULT_MEMORY`](https://docs.rs/ibapi/latest/ibapi/orders/struct.FillMatcher.html#associatedconstant.DEFAULT_MEMORY)
by default).

**Result column**: what the call returns, or the `Unpaired` bucket or reply fill where `e1`
lands. `+fee` marks a fill that carries its own commission report, and `pending reports` is
`Unpaired::pending`.

**Pending report**: a report whose fee is exactly `-1.0`
([`CommissionAndFeesReport::is_pending`](https://docs.rs/ibapi/latest/ibapi/orders/struct.CommissionAndFeesReport.html#method.is_pending)).
NautilusTrader users report that TWS sends one while it has not computed the fee, and the real
report later (nautechsystems/nautilus_trader#4230 and #5618). This project has not recorded one,
so its rows are ASSUMED. The matcher answers a pushed one with `ReportMatch::Pending` and the
report, and returns one in a reply in `Unpaired::pending`. That is the only copy: the matcher
keeps nothing and changes no state. The real report pairs when it comes. If none comes, an
execution pushed earlier waits for the expiry and is handed out without a fee. In a reply, an
unseen execution with only a pending report goes straight to `Unpaired::executions`. A real
rebate of exactly 1.00 has the same fee, so it reads as pending. A caller that treats a fee of
exactly `-1.0` as real can keep the report and attach it when the expiry hands the execution
out, so this limit is a default the caller can override.

| Rule | State | Event | Next state | Result | Example | Evidence |
| --- | --- | --- | --- | --- | --- | --- |
| execution first | unknown | execution | execution waiting | nothing | then execution of `e1` | [Commission report timing and values](wire-facts/orders.md#commission-report-timing-and-values) |
| no report expected | unknown | execution, no report expected | handed out, no report | fill e1 | then execution, no report expected of `e1` | [`exercise_options` replies](wire-facts/orders.md#exercise_options-replies) |
| execution after its report | report waiting | execution<br>execution, no report expected | handed out, reported | fill e1 +fee | report of `e1`; then execution of `e1` | [Combo (BAG) executions and commissions](wire-facts/orders.md#combo-bag-executions-and-commissions)<br>LIBRARY: the matcher pairs a report that arrives before its execution |
| execution repeated | execution waiting<br>handed out, no report<br>handed out, reported | execution<br>execution, no report expected | same | nothing | execution of `e1`; then execution of `e1` | [Executions: request id on replies and live fills](wire-facts/orders.md#executions-request-id-on-replies-and-live-fills)<br>LIBRARY: a repeat of a held or handed-out execution is dropped<br>LIBRARY: the matcher remembers a bounded number of handed-out ids |
| report first | unknown | report | report waiting | Waiting | then report of `e1` | [Combo (BAG) executions and commissions](wire-facts/orders.md#combo-bag-executions-and-commissions)<br>LIBRARY: the matcher pairs a report that arrives before its execution |
| report pairs | execution waiting | report | handed out, reported | Paired: e1 +fee | execution of `e1`; then report of `e1` | [Commission report timing and values](wire-facts/orders.md#commission-report-timing-and-values) |
| report repeated while waiting | report waiting | report | same | Duplicate | report of `e1`; then report of `e1` | LIBRARY: a second report for an execution is a duplicate |
| report after the hand-out | handed out, no report | report | handed out, reported | Late | execution of `e1`; expiry; then report of `e1` | [Executions: request id on replies and live fills](wire-facts/orders.md#executions-request-id-on-replies-and-live-fills) |
| report repeated after the hand-out | handed out, reported | report | same | Duplicate | execution of `e1`; report of `e1`; then report of `e1` | [Executions: request id on replies and live fills](wire-facts/orders.md#executions-request-id-on-replies-and-live-fills)<br>LIBRARY: a second report for an execution is a duplicate |
| before the expiry | unknown<br>execution waiting<br>report waiting<br>handed out, no report<br>handed out, reported | before expiry | same | nothing | execution of `e1`; then before expiry of `e1` | LIBRARY: the expiry takes what has waited at least max_wait |
| expiry, nothing held | unknown<br>handed out, no report<br>handed out, reported | expiry | same | nothing | then expiry of `e1` | LIBRARY: the expiry takes what has waited at least max_wait |
| waiting execution expires | execution waiting | expiry | handed out, no report | unpaired executions: e1 | execution of `e1`; then expiry of `e1` | [Executions: request id on replies and live fills](wire-facts/orders.md#executions-request-id-on-replies-and-live-fills)<br>LIBRARY: the expiry takes what has waited at least max_wait |
| waiting report expires | report waiting | expiry | unknown | unpaired reports: e1 | report of `e1`; then expiry of `e1` | [Combo (BAG) executions and commissions](wire-facts/orders.md#combo-bag-executions-and-commissions)<br>LIBRARY: the expiry takes what has waited at least max_wait |
| put back | handed out, no report | put back | execution waiting | taken back | execution of `e1`; expiry; then put back of `e1` | LIBRARY: put_back takes back only an execution handed out without a report |
| put back refused | unknown<br>execution waiting<br>report waiting<br>handed out, reported | put back | same | given back | execution of `e1`; then put back of `e1` | LIBRARY: put_back takes back only an execution handed out without a report |
| reply lists an unseen execution | unknown | reply lists the execution | handed out, no report | unpaired executions: e1 | then reply lists the execution of `e1` | [Executions: request id on replies and live fills](wire-facts/orders.md#executions-request-id-on-replies-and-live-fills) |
| reply lists the execution of a waiting report | report waiting | reply lists the execution | handed out, reported | fills: e1 +fee | report of `e1`; then reply lists the execution of `e1` | [Executions: request id on replies and live fills](wire-facts/orders.md#executions-request-id-on-replies-and-live-fills)<br>LIBRARY: the matcher pairs a report that arrives before its execution |
| reply repeats an execution | execution waiting<br>handed out, no report<br>handed out, reported | reply lists the execution | same | nothing | execution of `e1`; then reply lists the execution of `e1` | [Executions: request id on replies and live fills](wire-facts/orders.md#executions-request-id-on-replies-and-live-fills)<br>LIBRARY: a repeat of a held or handed-out execution is dropped |
| reply lists a report with no execution | unknown | reply lists the report | same | unpaired reports: e1 | then reply lists the report of `e1` | [Executions: request id on replies and live fills](wire-facts/orders.md#executions-request-id-on-replies-and-live-fills) |
| reply lists the report of a waiting execution | execution waiting | reply lists the report | handed out, reported | fills: e1 +fee | execution of `e1`; then reply lists the report of `e1` | [Executions: request id on replies and live fills](wire-facts/orders.md#executions-request-id-on-replies-and-live-fills)<br>[Commission report timing and values](wire-facts/orders.md#commission-report-timing-and-values) |
| reply repeats a waiting report | report waiting | reply lists the report | same | nothing | report of `e1`; then reply lists the report of `e1` | [Executions: request id on replies and live fills](wire-facts/orders.md#executions-request-id-on-replies-and-live-fills)<br>LIBRARY: a second report for an execution is a duplicate |
| reply lists the report after the hand-out | handed out, no report | reply lists the report<br>reply lists both | handed out, reported | unpaired reports: e1 | execution of `e1`; expiry; then reply lists the report of `e1` | [Executions: request id on replies and live fills](wire-facts/orders.md#executions-request-id-on-replies-and-live-fills) |
| reply repeats a report | handed out, reported | reply lists the report<br>reply lists both | same | nothing | execution of `e1`; report of `e1`; then reply lists the report of `e1` | [Executions: request id on replies and live fills](wire-facts/orders.md#executions-request-id-on-replies-and-live-fills)<br>LIBRARY: a second report for an execution is a duplicate |
| reply lists both | unknown<br>execution waiting<br>report waiting | reply lists both | handed out, reported | fills: e1 +fee | then reply lists both of `e1` | [Executions: request id on replies and live fills](wire-facts/orders.md#executions-request-id-on-replies-and-live-fills)<br>[Commission report timing and values](wire-facts/orders.md#commission-report-timing-and-values) |
| pending report | unknown<br>execution waiting<br>report waiting<br>handed out, no report<br>handed out, reported | pending report | same | Pending | execution of `e1`; then pending report of `e1` | ASSUMED: [record the commission reports of fills made during an internet outage or a degraded connection](block-issues.md#record-the-commission-reports-of-fills-made-during-an-internet-outage-or-a-degraded-connection)<br>LIBRARY: a report whose fee is exactly -1.0 is not paired; the matcher keeps nothing and the real report pairs |
| reply lists a pending report | unknown<br>execution waiting<br>report waiting<br>handed out, no report<br>handed out, reported | reply lists a pending report | same | pending reports: e1 | execution of `e1`; then reply lists a pending report of `e1` | ASSUMED: [record the commission reports of fills made during an internet outage or a degraded connection](block-issues.md#record-the-commission-reports-of-fills-made-during-an-internet-outage-or-a-degraded-connection)<br>LIBRARY: a report whose fee is exactly -1.0 is not paired; the matcher keeps nothing and the real report pairs |
| reply lists an unseen execution and a pending report | unknown | reply lists the execution and a pending report | handed out, no report | unpaired executions: e1; pending reports: e1 | then reply lists the execution and a pending report of `e1` | ASSUMED: [record the commission reports of fills made during an internet outage or a degraded connection](block-issues.md#record-the-commission-reports-of-fills-made-during-an-internet-outage-or-a-degraded-connection)<br>LIBRARY: a report whose fee is exactly -1.0 is not paired; the matcher keeps nothing and the real report pairs<br>[Executions: request id on replies and live fills](wire-facts/orders.md#executions-request-id-on-replies-and-live-fills) |
| reply lists the execution of a waiting report and a pending report | report waiting | reply lists the execution and a pending report | handed out, reported | fills: e1 +fee; pending reports: e1 | report of `e1`; then reply lists the execution and a pending report of `e1` | ASSUMED: [record the commission reports of fills made during an internet outage or a degraded connection](block-issues.md#record-the-commission-reports-of-fills-made-during-an-internet-outage-or-a-degraded-connection)<br>LIBRARY: a report whose fee is exactly -1.0 is not paired; the matcher keeps nothing and the real report pairs<br>[Executions: request id on replies and live fills](wire-facts/orders.md#executions-request-id-on-replies-and-live-fills) |
| reply lists a held execution and a pending report | execution waiting<br>handed out, no report<br>handed out, reported | reply lists the execution and a pending report | same | pending reports: e1 | execution of `e1`; then reply lists the execution and a pending report of `e1` | ASSUMED: [record the commission reports of fills made during an internet outage or a degraded connection](block-issues.md#record-the-commission-reports-of-fills-made-during-an-internet-outage-or-a-degraded-connection)<br>LIBRARY: a report whose fee is exactly -1.0 is not paired; the matcher keeps nothing and the real report pairs<br>[Executions: request id on replies and live fills](wire-facts/orders.md#executions-request-id-on-replies-and-live-fills) |
| memory drops a handed-out id | handed out, no report<br>handed out, reported | eviction | unknown | nothing | execution of `e1`; expiry; then eviction of `e1` | LIBRARY: the matcher remembers a bounded number of handed-out ids |
| memory keeps what waits | unknown<br>execution waiting<br>report waiting | eviction | same | nothing | execution of `e1`; then eviction of `e1` | LIBRARY: the matcher remembers a bounded number of handed-out ids |

### Combo executions

For each fill of a combo, TWS sends an execution for the combo and one for each leg, and a report
for each leg and none for the combo
([Combo (BAG) executions and commissions](wire-facts/orders.md#combo-bag-executions-and-commissions)).
A matcher told the combo with `add_combo` returns one `Fill` for it, whose `legs` hold the leg
fills, once every leg has filled its ratio times the combo quantity. `pair_executions` assembles
the combo fills of a reply without `add_combo`. A combo the matcher was not told about arrives
as separate fills.

Each row is a sequence of arrivals on a new matcher, with the combo-level execution (`combo`),
two legs (`leg 1` and `leg 2`, ratio 1), and a later revision of leg 1 (`leg 1 revision`). The
test plays the arrivals and compares what each returns, as text, and the state of every id
afterwards. It also checks that a call before the expiry changes nothing after each arrival of
each sequence. Beside the states above, an id is in one of these:

- `held`: the matcher holds the fill with its combo and without a report. This is a combo-level
  execution, or a leg whose rule expects no report.
- `held, reported`: the matcher holds the fill with its report until the combo is complete or
  expires.
- `superseded, no report`: a later revision of the leg replaced the execution when the matcher
  returned the combo, and no report for it had come. The first report for it is a `Duplicate`
  that logs a spec gap, and the state becomes `superseded, reported`.
- `superseded, reported`: the same, with its report seen. A report for it is a `Duplicate` and
  logs nothing.

`ComboPending` is the answer to a report for a held part of a combo that is not complete. The
fill of a combo lists its legs in the order they joined it, which is the order of their reports
when the legs waited for them. An expiry hands out every part of a combo at once, with the legs
that came.

| Rule | Combo | Arrivals | Each arrival returns | Afterwards | Evidence |
| --- | --- | --- | --- | --- | --- |
| recorded order | announced | 1. combo execution<br>2. leg 1 execution<br>3. leg 2 execution<br>4. leg 1 report<br>5. leg 2 report | 1. nothing<br>2. nothing<br>3. nothing<br>4. ComboPending<br>5. Paired: combo [leg 1 +fee, leg 2 +fee] | combo: handed out, no report<br>leg 1: handed out, reported<br>leg 2: handed out, reported | [Combo (BAG) executions and commissions](wire-facts/orders.md#combo-bag-executions-and-commissions)<br>LIBRARY: a combo is handed out when every leg has filled its ratio times the combo quantity |
| reports in the other order | announced | 1. combo execution<br>2. leg 1 execution<br>3. leg 2 execution<br>4. leg 2 report<br>5. leg 1 report | 1. nothing<br>2. nothing<br>3. nothing<br>4. ComboPending<br>5. Paired: combo [leg 2 +fee, leg 1 +fee] | combo: handed out, no report<br>leg 1: handed out, reported<br>leg 2: handed out, reported | LIBRARY: the matcher assembles a combo whatever order its reports arrive in<br>LIBRARY: a combo is handed out when every leg has filled its ratio times the combo quantity |
| first report before the second leg's execution | announced | 1. combo execution<br>2. leg 1 execution<br>3. leg 1 report<br>4. leg 2 execution<br>5. leg 2 report | 1. nothing<br>2. nothing<br>3. ComboPending<br>4. nothing<br>5. Paired: combo [leg 1 +fee, leg 2 +fee] | combo: handed out, no report<br>leg 1: handed out, reported<br>leg 2: handed out, reported | LIBRARY: the matcher assembles a combo whatever order its reports arrive in<br>LIBRARY: a combo is handed out when every leg has filled its ratio times the combo quantity |
| reports before the legs | announced | 1. combo execution<br>2. leg 1 report<br>3. leg 2 report<br>4. leg 1 execution<br>5. leg 2 execution | 1. nothing<br>2. Waiting<br>3. Waiting<br>4. nothing<br>5. fill combo [leg 1 +fee, leg 2 +fee] | combo: handed out, no report<br>leg 1: handed out, reported<br>leg 2: handed out, reported | [Combo (BAG) executions and commissions](wire-facts/orders.md#combo-bag-executions-and-commissions)<br>LIBRARY: the matcher assembles a combo whatever order its reports arrive in<br>LIBRARY: a combo is handed out when every leg has filled its ratio times the combo quantity |
| reports before all executions | announced | 1. leg 1 report<br>2. leg 2 report<br>3. combo execution<br>4. leg 1 execution<br>5. leg 2 execution | 1. Waiting<br>2. Waiting<br>3. nothing<br>4. nothing<br>5. fill combo [leg 1 +fee, leg 2 +fee] | combo: handed out, no report<br>leg 1: handed out, reported<br>leg 2: handed out, reported | [Combo (BAG) executions and commissions](wire-facts/orders.md#combo-bag-executions-and-commissions)<br>LIBRARY: the matcher assembles a combo whatever order its reports arrive in<br>LIBRARY: a combo is handed out when every leg has filled its ratio times the combo quantity |
| legs before the combo-level execution | announced | 1. leg 1 execution<br>2. leg 2 execution<br>3. leg 1 report<br>4. leg 2 report<br>5. combo execution | 1. nothing<br>2. nothing<br>3. ComboPending<br>4. ComboPending<br>5. fill combo [leg 1 +fee, leg 2 +fee] | combo: handed out, no report<br>leg 1: handed out, reported<br>leg 2: handed out, reported | ASSUMED: [observe combo fills with a raw capture for corrections, a leg before its combo-level execution, and a combo-level report](block-issues.md#observe-combo-fills-with-a-raw-capture-for-corrections-a-leg-before-its-combo-level-execution-and-a-combo-level-report)<br>LIBRARY: a combo is handed out when every leg has filled its ratio times the combo quantity |
| a leg that expects no report | announced | 1. combo execution<br>2. leg 1 execution, no report expected<br>3. leg 2 execution<br>4. leg 2 report | 1. nothing<br>2. nothing<br>3. nothing<br>4. Paired: combo [leg 1, leg 2 +fee] | combo: handed out, no report<br>leg 1: handed out, no report<br>leg 2: handed out, reported | [`exercise_options` replies](wire-facts/orders.md#exercise_options-replies)<br>LIBRARY: a combo is handed out when every leg has filled its ratio times the combo quantity |
| a report for the combo-level execution | announced | 1. combo execution<br>2. combo report<br>3. leg 1 execution<br>4. leg 2 execution<br>5. leg 1 report<br>6. leg 2 report | 1. nothing<br>2. ComboPending<br>3. nothing<br>4. nothing<br>5. ComboPending<br>6. Paired: combo +fee [leg 1 +fee, leg 2 +fee] | combo: handed out, reported<br>leg 1: handed out, reported<br>leg 2: handed out, reported | ASSUMED: [observe combo fills with a raw capture for corrections, a leg before its combo-level execution, and a combo-level report](block-issues.md#observe-combo-fills-with-a-raw-capture-for-corrections-a-leg-before-its-combo-level-execution-and-a-combo-level-report)<br>LIBRARY: a combo is handed out when every leg has filled its ratio times the combo quantity |
| not announced | not announced | 1. combo execution<br>2. leg 1 execution<br>3. leg 2 execution<br>4. leg 1 report<br>5. leg 2 report | 1. fill combo<br>2. nothing<br>3. nothing<br>4. Paired: leg 1 +fee<br>5. Paired: leg 2 +fee | combo: handed out, no report<br>leg 1: handed out, reported<br>leg 2: handed out, reported | [Combo (BAG) executions and commissions](wire-facts/orders.md#combo-bag-executions-and-commissions)<br>LIBRARY: a combo the matcher was not told about comes as separate fills |
| expiry after the combo-level execution | announced | 1. combo execution<br>2. expiry | 1. nothing<br>2. unpaired fills: combo | combo: handed out, no report | [Combo (BAG) executions and commissions](wire-facts/orders.md#combo-bag-executions-and-commissions)<br>LIBRARY: the expiry takes what has waited at least max_wait |
| expiry after the first leg | announced | 1. combo execution<br>2. leg 1 execution<br>3. expiry | 1. nothing<br>2. nothing<br>3. unpaired fills: combo [leg 1] | combo: handed out, no report<br>leg 1: handed out, no report | [Combo (BAG) executions and commissions](wire-facts/orders.md#combo-bag-executions-and-commissions)<br>LIBRARY: the expiry takes what has waited at least max_wait |
| expiry after both legs | announced | 1. combo execution<br>2. leg 1 execution<br>3. leg 2 execution<br>4. expiry | 1. nothing<br>2. nothing<br>3. nothing<br>4. unpaired fills: combo [leg 1, leg 2] | combo: handed out, no report<br>leg 1: handed out, no report<br>leg 2: handed out, no report | [Combo (BAG) executions and commissions](wire-facts/orders.md#combo-bag-executions-and-commissions)<br>LIBRARY: the expiry takes what has waited at least max_wait |
| expiry after the first report, then the second report | announced | 1. combo execution<br>2. leg 1 execution<br>3. leg 2 execution<br>4. leg 1 report<br>5. expiry<br>6. leg 2 report | 1. nothing<br>2. nothing<br>3. nothing<br>4. ComboPending<br>5. unpaired fills: combo [leg 1 +fee, leg 2]<br>6. Late | combo: handed out, no report<br>leg 1: handed out, reported<br>leg 2: handed out, reported | [Combo (BAG) executions and commissions](wire-facts/orders.md#combo-bag-executions-and-commissions)<br>LIBRARY: the expiry takes what has waited at least max_wait |
| expiry after the combo is complete | announced | 1. combo execution<br>2. leg 1 execution<br>3. leg 2 execution<br>4. leg 1 report<br>5. leg 2 report<br>6. expiry | 1. nothing<br>2. nothing<br>3. nothing<br>4. ComboPending<br>5. Paired: combo [leg 1 +fee, leg 2 +fee]<br>6. nothing | combo: handed out, no report<br>leg 1: handed out, reported<br>leg 2: handed out, reported | [Combo (BAG) executions and commissions](wire-facts/orders.md#combo-bag-executions-and-commissions)<br>LIBRARY: the expiry takes what has waited at least max_wait |
| reports only | announced | 1. leg 1 report<br>2. leg 2 report<br>3. expiry | 1. Waiting<br>2. Waiting<br>3. unpaired reports: leg 1, leg 2 | leg 1: unknown<br>leg 2: unknown | [Combo (BAG) executions and commissions](wire-facts/orders.md#combo-bag-executions-and-commissions)<br>LIBRARY: the expiry takes what has waited at least max_wait |
| a leg expires before the combo-level execution | announced | 1. leg 1 execution<br>2. expiry<br>3. combo execution<br>4. expiry | 1. nothing<br>2. unpaired fills: leg 1<br>3. nothing<br>4. unpaired fills: combo | combo: handed out, no report<br>leg 1: handed out, no report | ASSUMED: [observe combo fills with a raw capture for corrections, a leg before its combo-level execution, and a combo-level report](block-issues.md#observe-combo-fills-with-a-raw-capture-for-corrections-a-leg-before-its-combo-level-execution-and-a-combo-level-report)<br>LIBRARY: the expiry takes what has waited at least max_wait |
| put back a leg handed out with its combo | announced | 1. combo execution<br>2. leg 1 execution<br>3. leg 2 execution<br>4. expiry<br>5. put back leg 1<br>6. leg 1 report<br>7. expiry | 1. nothing<br>2. nothing<br>3. nothing<br>4. unpaired fills: combo [leg 1, leg 2]<br>5. taken back<br>6. ComboPending<br>7. unpaired fills: leg 1 +fee | combo: handed out, no report<br>leg 1: handed out, reported<br>leg 2: handed out, no report | LIBRARY: put_back takes back only an execution handed out without a report |
| reply, not announced | not announced | 1. reply with combo execution, leg 1 execution, leg 2 execution, leg 1 report, leg 2 report | 1. fills: combo [leg 1 +fee, leg 2 +fee] | combo: handed out, no report<br>leg 1: handed out, reported<br>leg 2: handed out, reported | [Executions: request id on replies and live fills](wire-facts/orders.md#executions-request-id-on-replies-and-live-fills)<br>[Combo (BAG) executions and commissions](wire-facts/orders.md#combo-bag-executions-and-commissions) |
| reply, announced | announced | 1. reply with combo execution, leg 1 execution, leg 2 execution, leg 1 report, leg 2 report | 1. fills: combo [leg 1 +fee, leg 2 +fee] | combo: handed out, no report<br>leg 1: handed out, reported<br>leg 2: handed out, reported | [Executions: request id on replies and live fills](wire-facts/orders.md#executions-request-id-on-replies-and-live-fills)<br>[Combo (BAG) executions and commissions](wire-facts/orders.md#combo-bag-executions-and-commissions) |
| reply without the last report, then the report | not announced | 1. reply with combo execution, leg 1 execution, leg 2 execution, leg 1 report<br>2. leg 2 report | 1. unpaired fills: combo [leg 1 +fee, leg 2]<br>2. Late | combo: handed out, no report<br>leg 1: handed out, reported<br>leg 2: handed out, reported | [Executions: request id on replies and live fills](wire-facts/orders.md#executions-request-id-on-replies-and-live-fills)<br>[Combo (BAG) executions and commissions](wire-facts/orders.md#combo-bag-executions-and-commissions) |
| reply after live parts | announced | 1. combo execution<br>2. leg 1 execution<br>3. leg 2 execution<br>4. leg 1 report<br>5. reply with combo execution, leg 1 execution, leg 2 execution, leg 1 report, leg 2 report | 1. nothing<br>2. nothing<br>3. nothing<br>4. ComboPending<br>5. fills: combo [leg 1 +fee, leg 2 +fee] | combo: handed out, no report<br>leg 1: handed out, reported<br>leg 2: handed out, reported | [Executions: request id on replies and live fills](wire-facts/orders.md#executions-request-id-on-replies-and-live-fills)<br>[Combo (BAG) executions and commissions](wire-facts/orders.md#combo-bag-executions-and-commissions) |
| a revision replaces a reported leg | announced | 1. combo execution<br>2. leg 1 execution<br>3. leg 1 report<br>4. leg 1 revision execution<br>5. leg 1 revision report<br>6. leg 2 execution<br>7. leg 2 report<br>8. leg 1 report<br>9. leg 1 report | 1. nothing<br>2. nothing<br>3. ComboPending<br>4. nothing<br>5. ComboPending<br>6. nothing<br>7. Paired: combo [leg 1 revision +fee, leg 2 +fee]<br>8. Duplicate<br>9. Duplicate | combo: handed out, no report<br>leg 1: superseded, reported<br>leg 2: handed out, reported<br>leg 1 revision: handed out, reported | ASSUMED: [observe combo fills with a raw capture for corrections, a leg before its combo-level execution, and a combo-level report](block-issues.md#observe-combo-fills-with-a-raw-capture-for-corrections-a-leg-before-its-combo-level-execution-and-a-combo-level-report)<br>LIBRARY: a combo is handed out when every leg has filled its ratio times the combo quantity |
| a revision replaces a leg with no report | announced | 1. combo execution<br>2. leg 1 execution<br>3. leg 1 revision execution<br>4. leg 1 revision report<br>5. leg 2 execution<br>6. leg 2 report<br>7. leg 1 report<br>8. leg 1 report | 1. nothing<br>2. nothing<br>3. nothing<br>4. ComboPending<br>5. nothing<br>6. Paired: combo [leg 1 revision +fee, leg 2 +fee]<br>7. Duplicate; spec gap<br>8. Duplicate | combo: handed out, no report<br>leg 1: superseded, reported<br>leg 2: handed out, reported<br>leg 1 revision: handed out, reported | ASSUMED: [observe combo fills with a raw capture for corrections, a leg before its combo-level execution, and a combo-level report](block-issues.md#observe-combo-fills-with-a-raw-capture-for-corrections-a-leg-before-its-combo-level-execution-and-a-combo-level-report)<br>LIBRARY: a combo is handed out when every leg has filled its ratio times the combo quantity |
| a revision replaces a leg while the other leg is reported | announced | 1. combo execution<br>2. leg 2 execution<br>3. leg 2 report<br>4. leg 1 execution<br>5. leg 1 revision execution<br>6. leg 1 revision report<br>7. leg 1 report | 1. nothing<br>2. nothing<br>3. ComboPending<br>4. nothing<br>5. nothing<br>6. Paired: combo [leg 2 +fee, leg 1 revision +fee]<br>7. Duplicate; spec gap | combo: handed out, no report<br>leg 1: superseded, reported<br>leg 2: handed out, reported<br>leg 1 revision: handed out, reported | ASSUMED: [observe combo fills with a raw capture for corrections, a leg before its combo-level execution, and a combo-level report](block-issues.md#observe-combo-fills-with-a-raw-capture-for-corrections-a-leg-before-its-combo-level-execution-and-a-combo-level-report)<br>LIBRARY: a combo is handed out when every leg has filled its ratio times the combo quantity |
| a revision replaces a reported leg at the expiry | announced | 1. combo execution<br>2. leg 1 execution<br>3. leg 1 report<br>4. leg 1 revision execution<br>5. leg 1 revision report<br>6. expiry<br>7. leg 1 report | 1. nothing<br>2. nothing<br>3. ComboPending<br>4. nothing<br>5. ComboPending<br>6. unpaired fills: combo [leg 1 revision +fee]<br>7. Duplicate | combo: handed out, no report<br>leg 1: superseded, reported<br>leg 1 revision: handed out, reported | ASSUMED: [observe combo fills with a raw capture for corrections, a leg before its combo-level execution, and a combo-level report](block-issues.md#observe-combo-fills-with-a-raw-capture-for-corrections-a-leg-before-its-combo-level-execution-and-a-combo-level-report)<br>LIBRARY: the expiry takes what has waited at least max_wait |
| a revision replaces a leg with no report at the expiry | announced | 1. combo execution<br>2. leg 1 execution<br>3. leg 1 revision execution<br>4. leg 1 revision report<br>5. expiry<br>6. leg 1 report<br>7. leg 1 report | 1. nothing<br>2. nothing<br>3. nothing<br>4. ComboPending<br>5. unpaired fills: combo [leg 1 revision +fee]<br>6. Duplicate; spec gap<br>7. Duplicate | combo: handed out, no report<br>leg 1: superseded, reported<br>leg 1 revision: handed out, reported | ASSUMED: [observe combo fills with a raw capture for corrections, a leg before its combo-level execution, and a combo-level report](block-issues.md#observe-combo-fills-with-a-raw-capture-for-corrections-a-leg-before-its-combo-level-execution-and-a-combo-level-report)<br>LIBRARY: the expiry takes what has waited at least max_wait |
| reply with a revision, twice | not announced | 1. reply with combo execution, leg 1 execution, leg 1 report, leg 1 revision execution, leg 1 revision report, leg 2 execution, leg 2 report<br>2. reply with combo execution, leg 1 execution, leg 1 report, leg 1 revision execution, leg 1 revision report, leg 2 execution, leg 2 report | 1. fills: combo [leg 1 revision +fee, leg 2 +fee]<br>2. nothing | combo: handed out, no report<br>leg 1: superseded, reported<br>leg 2: handed out, reported<br>leg 1 revision: handed out, reported | ASSUMED: [observe combo fills with a raw capture for corrections, a leg before its combo-level execution, and a combo-level report](block-issues.md#observe-combo-fills-with-a-raw-capture-for-corrections-a-leg-before-its-combo-level-execution-and-a-combo-level-report)<br>[Executions: request id on replies and live fills](wire-facts/orders.md#executions-request-id-on-replies-and-live-fills) |
| reply with a revision and no report for the replaced leg | not announced | 1. reply with combo execution, leg 1 execution, leg 1 revision execution, leg 1 revision report, leg 2 execution, leg 2 report<br>2. reply with leg 1 report<br>3. reply with leg 1 report | 1. fills: combo [leg 1 revision +fee, leg 2 +fee]<br>2. nothing; spec gap<br>3. nothing | combo: handed out, no report<br>leg 1: superseded, reported<br>leg 2: handed out, reported<br>leg 1 revision: handed out, reported | ASSUMED: [observe combo fills with a raw capture for corrections, a leg before its combo-level execution, and a combo-level report](block-issues.md#observe-combo-fills-with-a-raw-capture-for-corrections-a-leg-before-its-combo-level-execution-and-a-combo-level-report)<br>[Executions: request id on replies and live fills](wire-facts/orders.md#executions-request-id-on-replies-and-live-fills) |
| a pending report, then the real one | announced | 1. combo execution<br>2. leg 1 execution<br>3. leg 2 execution<br>4. leg 1 pending report<br>5. leg 1 report<br>6. leg 2 report | 1. nothing<br>2. nothing<br>3. nothing<br>4. Pending<br>5. ComboPending<br>6. Paired: combo [leg 1 +fee, leg 2 +fee] | combo: handed out, no report<br>leg 1: handed out, reported<br>leg 2: handed out, reported | ASSUMED: [record the commission reports of fills made during an internet outage or a degraded connection](block-issues.md#record-the-commission-reports-of-fills-made-during-an-internet-outage-or-a-degraded-connection)<br>LIBRARY: a report whose fee is exactly -1.0 is not paired; the matcher keeps nothing and the real report pairs<br>LIBRARY: a combo is handed out when every leg has filled its ratio times the combo quantity |
| a pending report before the leg | announced | 1. combo execution<br>2. leg 1 pending report<br>3. leg 1 execution<br>4. leg 1 report<br>5. leg 2 execution<br>6. leg 2 report | 1. nothing<br>2. Pending<br>3. nothing<br>4. ComboPending<br>5. nothing<br>6. Paired: combo [leg 1 +fee, leg 2 +fee] | combo: handed out, no report<br>leg 1: handed out, reported<br>leg 2: handed out, reported | ASSUMED: [record the commission reports of fills made during an internet outage or a degraded connection](block-issues.md#record-the-commission-reports-of-fills-made-during-an-internet-outage-or-a-degraded-connection)<br>LIBRARY: a report whose fee is exactly -1.0 is not paired; the matcher keeps nothing and the real report pairs<br>LIBRARY: a combo is handed out when every leg has filled its ratio times the combo quantity |
| a pending report and no real one | announced | 1. combo execution<br>2. leg 1 execution<br>3. leg 2 execution<br>4. leg 1 pending report<br>5. leg 2 report<br>6. expiry<br>7. leg 1 report | 1. nothing<br>2. nothing<br>3. nothing<br>4. Pending<br>5. ComboPending<br>6. unpaired fills: combo [leg 2 +fee, leg 1]<br>7. Late | combo: handed out, no report<br>leg 1: handed out, reported<br>leg 2: handed out, reported | ASSUMED: [record the commission reports of fills made during an internet outage or a degraded connection](block-issues.md#record-the-commission-reports-of-fills-made-during-an-internet-outage-or-a-degraded-connection)<br>LIBRARY: a report whose fee is exactly -1.0 is not paired; the matcher keeps nothing and the real report pairs<br>LIBRARY: the expiry takes what has waited at least max_wait |
| a pending report for a leg handed out with its combo | announced | 1. combo execution<br>2. leg 1 execution<br>3. leg 2 execution<br>4. expiry<br>5. leg 1 pending report<br>6. leg 1 report | 1. nothing<br>2. nothing<br>3. nothing<br>4. unpaired fills: combo [leg 1, leg 2]<br>5. Pending<br>6. Late | combo: handed out, no report<br>leg 1: handed out, reported<br>leg 2: handed out, no report | ASSUMED: [record the commission reports of fills made during an internet outage or a degraded connection](block-issues.md#record-the-commission-reports-of-fills-made-during-an-internet-outage-or-a-degraded-connection)<br>LIBRARY: a report whose fee is exactly -1.0 is not paired; the matcher keeps nothing and the real report pairs |
| reply with a pending report and no real one, then the real one | not announced | 1. reply with combo execution, leg 1 execution, leg 2 execution, leg 1 pending report, leg 2 report<br>2. leg 1 report | 1. unpaired fills: combo [leg 1, leg 2 +fee]; pending reports: leg 1<br>2. Late | combo: handed out, no report<br>leg 1: handed out, reported<br>leg 2: handed out, reported | ASSUMED: [record the commission reports of fills made during an internet outage or a degraded connection](block-issues.md#record-the-commission-reports-of-fills-made-during-an-internet-outage-or-a-degraded-connection)<br>LIBRARY: a report whose fee is exactly -1.0 is not paired; the matcher keeps nothing and the real report pairs<br>[Executions: request id on replies and live fills](wire-facts/orders.md#executions-request-id-on-replies-and-live-fills) |
| reply with a pending report, then the real one | not announced | 1. reply with combo execution, leg 1 execution, leg 2 execution, leg 1 pending report, leg 1 report, leg 2 report | 1. fills: combo [leg 1 +fee, leg 2 +fee]; pending reports: leg 1 | combo: handed out, no report<br>leg 1: handed out, reported<br>leg 2: handed out, reported | ASSUMED: [record the commission reports of fills made during an internet outage or a degraded connection](block-issues.md#record-the-commission-reports-of-fills-made-during-an-internet-outage-or-a-degraded-connection)<br>LIBRARY: a report whose fee is exactly -1.0 is not paired; the matcher keeps nothing and the real report pairs<br>[Executions: request id on replies and live fills](wire-facts/orders.md#executions-request-id-on-replies-and-live-fills) |
| put back a leg of a combo assembled from a reply | not announced | 1. reply with combo execution, leg 1 execution, leg 2 execution, leg 1 report<br>2. put back leg 2<br>3. leg 2 report | 1. unpaired fills: combo [leg 1 +fee, leg 2]<br>2. taken back<br>3. Paired: leg 2 +fee | combo: handed out, no report<br>leg 1: handed out, reported<br>leg 2: handed out, reported | LIBRARY: put_back takes back only an execution handed out without a report<br>[Executions: request id on replies and live fills](wire-facts/orders.md#executions-request-id-on-replies-and-live-fills) |
