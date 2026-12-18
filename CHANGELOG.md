# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added

- Paged historical tick requests can set a request-wide timeout and keep the
  ticks received before it expires on either client.

- `Action::closing_action()`: the side that closes a position the action opened, `Sell` for
  `Buy` and `Buy` for `Sell`, `SellShort` or `SellLong` (#1586).
- `Client::peek_next_order_id()` (sync and async) returns the ID the next `next_order_id()`
  call would return, without reserving it. It is a snapshot: any allocation on the client, order
  builders included, or a TWS next-valid-ID update can advance it (#1588).
- `ContractDetailsBuilder::fetch_with_last_trade()` and `subscribe_with_last_trade()` (sync and
  async) return `ContractDetailsWithLastTrade`: each row's `ContractDetails` plus `last_trade`,
  the last trade timestamp as TWS sent it (`WireTime`: a UTC instant or a zoned wall clock).
  Under the gateway's "UTC format" or "operator timezone" setting,
  `ContractDetails::last_trade_time` is not in `time_zone_id`'s zone; `last_trade` says which
  zone it is (#1591).
- `Client::restored_outages()` returns the socket generation and its completed TWS-to-IB
  link outage count in one snapshot. Sync and async callers can compare readings even if
  they miss the notices.
- `Client::in_session(expected_session)` restricts open orders, all open orders,
  completed orders, and execution queries to the selected socket on both clients.
  A socket mismatch returns `Error::Reconnecting` before the request is written.

### Changed

- The socket reader of the sync and async clients (TCP and caller-supplied streams) is
  buffered, so a frame no longer costs two `read` syscalls (length prefix, then body). Reading
  a backlog of frames, such as historical data or a startup account dump, is faster. Frames
  and error behavior are unchanged (#1581).

### Deprecated

- `Action::reverse()`: it maps `SellShort` to `SellLong` and back, which is not the side that
  closes a short or long sale. Use `Action::closing_action()` (#1586).

### Fixed

- Dropping or cancelling the last `account_updates` subscription for an account sends an
  unsubscribe that names the account, as the reference client does. An IB Gateway managing
  several accounts ignored the unnamed cancel: no 2100, and the account's frames kept arriving.
  A single-account login was not affected (#1600, #1601, #1604).
- A bracket or an attached adjustable stop on a `sell_short` or `sell_long` order built its child
  orders as sells (`SLONG` for a `sell_short` order, `SSHORT` for a `sell_long` one), so no child
  bought back what the parent sold. TWS may reject such a child; an account that accepts it would
  add to the position when the child fills. The children are now `Action::Buy` (#1586).
- A bracket on a `sell_long` order did not check its take-profit and stop-loss prices against the
  entry price. It now returns `ValidationError::InvalidBracketOrder` for a take-profit at or above
  the entry or a stop-loss at or below it, as for `sell` and `sell_short` (#1586).

- `historical_ticks` terminals (`last`, `mid_point`, `bid_ask`, sync and async) fail with
  `Error::Parse` on the `time` field when a tick's timestamp is absent or out of range, where
  they returned the tick dated 1970-01-01. A `between` request returns `TicksBetweenError` with
  the ticks fetched before that page, and no longer takes such a tick as reaching its start.

- A failed quote boundary re-fetch retains the ticks already received for that
  second in `TicksBetweenError`. The `from` field still marks the first complete second.

- Historical trade, bid/ask, and midpoint requests return `Error::HistoricalTicks`
  with the decoded rows when a page fails before its end marker. Both clients
  retain the original request error.
