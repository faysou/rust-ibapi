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

## Fill matcher

[`FillMatcher`](https://docs.rs/ibapi/latest/ibapi/orders/struct.FillMatcher.html) joins each
execution to its commission report. TWS sends the two as separate messages that share only the
execution id. A reply to `executions` lists a fill's execution again and, inside the reply, its
report. The matcher is a set of methods on a struct, not one step function, and its table lives in
`src/orders/fills_table_tests.rs`. The table describes what the matcher does with one execution id
`X`. A test builds each state with the real matcher, applies each event, and compares the next
state of `X` and the call's result with the row. Every cell is exactly one row or one of the cells
no scenario reaches. A report for a superseded revision logs a spec gap, because no recording shows
TWS sending one.

**States of `X`**:

- `unknown`: the matcher holds nothing for `X`, or its memory dropped `X`.
- `execution waiting`: the execution is held for its report.
- `report waiting`: the report is held for its execution.
- `part held`: a combo-level execution that expects no report is held with its combo.
- `part reported`: a leg execution and its report are held with their combo.
- `handed out, no report`: the matcher returned the execution without a report, from `take_expired`
  or because its rule expects none. It remembers the id, so a first report is `Late`.
- `handed out, reported`: the matcher returned the fill with its report. A later report is a
  `Duplicate`.
- `superseded`: a later revision of the leg replaced `X` when its combo was returned.

**Combo column**: whether `X`'s `perm_id` was announced with `add_combo`, and what the combo holds.

- `none`: not announced, so `X` is a plain execution.
- `open`: announced, the combo-level execution is not held, and no later revision is held.
- `closing`: announced, the combo-level execution is held, so the leg's fill completes the combo.
- `corrected`: announced, a later revision of `X`'s leg is held with its report, and the
  combo-level execution is not.

**Events**: an execution; an execution whose rule expects no report; a report; the expiry
(`take_expired` after `max_wait`); a call before the expiry; `put_back`; a reply that lists the
execution, the report, or both (`pair_executions`); eviction (newer hand-outs push `X` out of the
bounded memory, [`DEFAULT_MEMORY`](https://docs.rs/ibapi/latest/ibapi/orders/struct.FillMatcher.html#associatedconstant.DEFAULT_MEMORY)
by default); and the missing part of an open or corrected combo arriving. A combo expires with its
first part, so an expiry gives up every part of that combo.

**Result column**: what the call returns, or where `X` appears in `Unpaired` and in the reply's
fills. "Combo fill" is a `Fill` whose `legs` hold the leg fills. In a reply, a leg of a combo the
matcher did not already hold goes to `Unpaired::fills` when the reply does not complete it.

Each example runs against the matcher: its steps leave `X` in one of the row's states, and the
test applies the event and checks the row. `any` in a column means every value that occurs with
the other columns. The gap line reads `spec gap: fill matcher: state superseded, event report`
for a live report and for a report in a reply.

| Rule | State | Combo | Event | Next state | Result | Example | Evidence |
| --- | --- | --- | --- | --- | --- | --- | --- |
| execution first | unknown | any | execution | execution waiting | nothing returned | then execution for `e1` | [Commission report timing and values](wire-facts/orders.md#commission-report-timing-and-values)<br>ASSUMED: [record corrected leg executions, a leg before its combo-level execution, and a combo-level report](block-issues.md#record-corrected-leg-executions-a-leg-before-its-combo-level-execution-and-a-combo-level-report) |
| no report expected | unknown | none | execution, no report expected | handed out, no report | returns the fill without a commission | then execution, no report expected for `e1` | [`exercise_options` replies](wire-facts/orders.md#exercise_options-replies) |
| no report expected, combo part | unknown | open<br>corrected | execution, no report expected | part held | nothing returned | announce the combo; then execution, no report expected for the combo-level execution | [Combo (BAG) executions and commissions](wire-facts/orders.md#combo-bag-executions-and-commissions)<br>ASSUMED: [record corrected leg executions, a leg before its combo-level execution, and a combo-level report](block-issues.md#record-corrected-leg-executions-a-leg-before-its-combo-level-execution-and-a-combo-level-report) |
| no report expected, completes the combo | unknown | closing | execution, no report expected | handed out, no report | returns the combo fill | announce the combo; execution of the combo-level execution; then execution, no report expected for the leg | LIBRARY: a combo is handed out when every leg has filled its ratio times the combo quantity |
| execution after its report | report waiting | none | execution<br>execution, no report expected | handed out, reported | returns the fill with its report | report of `e1`; then execution for `e1` | LIBRARY: TWS sent each report after its execution in every recording; the matcher also takes the report first |
| execution after its report, combo part | report waiting | open<br>corrected | execution<br>execution, no report expected | part reported | nothing returned | announce the combo; report of the leg; then execution for the leg | LIBRARY: TWS sent each report after its execution in every recording; the matcher also takes the report first<br>ASSUMED: [record corrected leg executions, a leg before its combo-level execution, and a combo-level report](block-issues.md#record-corrected-leg-executions-a-leg-before-its-combo-level-execution-and-a-combo-level-report) |
| execution after its report, completes the combo | report waiting | closing | execution<br>execution, no report expected | handed out, reported | returns the combo fill | announce the combo; execution of the combo-level execution; report of the leg; then execution for the leg | LIBRARY: TWS sent each report after its execution in every recording; the matcher also takes the report first<br>LIBRARY: a combo is handed out when every leg has filled its ratio times the combo quantity |
| execution repeated | execution waiting<br>part held<br>part reported<br>handed out, no report<br>handed out, reported<br>superseded | any | execution<br>execution, no report expected | same | nothing returned | execution of `e1`; then execution for `e1` | [Executions: request id on replies and live fills](wire-facts/orders.md#executions-request-id-on-replies-and-live-fills)<br>LIBRARY: a repeat of a held or handed-out execution is dropped<br>LIBRARY: the matcher remembers a bounded number of handed-out ids |
| report first | unknown | any | report | report waiting | `ReportMatch::Waiting` | then report for `e1` | LIBRARY: TWS sent each report after its execution in every recording; the matcher also takes the report first<br>LIBRARY: a report for an id the memory dropped is new |
| report pairs | execution waiting | none | report | handed out, reported | `ReportMatch::Paired` | execution of `e1`; then report for `e1` | [Commission report timing and values](wire-facts/orders.md#commission-report-timing-and-values) |
| report for a waiting part | execution waiting | open<br>corrected | report | part reported | `ReportMatch::ComboPending` | announce the combo; execution of the leg; then report for the leg | [Combo (BAG) executions and commissions](wire-facts/orders.md#combo-bag-executions-and-commissions)<br>ASSUMED: [record corrected leg executions, a leg before its combo-level execution, and a combo-level report](block-issues.md#record-corrected-leg-executions-a-leg-before-its-combo-level-execution-and-a-combo-level-report) |
| report completes the combo | execution waiting | closing | report | handed out, reported | `ReportMatch::Paired` with the combo fill | announce the combo; execution of the combo-level execution; execution of the leg; then report for the leg | [Combo (BAG) executions and commissions](wire-facts/orders.md#combo-bag-executions-and-commissions)<br>LIBRARY: a combo is handed out when every leg has filled its ratio times the combo quantity |
| report for a held part | part held | open | report | part reported | `ReportMatch::ComboPending` | announce the combo; execution of the combo-level execution; then report for the combo-level execution | ASSUMED: [record corrected leg executions, a leg before its combo-level execution, and a combo-level report](block-issues.md#record-corrected-leg-executions-a-leg-before-its-combo-level-execution-and-a-combo-level-report) |
| report repeated for a part | part reported | open<br>corrected | report | same | `ReportMatch::Duplicate` | announce the combo; execution of the leg; report of the leg; then report for the leg | LIBRARY: a second report for an execution is a duplicate<br>ASSUMED: [record corrected leg executions, a leg before its combo-level execution, and a combo-level report](block-issues.md#record-corrected-leg-executions-a-leg-before-its-combo-level-execution-and-a-combo-level-report) |
| report repeated while waiting | report waiting | any | report | same | `ReportMatch::Duplicate` | report of `e1`; then report for `e1` | LIBRARY: a second report for an execution is a duplicate |
| report after the hand-out | handed out, no report | none<br>open | report | handed out, reported | `ReportMatch::Late` | execution of `e1`; expire all; then report for `e1` | [Executions: request id on replies and live fills](wire-facts/orders.md#executions-request-id-on-replies-and-live-fills)<br>ASSUMED: [record corrected leg executions, a leg before its combo-level execution, and a combo-level report](block-issues.md#record-corrected-leg-executions-a-leg-before-its-combo-level-execution-and-a-combo-level-report) |
| report repeated after the hand-out | handed out, reported | none<br>open | report | same | `ReportMatch::Duplicate` | execution of `e1`; report of `e1`; then report for `e1` | [Executions: request id on replies and live fills](wire-facts/orders.md#executions-request-id-on-replies-and-live-fills)<br>LIBRARY: a second report for an execution is a duplicate |
| report of a superseded revision | superseded | open | report | same | `ReportMatch::Duplicate`; log a spec gap | announce the combo; execution of the leg; report of the leg; execution of a later revision of the leg; report of a later revision of the leg; expire all; then report for the leg | ASSUMED: [record corrected leg executions, a leg before its combo-level execution, and a combo-level report](block-issues.md#record-corrected-leg-executions-a-leg-before-its-combo-level-execution-and-a-combo-level-report) |
| before the expiry | any | any | before expiry | same | nothing returned | execution of `e1`; then before expiry for `e1` | LIBRARY: the expiry takes what has waited at least max_wait; a combo expires with its first part |
| expiry, nothing held | unknown | none<br>open | expiry | same | nothing returned | then expiry for `e1` | LIBRARY: the expiry takes what has waited at least max_wait; a combo expires with its first part |
| expiry, nothing held, handed out | handed out, no report<br>handed out, reported<br>superseded | any | expiry | same | nothing returned | execution of `e1`; expire all; then expiry for `e1` | LIBRARY: the expiry takes what has waited at least max_wait; a combo expires with its first part |
| expiry gives up the combo | unknown | closing<br>corrected | expiry | same | `Unpaired::fills` holds a combo fill without it | announce the combo; execution of the combo-level execution; then expiry for the leg | LIBRARY: the expiry takes what has waited at least max_wait; a combo expires with its first part<br>ASSUMED: [record corrected leg executions, a leg before its combo-level execution, and a combo-level report](block-issues.md#record-corrected-leg-executions-a-leg-before-its-combo-level-execution-and-a-combo-level-report) |
| waiting execution expires | execution waiting | none | expiry | handed out, no report | in `Unpaired::executions` | execution of `e1`; then expiry for `e1` | [Executions: request id on replies and live fills](wire-facts/orders.md#executions-request-id-on-replies-and-live-fills)<br>LIBRARY: the expiry takes what has waited at least max_wait; a combo expires with its first part |
| waiting part expires | execution waiting | open<br>closing | expiry | handed out, no report | in a combo fill of `Unpaired::fills` | announce the combo; execution of the leg; then expiry for the leg | LIBRARY: the expiry takes what has waited at least max_wait; a combo expires with its first part<br>ASSUMED: [record corrected leg executions, a leg before its combo-level execution, and a combo-level report](block-issues.md#record-corrected-leg-executions-a-leg-before-its-combo-level-execution-and-a-combo-level-report) |
| waiting part expires, corrected | execution waiting | corrected | expiry | superseded | `Unpaired::fills` holds a combo fill without it | announce the combo; execution of a later revision of the leg; report of a later revision of the leg; execution of the leg; then expiry for the leg | LIBRARY: the expiry takes what has waited at least max_wait; a combo expires with its first part<br>ASSUMED: [record corrected leg executions, a leg before its combo-level execution, and a combo-level report](block-issues.md#record-corrected-leg-executions-a-leg-before-its-combo-level-execution-and-a-combo-level-report) |
| waiting report expires | report waiting | any | expiry | unknown | in `Unpaired::reports` | report of `e1`; then expiry for `e1` | [Combo (BAG) executions and commissions](wire-facts/orders.md#combo-bag-executions-and-commissions)<br>LIBRARY: the expiry takes what has waited at least max_wait; a combo expires with its first part |
| held part expires | part held | open | expiry | handed out, no report | in a combo fill of `Unpaired::fills` | announce the combo; execution of the combo-level execution; then expiry for the combo-level execution | LIBRARY: the expiry takes what has waited at least max_wait; a combo expires with its first part<br>ASSUMED: [record corrected leg executions, a leg before its combo-level execution, and a combo-level report](block-issues.md#record-corrected-leg-executions-a-leg-before-its-combo-level-execution-and-a-combo-level-report) |
| reported part expires | part reported | open | expiry | handed out, reported | in a combo fill of `Unpaired::fills` | announce the combo; execution of the leg; report of the leg; then expiry for the leg | LIBRARY: the expiry takes what has waited at least max_wait; a combo expires with its first part<br>ASSUMED: [record corrected leg executions, a leg before its combo-level execution, and a combo-level report](block-issues.md#record-corrected-leg-executions-a-leg-before-its-combo-level-execution-and-a-combo-level-report) |
| reported part expires, corrected | part reported | corrected | expiry | superseded | `Unpaired::fills` holds a combo fill without it | announce the combo; execution of a later revision of the leg; report of a later revision of the leg; execution of the leg; report of the leg; then expiry for the leg | LIBRARY: the expiry takes what has waited at least max_wait; a combo expires with its first part<br>ASSUMED: [record corrected leg executions, a leg before its combo-level execution, and a combo-level report](block-issues.md#record-corrected-leg-executions-a-leg-before-its-combo-level-execution-and-a-combo-level-report) |
| put back | handed out, no report | none<br>open | put back | execution waiting | `put_back` returns `None` | execution of `e1`; expire all; then put back for `e1` | LIBRARY: put_back returns only an execution handed out without a report |
| put back refused | unknown<br>execution waiting<br>report waiting<br>part held<br>part reported<br>handed out, reported<br>superseded | any | put back | same | `put_back` returns the execution | execution of `e1`; then put back for `e1` | LIBRARY: put_back returns only an execution handed out without a report |
| reply lists an unseen execution | unknown | none | reply lists the execution | handed out, no report | in `Unpaired::executions` | then reply lists the execution for `e1` | [Executions: request id on replies and live fills](wire-facts/orders.md#executions-request-id-on-replies-and-live-fills) |
| reply lists an unseen part | unknown | open | reply lists the execution | handed out, no report | in a combo fill of `Unpaired::fills` | announce the combo; then reply lists the execution for the leg | [Executions: request id on replies and live fills](wire-facts/orders.md#executions-request-id-on-replies-and-live-fills)<br>ASSUMED: [record corrected leg executions, a leg before its combo-level execution, and a combo-level report](block-issues.md#record-corrected-leg-executions-a-leg-before-its-combo-level-execution-and-a-combo-level-report) |
| reply lists a part of a live combo | unknown | closing<br>corrected | reply lists the execution | execution waiting | nothing returned | announce the combo; execution of the combo-level execution; then reply lists the execution for the leg | [Executions: request id on replies and live fills](wire-facts/orders.md#executions-request-id-on-replies-and-live-fills)<br>ASSUMED: [record corrected leg executions, a leg before its combo-level execution, and a combo-level report](block-issues.md#record-corrected-leg-executions-a-leg-before-its-combo-level-execution-and-a-combo-level-report) |
| reply lists the execution of a waiting report | report waiting | none | reply lists the execution | handed out, reported | in the reply's fills | report of `e1`; then reply lists the execution for `e1` | [Executions: request id on replies and live fills](wire-facts/orders.md#executions-request-id-on-replies-and-live-fills) |
| reply lists the part of a waiting report | report waiting | open | reply lists the execution | handed out, reported | in a combo fill of `Unpaired::fills` | announce the combo; report of the leg; then reply lists the execution for the leg | [Executions: request id on replies and live fills](wire-facts/orders.md#executions-request-id-on-replies-and-live-fills)<br>ASSUMED: [record corrected leg executions, a leg before its combo-level execution, and a combo-level report](block-issues.md#record-corrected-leg-executions-a-leg-before-its-combo-level-execution-and-a-combo-level-report) |
| reply lists the part of a waiting report, completes the combo | report waiting | closing | reply lists the execution | handed out, reported | in a combo fill of the reply's fills | announce the combo; execution of the combo-level execution; report of the leg; then reply lists the execution for the leg | [Executions: request id on replies and live fills](wire-facts/orders.md#executions-request-id-on-replies-and-live-fills)<br>LIBRARY: a combo is handed out when every leg has filled its ratio times the combo quantity |
| reply lists the part of a waiting report, combo incomplete | report waiting | corrected | reply lists the execution | part reported | nothing returned | announce the combo; execution of a later revision of the leg; report of a later revision of the leg; report of the leg; then reply lists the execution for the leg | [Executions: request id on replies and live fills](wire-facts/orders.md#executions-request-id-on-replies-and-live-fills)<br>ASSUMED: [record corrected leg executions, a leg before its combo-level execution, and a combo-level report](block-issues.md#record-corrected-leg-executions-a-leg-before-its-combo-level-execution-and-a-combo-level-report) |
| reply repeats an execution | execution waiting<br>part held<br>part reported<br>handed out, no report<br>handed out, reported<br>superseded | any | reply lists the execution | same | nothing returned | execution of `e1`; then reply lists the execution for `e1` | [Executions: request id on replies and live fills](wire-facts/orders.md#executions-request-id-on-replies-and-live-fills)<br>LIBRARY: a repeat of a held or handed-out execution is dropped |
| reply lists a report with no execution | unknown | any | reply lists the report | same | in `Unpaired::reports` | then reply lists the report for `e1` | [Executions: request id on replies and live fills](wire-facts/orders.md#executions-request-id-on-replies-and-live-fills) |
| reply lists the report of a waiting execution | execution waiting | none | reply lists the report | handed out, reported | in the reply's fills | execution of `e1`; then reply lists the report for `e1` | [Executions: request id on replies and live fills](wire-facts/orders.md#executions-request-id-on-replies-and-live-fills)<br>[Commission report timing and values](wire-facts/orders.md#commission-report-timing-and-values) |
| reply lists the report of a waiting part | execution waiting | open<br>corrected | reply lists the report | part reported | nothing returned | announce the combo; execution of the leg; then reply lists the report for the leg | [Executions: request id on replies and live fills](wire-facts/orders.md#executions-request-id-on-replies-and-live-fills)<br>ASSUMED: [record corrected leg executions, a leg before its combo-level execution, and a combo-level report](block-issues.md#record-corrected-leg-executions-a-leg-before-its-combo-level-execution-and-a-combo-level-report) |
| reply lists the report of a waiting part, completes the combo | execution waiting | closing | reply lists the report | handed out, reported | in a combo fill of the reply's fills | announce the combo; execution of the combo-level execution; execution of the leg; then reply lists the report for the leg | [Executions: request id on replies and live fills](wire-facts/orders.md#executions-request-id-on-replies-and-live-fills)<br>LIBRARY: a combo is handed out when every leg has filled its ratio times the combo quantity |
| reply repeats a waiting report | report waiting | any | reply lists the report | same | nothing returned | report of `e1`; then reply lists the report for `e1` | [Executions: request id on replies and live fills](wire-facts/orders.md#executions-request-id-on-replies-and-live-fills)<br>LIBRARY: a second report for an execution is a duplicate |
| reply lists the report of a held part | part held | open | reply lists the report | part reported | nothing returned | announce the combo; execution of the combo-level execution; then reply lists the report for the combo-level execution | ASSUMED: [record corrected leg executions, a leg before its combo-level execution, and a combo-level report](block-issues.md#record-corrected-leg-executions-a-leg-before-its-combo-level-execution-and-a-combo-level-report) |
| reply repeats a report | part reported<br>handed out, reported | any | reply lists the report<br>reply lists both | same | nothing returned | execution of `e1`; report of `e1`; then reply lists the report for `e1` | [Executions: request id on replies and live fills](wire-facts/orders.md#executions-request-id-on-replies-and-live-fills)<br>LIBRARY: a second report for an execution is a duplicate |
| reply lists the report after the hand-out | handed out, no report | none<br>open | reply lists the report<br>reply lists both | handed out, reported | in `Unpaired::reports` | execution of `e1`; expire all; then reply lists the report for `e1` | [Executions: request id on replies and live fills](wire-facts/orders.md#executions-request-id-on-replies-and-live-fills)<br>ASSUMED: [record corrected leg executions, a leg before its combo-level execution, and a combo-level report](block-issues.md#record-corrected-leg-executions-a-leg-before-its-combo-level-execution-and-a-combo-level-report) |
| reply lists the report of a superseded revision | superseded | open | reply lists the report<br>reply lists both | same | nothing returned; log a spec gap | announce the combo; execution of the leg; report of the leg; execution of a later revision of the leg; report of a later revision of the leg; expire all; then reply lists the report for the leg | ASSUMED: [record corrected leg executions, a leg before its combo-level execution, and a combo-level report](block-issues.md#record-corrected-leg-executions-a-leg-before-its-combo-level-execution-and-a-combo-level-report) |
| reply lists both | unknown<br>execution waiting<br>report waiting | none | reply lists both | handed out, reported | in the reply's fills | then reply lists both for `e1` | [Executions: request id on replies and live fills](wire-facts/orders.md#executions-request-id-on-replies-and-live-fills)<br>[Commission report timing and values](wire-facts/orders.md#commission-report-timing-and-values) |
| reply lists both parts, combo incomplete for the reply | unknown<br>report waiting | open | reply lists both | handed out, reported | in a combo fill of `Unpaired::fills` | announce the combo; then reply lists both for the leg | [Executions: request id on replies and live fills](wire-facts/orders.md#executions-request-id-on-replies-and-live-fills)<br>ASSUMED: [record corrected leg executions, a leg before its combo-level execution, and a combo-level report](block-issues.md#record-corrected-leg-executions-a-leg-before-its-combo-level-execution-and-a-combo-level-report) |
| reply lists both parts, completes the combo | unknown<br>execution waiting<br>report waiting | closing | reply lists both | handed out, reported | in a combo fill of the reply's fills | announce the combo; execution of the combo-level execution; then reply lists both for the leg | [Executions: request id on replies and live fills](wire-facts/orders.md#executions-request-id-on-replies-and-live-fills)<br>LIBRARY: a combo is handed out when every leg has filled its ratio times the combo quantity |
| reply lists both parts, combo stays open | unknown<br>execution waiting<br>report waiting | corrected | reply lists both | part reported | nothing returned | announce the combo; execution of a later revision of the leg; report of a later revision of the leg; then reply lists both for the leg | [Executions: request id on replies and live fills](wire-facts/orders.md#executions-request-id-on-replies-and-live-fills)<br>ASSUMED: [record corrected leg executions, a leg before its combo-level execution, and a combo-level report](block-issues.md#record-corrected-leg-executions-a-leg-before-its-combo-level-execution-and-a-combo-level-report) |
| reply lists both parts of a waiting execution | execution waiting | open | reply lists both | part reported | nothing returned | announce the combo; execution of the leg; then reply lists both for the leg | [Executions: request id on replies and live fills](wire-facts/orders.md#executions-request-id-on-replies-and-live-fills)<br>ASSUMED: [record corrected leg executions, a leg before its combo-level execution, and a combo-level report](block-issues.md#record-corrected-leg-executions-a-leg-before-its-combo-level-execution-and-a-combo-level-report) |
| reply lists both parts of a held part | part held | open | reply lists both | part reported | nothing returned | announce the combo; execution of the combo-level execution; then reply lists both for the combo-level execution | ASSUMED: [record corrected leg executions, a leg before its combo-level execution, and a combo-level report](block-issues.md#record-corrected-leg-executions-a-leg-before-its-combo-level-execution-and-a-combo-level-report) |
| memory drops a handed-out id | handed out, no report<br>handed out, reported<br>superseded | any | eviction | unknown | nothing returned | execution of `e1`; expire all; then eviction for `e1` | LIBRARY: the matcher remembers a bounded number of handed-out ids |
| memory keeps what waits | unknown<br>execution waiting<br>report waiting<br>part held<br>part reported | any | eviction | same | nothing returned | execution of `e1`; then eviction for `e1` | LIBRARY: the matcher remembers a bounded number of handed-out ids |
| last leg completes the combo of a held part | part held | open | missing part arrives | handed out, no report | `ReportMatch::Paired` with the combo fill | announce the combo; execution of the combo-level execution; then missing part arrives for the combo-level execution | LIBRARY: a combo is handed out when every leg has filled its ratio times the combo quantity<br>ASSUMED: [record corrected leg executions, a leg before its combo-level execution, and a combo-level report](block-issues.md#record-corrected-leg-executions-a-leg-before-its-combo-level-execution-and-a-combo-level-report) |
| combo-level execution completes the combo of a reported part | part reported | open | missing part arrives | handed out, reported | returns the combo fill | announce the combo; execution of the leg; report of the leg; then missing part arrives for the leg | LIBRARY: a combo is handed out when every leg has filled its ratio times the combo quantity<br>ASSUMED: [record corrected leg executions, a leg before its combo-level execution, and a combo-level report](block-issues.md#record-corrected-leg-executions-a-leg-before-its-combo-level-execution-and-a-combo-level-report) |
| combo-level execution completes a corrected combo | part reported<br>execution waiting | corrected | missing part arrives | superseded | returns the combo fill | announce the combo; execution of a later revision of the leg; report of a later revision of the leg; execution of the leg; report of the leg; then missing part arrives for the leg | LIBRARY: a combo is handed out when every leg has filled its ratio times the combo quantity<br>ASSUMED: [record corrected leg executions, a leg before its combo-level execution, and a combo-level report](block-issues.md#record-corrected-leg-executions-a-leg-before-its-combo-level-execution-and-a-combo-level-report) |
| combo-level execution completes a corrected combo of another id | unknown<br>report waiting | corrected | missing part arrives | same | returns the combo fill | announce the combo; execution of a later revision of the leg; report of a later revision of the leg; then missing part arrives for the leg | LIBRARY: a combo is handed out when every leg has filled its ratio times the combo quantity<br>ASSUMED: [record corrected leg executions, a leg before its combo-level execution, and a combo-level report](block-issues.md#record-corrected-leg-executions-a-leg-before-its-combo-level-execution-and-a-combo-level-report) |
| combo-level execution leaves an open combo incomplete | unknown<br>execution waiting<br>report waiting<br>handed out, no report<br>handed out, reported<br>superseded | open | missing part arrives | same | nothing returned | announce the combo; then missing part arrives for the leg | LIBRARY: a combo is handed out when every leg has filled its ratio times the combo quantity<br>ASSUMED: [record corrected leg executions, a leg before its combo-level execution, and a combo-level report](block-issues.md#record-corrected-leg-executions-a-leg-before-its-combo-level-execution-and-a-combo-level-report) |

<details>
<summary>The 7 groups of cells no scenario reaches</summary>

| State | Combo | Event | Why |
| --- | --- | --- | --- |
| part held<br>part reported | none | any | a part is held only for a combo announced with `add_combo` |
| part held | closing<br>corrected | any | a combo that holds all its parts is handed out at once, so none waits in one |
| part reported | closing | any | a combo that holds all its parts is handed out at once, so none waits in one |
| handed out, no report<br>handed out, reported | closing<br>corrected | any | the combo that handed it out is finished, and an open combo gives the same row |
| superseded | none<br>closing<br>corrected | any | only a combo's earlier leg revision is superseded, when the combo is handed out |
| unknown<br>execution waiting<br>report waiting | none<br>closing | missing part arrives | no combo is missing a part |
| handed out, no report<br>handed out, reported | none | missing part arrives | no combo is missing a part |

</details>

