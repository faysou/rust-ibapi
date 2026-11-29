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
TWS has confirmed the farms back when every historical-data farm that was down at the mark has
reported OK since, or a 1101 or 1102 arrived after it (`FarmWatch` in
`src/transport/farm_watch.rs`).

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
| 10089 | notice: yielded | [10089 ends the request without an end marker](wire-facts/protocol.md#10089-ends-the-request-without-an-end-marker) |
| 10167 | notice: yielded | [10089 ends the request without an end marker](wire-facts/protocol.md#10089-ends-the-request-without-an-end-marker) |
| 10197 | notice: yielded | [Streams across an internet outage](wire-facts/market-data.md#streams-across-an-internet-outage) |
| 10299 | notice: yielded | [10299 `whatToShow` substitution](wire-facts/market-data.md#10299-whattoshow-substitution) |
| 162 | error: ends the stream | [Cancel after a request-bound terminal error](wire-facts/protocol.md#cancel-after-a-request-bound-terminal-error) |
| 200 | error: ends the stream | [Cancel after a request-bound terminal error](wire-facts/protocol.md#cancel-after-a-request-bound-terminal-error)<br>[Internet outage: notices and timing](wire-facts/protocol.md#internet-outage-notices-and-timing) |
| 321 | error: ends the stream | [Cancel after a request-bound terminal error](wire-facts/protocol.md#cancel-after-a-request-bound-terminal-error) |
| 354 | error: ends the stream | [Cancel after a request-bound terminal error](wire-facts/protocol.md#cancel-after-a-request-bound-terminal-error) |
| 420 | error: ends the stream | [Cancel after a request-bound terminal error](wire-facts/protocol.md#cancel-after-a-request-bound-terminal-error) |
| 2151 | error: ends the stream | [A positions request during an internet outage gets 2151, then nothing](wire-facts/accounts.md#a-positions-request-during-an-internet-outage-gets-2151-then-nothing) |
| 10092 | error: ends the stream | [Cancel after a request-bound terminal error](wire-facts/protocol.md#cancel-after-a-request-bound-terminal-error) |
| 10168 | error: ends the stream | [Cancel after a request-bound terminal error](wire-facts/protocol.md#cancel-after-a-request-bound-terminal-error) |
| 10189 | error: ends the stream | [Cancel after a request-bound terminal error](wire-facts/protocol.md#cancel-after-a-request-bound-terminal-error) |
| 10314 | error: ends the stream | [Cancel after a request-bound terminal error](wire-facts/protocol.md#cancel-after-a-request-bound-terminal-error) |
| any warning or data advisory (`Notice::category()`) | notice: yielded | LIBRARY: the crate classifies the code as a warning or a data advisory, after which TWS goes on with the request |
