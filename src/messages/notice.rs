//! TWS notices: the [`Notice`] type, its [`NoticeCategory`] classification,
//! [`ConnectivityStatus`], the notice code constants and ranges, and the
//! builders for client-synthesized notices.

use std::fmt::Display;

use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

use super::ResponseMessage;
use crate::orders::OrderStatusKind;

#[cfg(test)]
#[path = "notice_tests.rs"]
mod tests;

/// An error message from the TWS API.
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Notice {
    /// Request or order ID that originated the notice.
    /// `None` for request-less notices.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub request_id: Option<i32>,
    /// Error code reported by TWS.
    pub code: i32,
    /// Human-readable error message text.
    pub message: String,
    /// Timestamp when the error occurred.
    /// Only present for server versions >= ERROR_TIME (194).
    pub error_time: Option<OffsetDateTime>,
    /// Advanced order-reject JSON payload, present on hard order-rejection
    /// notices for server versions >= ADVANCED_ORDER_REJECT. Empty otherwise.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub advanced_order_reject_json: String,
}

/// Error code indicating an order was cancelled (confirmation, not an error).
pub const ORDER_CANCELLED_CODE: i32 = 202;

/// Generic order-message code whose text determines whether TWS reports a warning or an error.
pub const ORDER_MESSAGE_CODE: i32 = 399;

/// "Pending to create N orders: 55, 57": after a 1100 (connectivity lost), the orders TWS has
/// not created. [`Notice::pending_order_ids`] reads the ids.
pub const ORDER_CREATION_PENDING_CODE: i32 = 1104;

/// "Positions info is not available yet.": sent with no request id in answer to a positions
/// request TWS can't serve (seen live after a 1100); TWS sends nothing more for that request.
/// A [`WARNING_CODE_RANGE`] code; a `positions()` subscription still waiting for its first
/// `PositionEnd` ends with it as `Err(Error::Notice)`.
pub const POSITIONS_UNAVAILABLE_CODE: i32 = 2151;

/// "Market depth data has been RESET". A [`DATA_ADVISORY_CODES`] entry; a
/// depth subscription yields it as [`MarketDepths::Reset`](crate::market_data::realtime::MarketDepths::Reset).
pub(crate) const MARKET_DEPTH_RESET_CODE: i32 = 317;

/// "Historical Market Data Service query message". Always a `Warning`, whatever the text. Every
/// form seen live reports on a request TWS goes on with: "HMDS server connection was successful"
/// before a historical request's bars (#1136), "no items retrieved" on an empty scan (#886), and
/// "N out of M items retrieved" before a bond scan's rows (`docs/wire-facts/scanner.md`).
pub(crate) const HMDS_QUERY_MESSAGE_CODE: i32 = 165;

/// "Order TIF was set to DAY based on order preset." TWS applied the preset's
/// time in force to an order that left it unset, such as an `exerciseOptions`
/// request, and goes on with the order, so it is a warning.
pub(crate) const ORDER_PRESET_TIF_CODE: i32 = 10349;

/// "No security definition has been found for the request".
pub(crate) const NO_SECURITY_DEFINITION_CODE: i32 = 200;

/// "Historical Market Data Service error message" (e.g. a disabled scanner
/// type, or no data for a historical query).
pub(crate) const HMDS_ERROR_CODE: i32 = 162;

/// "Error validating request" (e.g. an invalid account code).
pub(crate) const REQUEST_VALIDATION_CODE: i32 = 321;

/// "Requested market data is not subscribed": a market data, realtime bars
/// or market depth request without the exchange's data permission.
pub(crate) const MARKET_DATA_NOT_SUBSCRIBED_CODE: i32 = 354;

/// "Invalid Real-time Query": a realtime bars request without the exchange's
/// data permission, or with a `whatToShow` the contract has no data for
/// (`TRADES` on a forex pair).
pub(crate) const REALTIME_QUERY_INVALID_CODE: i32 = 420;

/// "Requested market data is not subscribed. Delayed market data is not
/// enabled." A market data request without the permission.
pub(crate) const MARKET_DATA_DELAYED_NOT_ENABLED_CODE: i32 = 10168;

/// "Failed to request tick-by-tick data" (e.g. no market data permission).
pub(crate) const TICK_BY_TICK_FAILED_CODE: i32 = 10189;

/// "Expected what to show is AGGTRADES, please use that instead of TRADES" (or the reverse
/// for non-crypto). On a historical bar request TWS goes on with the `whatToShow` it names
/// and sends that series (`docs/wire-facts/market-data.md#10299-whattoshow-substitution`).
pub(crate) const WHAT_TO_SHOW_SUBSTITUTED_CODE: i32 = 10299;

/// "Failed to request live updates (disconnected)." TWS ends a keep-up-to-date historical bar
/// request with it when its HMDS farm breaks during an internet outage; it sends nothing more
/// for the request and answers a cancel with 366
/// (`docs/wire-facts/market-data.md#streams-across-an-internet-outage`).
///
/// `Client::resubscribing` yields it as a
/// [`SubscriptionItem::Notice`](crate::subscriptions::SubscriptionItem::Notice) marking the gap
/// and reopens the request once the farm is back. A consumer that completes bars on a timer
/// should stop on this notice until the reopened stream's first bars arrive.
///
/// # Examples
///
/// ```
/// use ibapi::subscriptions::SubscriptionItem;
/// use ibapi::SUBSCRIPTION_DISCONNECTED_CODE;
///
/// fn is_farm_gap<T>(item: &SubscriptionItem<T>) -> bool {
///     matches!(item, SubscriptionItem::Notice(notice) if notice.code == SUBSCRIPTION_DISCONNECTED_CODE)
/// }
/// # let _ = is_farm_gap::<()>;
/// ```
pub const SUBSCRIPTION_DISCONNECTED_CODE: i32 = 10182;

/// "No market data during competing live session". On a market data request TWS resumes
/// ticks on the same request afterwards
/// (`docs/wire-facts/market-data.md#streams-across-an-internet-outage`).
pub(crate) const COMPETING_LIVE_SESSION_CODE: i32 = 10197;

/// "Requested market data requires additional subscription for API ... Delayed market data is
/// available." Ends the request at TWS whatever the market data type: nothing follows it, and
/// a cancel draws 300. With a delayed type set, a contract TWS has delayed data for draws 10167
/// instead (`docs/wire-facts/market-data.md#market-data-type-and-permission-notices`).
pub(crate) const MARKET_DATA_SUBSCRIPTION_REQUIRED_CODE: i32 = 10089;

/// Range of error codes that are considered warnings: the whole `21xx` band.
///
/// IB's published table stops at 2169, but the gateway keeps adding codes above
/// it (2176, the fractional-share size-rule warning; 2187, generic ticks
/// unavailable on delayed-data fallback), and a ceiling of 2169 turned each new
/// one into a hard error that failed in-flight one-shots and ended
/// subscriptions.
pub const WARNING_CODE_RANGE: std::ops::RangeInclusive<i32> = 2100..=2199;

/// Code 0 is a code-less frame: IB Gateway omits `error_code` on informational
/// notices (e.g. "Warning: Approaching max rate of 50 messages per second"),
/// and the absent field decodes to 0. An error frame that fails proto decode
/// falls back to the same default, so code 0 never carries a hard error.
///
/// Code 165 ([`HMDS_QUERY_MESSAGE_CODE`]) reports on a query TWS goes on with.
/// Code 10349 ([`ORDER_PRESET_TIF_CODE`]) reports an order TWS goes on with.
pub(crate) fn is_warning_message(code: i32, message: &str) -> bool {
    code == 0
        || code == ORDER_PRESET_TIF_CODE
        || WARNING_CODE_RANGE.contains(&code)
        || (code == ORDER_MESSAGE_CODE && message.lines().any(|line| line.trim_start().starts_with("Warning:")))
        || code == HMDS_QUERY_MESSAGE_CODE
}

/// Classify a raw error frame into a disjoint [`NoticeCategory`].
///
/// The single owner of the precedence chain documented on [`NoticeCategory`];
/// [`Notice::category`] and [`is_informational_code`] both derive from it, so
/// routing and the public partition cannot disagree.
pub(crate) fn classify(code: i32, message: &str) -> NoticeCategory {
    if UNHANDLED_FRAME_CODES.contains(&code) {
        NoticeCategory::UnhandledFrame
    } else if code < 0 {
        NoticeCategory::ClientSynthesized
    } else if code == ORDER_CANCELLED_CODE {
        NoticeCategory::Cancellation
    } else if DATA_ADVISORY_CODES.contains(&code) {
        NoticeCategory::DataAdvisory
    } else if is_warning_message(code, message) {
        NoticeCategory::Warning
    } else if SYSTEM_MESSAGE_CODES.contains(&code) {
        NoticeCategory::SystemMessage
    } else if REQUEST_ERROR_CODES.contains(&code) {
        NoticeCategory::RequestError
    } else if let Some(&(_, category)) = ORDER_CODE_CATEGORIES.iter().find(|(c, _)| *c == code) {
        category
    } else if ORDER_REJECTION_CODE_RANGE.contains(&code) {
        NoticeCategory::OrderRejection
    } else {
        NoticeCategory::Error
    }
}

/// Check if an error code is informational: every [`NoticeCategory`] except
/// `RequestError`, `OrderRejection`, `OrderChangeRejection`, `Error` and `UnhandledFrame`.
/// Client-synthesized codes never come off the wire, so for them this decides
/// only [`Notice::is_error`].
///
/// For these TWS proceeds with the request, the frame confirms an outcome the
/// caller asked for, or the frame reports a connection-wide state change
/// rather than a failed request — so they are routed as a `Notice` rather
/// than terminating the subscription as an `Error`, and, when request-less,
/// they do not fail the pending one-shots.
///
/// System messages never stand in for a per-request answer: after 1100 TWS
/// still answers or rejects each request itself, and after 1300 the socket is
/// dropped, so pending one-shots see `Error::ConnectionReset` from the
/// transport reset and retry. Note 202 and the system codes are deliberately
/// *not* in [`is_warning_message`]: `Notice::is_warning()` stays false for
/// them; only the routing disposition treats them like warnings.
pub(crate) fn is_informational_code(code: i32, message: &str) -> bool {
    // Exhaustive on purpose: a new `NoticeCategory` variant must decide its
    // routing disposition here, not inherit one from a wildcard.
    match classify(code, message) {
        NoticeCategory::Cancellation
        | NoticeCategory::DataAdvisory
        | NoticeCategory::Warning
        | NoticeCategory::SystemMessage
        | NoticeCategory::ClientSynthesized => true,
        NoticeCategory::RequestError
        | NoticeCategory::OrderRejection
        | NoticeCategory::OrderChangeRejection
        | NoticeCategory::Error
        | NoticeCategory::UnhandledFrame => false,
    }
}

/// Connectivity between IB and TWS has been lost.
pub(crate) const CONNECTIVITY_LOST_CODE: i32 = 1100;
/// Connectivity restored, but market data was lost; resubscription is required.
pub(crate) const CONNECTIVITY_RESTORED_DATA_LOST_CODE: i32 = 1101;
/// Connectivity restored with market data maintained (nothing lost).
pub(crate) const CONNECTIVITY_RESTORED_DATA_MAINTAINED_CODE: i32 = 1102;
/// Socket port was reset during an active connection; the connection is dropped.
pub(crate) const SOCKET_PORT_RESET_CODE: i32 = 1300;

/// System message codes: connectivity status, and the orders an outage leaves pending.
/// - 1100: Connectivity lost
/// - 1101: Connectivity restored, market data lost (resubscribe needed)
/// - 1102: Connectivity restored, market data maintained
/// - 1104: Orders TWS has not created yet, sent with 1100 ([`ORDER_CREATION_PENDING_CODE`])
/// - 1300: Socket port reset during active connection
pub const SYSTEM_MESSAGE_CODES: [i32; 5] = [
    CONNECTIVITY_LOST_CODE,
    CONNECTIVITY_RESTORED_DATA_LOST_CODE,
    CONNECTIVITY_RESTORED_DATA_MAINTAINED_CODE,
    ORDER_CREATION_PENDING_CODE,
    SOCKET_PORT_RESET_CODE,
];

/// Data-advisory codes: frames that look like errors but reject nothing — the
/// request stands and data keeps flowing. Each one describes what will arrive
/// (a fallback, a partial entitlement, or a reset of what was already
/// delivered), so they are informational notices, not errors. Classifying them
/// as errors would terminate the subscription before its data arrives.
/// - 317: Market depth data has been RESET. Please empty deep book contents
///   before applying any new entries. A depth subscription yields it as
///   [`MarketDepths::Reset`](crate::market_data::realtime::MarketDepths::Reset).
/// - 2188: Up-to-the-second historical data requires additional subscription for the API.
/// - 10090: Part of requested market data is not subscribed. Subscription-independent ticks are still active.
/// - 10091: Part of requested market data requires additional subscription for API.
/// - 10167: Requested market data is not subscribed. Displaying delayed market data.
///
/// A slice rather than an array so that adding a code is not a type change
/// for callers that bind the constant explicitly.
pub const DATA_ADVISORY_CODES: &[i32] = &[MARKET_DEPTH_RESET_CODE, 2188, 10090, 10091, 10167];

/// Request-error codes inside [`ORDER_REJECTION_CODE_RANGE`]: a request other
/// than an order failed (market data, depth, historical data, scanner, session
/// setup). Classified [`NoticeCategory::RequestError`], ahead of the band.
///
/// Only codes that never answer an order are listed. Codes that answer both
/// orders and other requests stay [`NoticeCategory::OrderRejection`], so
/// [`Notice::is_order_rejection`] keeps matching them on order streams: 200 (no
/// security definition) and 320-323 (server error reading, validating or
/// processing a request; 320 answers an invalid attached order, #842).
/// - 300: Can't find EId with ticker Id (cancelling unknown market data).
/// - 301, 302: Invalid ticker action; error parsing stop ticker string.
/// - 309: Max number of market depth requests has been reached.
/// - 310: Can't find the subscribed market depth.
/// - 316: Market depth data has been HALTED. Please re-subscribe.
/// - 319: Invalid log level.
/// - 326: Client id already in use.
/// - 327: Only clientId 0 can set the auto bind TWS orders property.
/// - 330, 331: Managed accounts list needs an FA or STL account with managed accounts.
/// - 354: Not subscribed to requested market data.
/// - 357: Client version out of date.
/// - 365, 366: No scanner subscription / historical data query for the ticker id.
/// - 385, 386: Duplicate ticker id for scanner subscription / historical data query.
///
/// A slice rather than an array so that adding a code is not a type change
/// for callers that bind the constant explicitly.
pub const REQUEST_ERROR_CODES: &[i32] = &[300, 301, 302, 309, 310, 316, 319, 326, 327, 330, 331, 354, 357, 365, 366, 385, 386];

/// TWS refused the session: another connection holds this client id. Sent
/// once after `start_api`, then TWS closes the socket; the handshake turns it
/// into [`Error::ClientIdInUse`](crate::Error::ClientIdInUse).
pub(crate) const CLIENT_ID_IN_USE_CODE: i32 = 326;

/// Every data-farm status code, with the farm kind and connectivity state it
/// reports. The one source for [`ConnectivityStatus::from_code`] and
/// [`DataFarmKind::from_code`], so a code has a kind exactly when it has a
/// status. All inside [`WARNING_CODE_RANGE`].
pub(crate) const FARM_CODES: [(i32, DataFarmKind, ConnectivityStatus); 9] = [
    (2103, DataFarmKind::MarketData, ConnectivityStatus::Broken),
    (2104, DataFarmKind::MarketData, ConnectivityStatus::Ok),
    (2108, DataFarmKind::MarketData, ConnectivityStatus::Inactive),
    (2119, DataFarmKind::MarketData, ConnectivityStatus::Connecting),
    (2105, DataFarmKind::HistoricalData, ConnectivityStatus::Broken),
    (2106, DataFarmKind::HistoricalData, ConnectivityStatus::Ok),
    (2107, DataFarmKind::HistoricalData, ConnectivityStatus::Inactive),
    (2157, DataFarmKind::SecurityDefinition, ConnectivityStatus::Broken),
    (2158, DataFarmKind::SecurityDefinition, ConnectivityStatus::Ok),
];

/// Separator before the farm name in an inactive-farm notice (2107, 2108), which
/// ends "…available upon demand.usfarm" where the other farm notices use `:`.
/// Live 2026-11-14 (2108, Gateway 226); see `docs/wire-facts/protocol.md#data-farm-notices`.
const FARM_INACTIVE_NAME_SEPARATOR: &str = "upon demand.";

fn farm_entry(code: i32) -> Option<(DataFarmKind, ConnectivityStatus)> {
    FARM_CODES.iter().find(|(c, ..)| *c == code).map(|&(_, kind, status)| (kind, status))
}

/// The order-rejection band (200-399): order parameter validation, margin and
/// risk-check rejections.
///
/// [`Notice::category`] classifies a code in this band as
/// [`NoticeCategory::OrderRejection`] unless an earlier rule claims it; see
/// [`NoticeCategory`] for the precedence chain.
pub const ORDER_REJECTION_CODE_RANGE: std::ops::RangeInclusive<i32> = 200..=399;

/// Order codes outside [`ORDER_REJECTION_CODE_RANGE`] whose meaning was verified live, with their
/// category. Every entry answered an order request with no change of status; all but 10242
/// carried the order id.
///
/// Leave a code out until a live probe settles whether it rejects the order or only the
/// request: a code wrongly
/// classified as an [`OrderRejection`](NoticeCategory::OrderRejection) makes a consumer drop an
/// order that is still working. 161 stays [`Error`](NoticeCategory::Error): it answered a refused
/// cancel, and also a cancel that ended the order (`docs/wire-facts/orders.md#cancel-refusals`).
const ORDER_CODE_CATEGORIES: &[(i32, NoticeCategory)] = &[
    // docs/wire-facts/orders.md#order-rejections-outside-the-200-399-band
    (103, NoticeCategory::OrderRejection),
    // docs/wire-facts/orders.md#order-rejections-outside-the-200-399-band
    (110, NoticeCategory::OrderRejection),
    // docs/wire-facts/orders.md#order-rejections-outside-the-200-399-band
    (10244, NoticeCategory::OrderRejection),
    // docs/wire-facts/orders.md#order-rejections-outside-the-200-399-band
    (10317, NoticeCategory::OrderRejection),
    // docs/wire-facts/orders.md#orders-tws-discards-461-and-10311
    (461, NoticeCategory::OrderRejection),
    // docs/wire-facts/orders.md#orders-tws-discards-461-and-10311
    (10311, NoticeCategory::OrderRejection),
    // docs/wire-facts/orders.md#refused-modifies-leave-the-order-working
    (104, NoticeCategory::OrderChangeRejection),
    // docs/wire-facts/orders.md#refused-modifies-leave-the-order-working
    (105, NoticeCategory::OrderChangeRejection),
    // docs/wire-facts/orders.md#refused-modifies-leave-the-order-working
    (10067, NoticeCategory::OrderChangeRejection),
    // docs/wire-facts/orders.md#refused-modifies-leave-the-order-working
    (10241, NoticeCategory::OrderChangeRejection),
    // docs/wire-facts/orders.md#refused-modifies-leave-the-order-working
    (10242, NoticeCategory::OrderChangeRejection),
    // docs/wire-facts/orders.md#cancel-refusals
    (10147, NoticeCategory::OrderChangeRejection),
    // docs/wire-facts/orders.md#cancel-refusals
    (10148, NoticeCategory::OrderChangeRejection),
];

/// Synthesized notice code emitted when a handshake-time frame's recognized
/// [`IncomingMessages`](super::IncomingMessages) kind has no typed `StartupMessage` variant. A frame
/// whose id maps to no kind at all raises [`UNKNOWN_MESSAGE_TYPE_CODE`]
/// instead, as it does after the handshake. Negative
/// (TWS uses 0+); the other client-synthesized codes are
/// [`HANDSHAKE_DECODE_FAILURE_CODE`], [`UNKNOWN_MESSAGE_TYPE_CODE`],
/// [`SUBSCRIPTION_LAG_CODE`], [`NOTICE_STREAM_LAG_CODE`], and
/// [`TRANSPORT_RECONNECT_CODE`]. See
/// [`Notice::is_handshake_synthetic`].
pub const HANDSHAKE_UNKNOWN_FRAME_CODE: i32 = -3;

/// Synthesized notice code emitted when a typed handshake decoder fails for
/// a known [`IncomingMessages`](super::IncomingMessages) kind (`OpenOrder`, `OrderStatus`,
/// `AccountValue`/`PortfolioValue`/`AccountUpdateTime`/`AccountDownloadEnd`,
/// `ExecutionData`, `CommissionsAndFeesReport`, `CompletedOrder`). Distinct from
/// [`HANDSHAKE_UNKNOWN_FRAME_CODE`] so consumers can separate TWS schema
/// drift from rust-ibapi decoder bugs. See
/// [`Notice::is_handshake_synthetic`].
pub const HANDSHAKE_DECODE_FAILURE_CODE: i32 = -4;

/// Synthesized notice code emitted when a frame arrives whose 4-byte message
/// id maps to no known [`IncomingMessages`](super::IncomingMessages) kind, so nothing can route it.
///
/// Negative, like the other client-synthesized notice codes
/// ([`HANDSHAKE_UNKNOWN_FRAME_CODE`], [`HANDSHAKE_DECODE_FAILURE_CODE`],
/// [`SUBSCRIPTION_LAG_CODE`], [`NOTICE_STREAM_LAG_CODE`],
/// [`TRANSPORT_RECONNECT_CODE`]); TWS itself only
/// uses codes 0 and up.
///
/// This is the observable form of a framing desynchronization: the length
/// prefix is positional, so once a read starts at the wrong offset every
/// subsequent message id is garbage — usually unrecognized (this notice), but
/// occasionally colliding with a real kind, in which case the payload decodes
/// without error into plausible-looking wrong values.
///
/// The notice text names the offending id, which is what separates the two
/// explanations: a slipped stream yields *scattered* ids, while a message type
/// IBKR has added repeats one. A burst of distinct ids on a previously healthy
/// connection means the framing slipped.
///
/// Raised the same way during the connection handshake, which is the window a
/// reconnect runs through; [`HANDSHAKE_UNKNOWN_FRAME_CODE`] is reserved for
/// recognized kinds with no typed startup variant.
pub const UNKNOWN_MESSAGE_TYPE_CODE: i32 = -5;

/// The client-synthesized codes that report a frame this client could not
/// handle and dropped: [`NoticeCategory::UnhandledFrame`].
const UNHANDLED_FRAME_CODES: [i32; 3] = [HANDSHAKE_UNKNOWN_FRAME_CODE, HANDSHAKE_DECODE_FAILURE_CODE, UNKNOWN_MESSAGE_TYPE_CODE];

/// Build the [`UNKNOWN_MESSAGE_TYPE_CODE`] notice for `message`, and emit the
/// matching `warn!`. The single owner of the wording, shared by steady-state
/// routing and the handshake.
pub(crate) fn unknown_message_type_notice(message: &ResponseMessage) -> Notice {
    // The Debug dump already carries the id; the notice has no such fallback,
    // so it interpolates.
    log::warn!("unroutable frame: message id maps to no known type — the stream may be desynchronized: {message:?}");
    let id = match message.message_id() {
        Some(id) => format!("message id {id}"),
        None => "no message id".to_string(),
    };
    Notice::synthesized(
        UNKNOWN_MESSAGE_TYPE_CODE,
        format!("received a frame with {id}, which maps to no known type; the stream may be desynchronized"),
    )
}

/// Synthesized notice code emitted in-band on an async subscription whose
/// consumer fell behind its broadcast channel: the channel evicted the oldest
/// frames, and this notice — carrying the dropped count in its message — is
/// what the consumer sees in their place.
///
/// Negative, like the other client-synthesized notice codes; TWS itself only
/// uses codes 0 and up.
///
/// On receiving this notice the stream is still live, but frames are gone:
/// reconcile the same way as after a reconnect gap.
///
/// Readers that assemble a complete result fail instead of returning rows
/// with a gap: `collect_to_end_within`, `next_batch` and what is built on
/// them (`contract_details`, account-summary snapshots) return
/// `Error::Notice` carrying this code. `collect_for` and `collect_until`
/// stop at the gap and return the rows read before it.
///
/// An async shared subscription also returns a terminal `Error::Notice`
/// when it lags while skipping an earlier reply. The dropped frames may
/// contain the end marker that separates the two replies.
///
/// - **Market data and other non-order streams** (ticks, bars, depth,
///   positions, account updates, PnL, news, contract details): bounded and
///   lossy by design — freshness beats completeness, and a feed
///   self-corrects with the next tick. Channels hold
///   `ClientBuilder::channel_capacity` frames; a consumer that lags
///   persistently should raise it or consume faster.
/// - **Orders** (`place_order`, `cancel_order`, `exercise_options`,
///   `executions`, `order_update_stream`, the open/completed-order streams):
///   `channel_capacity` can raise these channels but not shrink them, so
///   this notice there means order state was lost and the client logs it as
///   an error. Resynchronize with `open_orders()` / `executions()` before
///   acting on recorded state.
///
/// The sync client never drops: its queues are unbounded and log a warning
/// at every 10,000 unread messages instead. Both transports surface falling
/// behind; only async trades completeness for bounded memory.
pub const SUBSCRIPTION_LAG_CODE: i32 = -6;

/// Build the in-band notice for a subscription that fell behind its broadcast
/// channel and had `skipped` frames evicted, and emit the matching `warn!`.
/// The single owner of the non-order lag wording; see [`SUBSCRIPTION_LAG_CODE`].
#[cfg(feature = "async")]
pub(crate) fn subscription_lag_notice(skipped: u64) -> Notice {
    let message = format!("subscription fell behind; {skipped} frames dropped (consumer lagged broadcast channel)");
    log::warn!("{message}");
    Notice::synthesized(SUBSCRIPTION_LAG_CODE, message)
}

/// [`subscription_lag_notice`] for an order-class channel, where a gap means
/// lost order state: logged as an error, and the message says to resync.
/// The single owner of the order lag wording.
#[cfg(feature = "async")]
pub(crate) fn order_lag_notice(skipped: u64) -> Notice {
    let message = format!("order stream fell behind; {skipped} frames dropped — order state unknown, resync with open_orders() / executions()");
    log::error!("{message}");
    Notice::synthesized(SUBSCRIPTION_LAG_CODE, message)
}

/// Synthesized notice code delivered in-band on the notice stream when its
/// consumer fell behind the notice fan-out: the broadcast channel evicted the
/// oldest notices, and this notice — carrying the dropped count in its
/// message — is what the consumer sees in their place.
///
/// Negative, like the other client-synthesized notice codes; TWS itself only
/// uses codes 0 and up.
///
/// The notice stream is how a stateful consumer receives the unrouted
/// connection-status notices (1100 lost, 1101/1102 restored) it derives
/// durable conclusions from, so a silent skip is not survivable: losing a
/// 1101 voids every market-data request server-side yet leaves the client's
/// subscriptions looking healthy forever (only streams wrapped in
/// `Client::resubscribing` reopen on 1101, since the client sees it before
/// the fan-out), and losing a restoration notice
/// after a recorded 1100 holds every pending reopen forever. On receiving
/// this notice the stream's conclusions are unknown — any of them may rest
/// on notices that were dropped — so the consumer must resynchronize rather
/// than resume: treat recorded state as describing an unknown moment between
/// the eviction and now, and re-derive it (a connection-state authority
/// re-baselines its link state and re-establishes subscriptions). This is
/// the notice-stream instance of [`SUBSCRIPTION_LAG_CODE`], closing the
/// step-1 leftover of #779. The sync
/// notice fan-out is unbounded and cannot lag; it logs a warning at every
/// 10,000 unread notices instead.
pub const NOTICE_STREAM_LAG_CODE: i32 = -7;

/// Build the in-band notice delivered when the notice stream's consumer fell
/// behind the notice fan-out and `skipped` notices were evicted, and emit the
/// matching `warn!`. The single owner of the notice-stream lag wording; see
/// [`NOTICE_STREAM_LAG_CODE`].
#[cfg(feature = "async")]
pub(crate) fn notice_stream_lag_notice(skipped: u64) -> Notice {
    let message = format!("notice stream fell behind; {skipped} notices dropped (consumer lagged the notice fan-out)");
    log::warn!("{message}");
    Notice::synthesized(NOTICE_STREAM_LAG_CODE, message)
}

/// Synthesized notice code published to the notice stream (sync and async)
/// after the transport finishes reconnecting its socket to TWS/Gateway: a new
/// connection whose server-side state starts empty, so every request
/// subscription made on the previous connection is gone, and unrouted-notice
/// state — notably the 1100/1101/1102 connection-status sequence — describes
/// the previous connection only.
///
/// Negative, like the other client-synthesized notice codes; TWS itself only
/// uses codes 0 and up.
///
/// TWS never frames this event itself: 1101/1102 announce the restoration
/// *transition* to clients connected at that moment and are not replayed to a
/// client that connects afterwards, so a consumer that recorded 1100 ("TWS
/// lost its IB-server link") before a socket drop cannot learn from the new
/// connection that the link is back. On receiving this notice, treat every
/// fact gathered from the previous connection as describing that connection
/// alone: re-establish what the new session must provide (resubscribe
/// requests), and reset connection-state conclusions — a recorded 1100 — to
/// the fresh-connection baseline a new client starts from, then let the new
/// connection's own notices re-derive the link state. The market data type
/// set with `switch_market_data_type` needs no action: the reconnect re-sends
/// it before this notice.
///
/// Two streams also deliver it in-band, as a
/// [`SubscriptionItem::Notice`](crate::subscriptions::SubscriptionItem::Notice):
/// `Client::resubscribing`, before the first item of each subscription it
/// reopens, and `Client::order_update_stream`, once per reconnect, since that
/// stream survives the reconnect but misses the updates TWS sent during it.
///
/// Published once the reconnected session is live: the channel reset runs
/// before the reconnect, so a consumer may resubscribe from inside its handler
/// and land on the new session without racing either. Like the lag codes it
/// classifies as [`NoticeCategory::ClientSynthesized`], so [`Notice::is_error`]
/// is false; match the constant to tell it from them.
pub const TRANSPORT_RECONNECT_CODE: i32 = -8;

/// Build the [`TRANSPORT_RECONNECT_CODE`] notice. Emits no log line: the
/// transport already logs the reconnect. The single owner of the wording.
pub(crate) fn transport_reconnect_notice() -> Notice {
    Notice::synthesized(
        TRANSPORT_RECONNECT_CODE,
        "transport reconnected to TWS/Gateway; this is a new connection whose server-side state starts empty, so every request subscription from the previous connection is gone".to_string(),
    )
}

/// Build the in-band [`TRANSPORT_RECONNECT_CODE`] notice `Client::resubscribing`
/// yields before a resubscribed stream's first item.
pub(crate) fn resubscribed_notice() -> Notice {
    Notice::synthesized(
        TRANSPORT_RECONNECT_CODE,
        "resubscribed after a transport reconnect; data from the outage is missing and the new subscription may repeat its initial state".to_string(),
    )
}

/// Build the in-band [`TRANSPORT_RECONNECT_CODE`] notice the order-update
/// stream yields once the transport has reconnected.
pub(crate) fn order_update_gap_notice() -> Notice {
    Notice::synthesized(
        TRANSPORT_RECONNECT_CODE,
        "transport reconnected; order updates TWS sent during the outage are missing, so rebuild order state from open_orders, completed_orders and executions".to_string(),
    )
}

/// Typed classification of a [`Notice`] by TWS error-code range.
///
/// Returned by [`Notice::category`]. Forms a disjoint partition over all
/// possible notices; when classifications overlap on the wire, the classifier
/// resolves overlap by **precedence**:
///
/// 1. [`UnhandledFrame`](Self::UnhandledFrame) — [`HANDSHAKE_UNKNOWN_FRAME_CODE`],
///    [`HANDSHAKE_DECODE_FAILURE_CODE`] and [`UNKNOWN_MESSAGE_TYPE_CODE`].
/// 2. [`ClientSynthesized`](Self::ClientSynthesized) — any other negative code.
/// 3. [`Cancellation`](Self::Cancellation) — exact code 202.
/// 4. [`DataAdvisory`](Self::DataAdvisory) — [`DATA_ADVISORY_CODES`]. Ahead of
///    the ranges: 317 is inside [`ORDER_REJECTION_CODE_RANGE`] and 2188 inside
///    [`WARNING_CODE_RANGE`].
/// 5. [`Warning`](Self::Warning) — [`WARNING_CODE_RANGE`], code 399 with a `Warning:`
///    line, code 10349 (order TIF set from the order preset), or code 0 (a frame
///    whose `error_code` field was absent on the wire).
/// 6. [`SystemMessage`](Self::SystemMessage) — [`SYSTEM_MESSAGE_CODES`]: 1100, 1101, 1102,
///    1104, 1300.
/// 7. [`RequestError`](Self::RequestError) — [`REQUEST_ERROR_CODES`]. Ahead of
///    [`ORDER_REJECTION_CODE_RANGE`], which they sit inside.
/// 8. Order codes outside the band, each verified live:
///    [`OrderRejection`](Self::OrderRejection) for 103, 110, 461, 10244, 10311 and 10317;
///    [`OrderChangeRejection`](Self::OrderChangeRejection) for 104, 105, 10067,
///    10147, 10148, 10241 and 10242.
/// 9. [`OrderRejection`](Self::OrderRejection) — [`ORDER_REJECTION_CODE_RANGE`],
///    excluding the cases above.
/// 10. [`Error`](Self::Error) — everything else.
///
/// Each `Notice::is_*` category predicate ([`Notice::is_cancellation`],
/// [`Notice::is_warning`], ...) is `category() == X` for its variant `X`, so the
/// predicates are disjoint too. `Error`, `UnhandledFrame` and `ClientSynthesized`
/// have no predicate of their own; [`Notice::is_client_synthesized`] covers the
/// last two.
///
/// Marked `#[non_exhaustive]` so IBKR can introduce new code ranges without a
/// breaking release.
///
/// # Examples
///
/// ```no_run
/// use ibapi::{Notice, NoticeCategory};
/// # let notice: Notice = unimplemented!();
/// match notice.category() {
///     NoticeCategory::OrderRejection => eprintln!("rejected: {}", notice),
///     NoticeCategory::RequestError   => eprintln!("failed: {}",   notice),
///     NoticeCategory::Warning        => eprintln!("warn: {}",     notice),
///     NoticeCategory::Error          => eprintln!("error: {}",    notice),
///     NoticeCategory::UnhandledFrame => eprintln!("dropped frame: {}", notice),
///     _ => {}
/// }
/// ```
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoticeCategory {
    /// Order cancellation confirmation (exact code 202).
    Cancellation,
    /// Informational warning ([`WARNING_CODE_RANGE`], code 399 with a `Warning:`
    /// line, code 165 "Historical Market Data Service query message", code 10349 "Order
    /// TIF was set to DAY based on order preset", or code 0 — a code-less frame).
    Warning,
    /// Connectivity / system status (codes 1100, 1101, 1102, 1104, 1300).
    SystemMessage,
    /// TWS rejected an order request ([`ORDER_REJECTION_CODE_RANGE`] excluding the
    /// cases above it in the precedence chain, and 103, 110, 461, 10244, 10311, 10317).
    ///
    /// For a new order, TWS created no order. For a modify of a working order, TWS
    /// rejected the modification only: the order goes on working with its previous
    /// terms and status (live: 201 for an off-tick price and for
    /// margin, 321 for a zero size; `docs/wire-facts/orders.md#refused-modifies-leave-the-order-working`).
    /// Only the caller knows which request the order id answers, so check for a status
    /// already seen for the order before treating it as gone.
    OrderRejection,
    /// TWS refused a request to cancel or modify an existing order, and the request
    /// changed nothing. The order keeps the state it had: still working (105, 10067,
    /// 10241, 10242), finished (104, 10148), or not found (10147): never created, and,
    /// as a contributor saw on paper Gateway (server 226), an order cancelled or filled on an
    /// earlier connection, cancelled from a new one. Its statuses, or `open_orders`, tell
    /// which.
    ///
    /// 10242 arrives with request id 0, not the order id
    /// (`docs/wire-facts/orders.md#refused-modifies-leave-the-order-working`). 161 is
    /// not in this category: one live cancel drew it after it ended the order.
    OrderChangeRejection,
    /// A request other than an order failed ([`REQUEST_ERROR_CODES`]): market
    /// data, depth, historical data, scanner, session setup. Terminal.
    RequestError,
    /// Data advisory ([`DATA_ADVISORY_CODES`]): the request is not rejected and
    /// data follows — a fallback, a partial entitlement, or a depth-book reset.
    /// Informational.
    DataAdvisory,
    /// Any other error code.
    Error,
    /// Raised by this client, not TWS, about its own state: any negative code
    /// other than the [`UnhandledFrame`](Self::UnhandledFrame) codes
    /// ([`TRANSPORT_RECONNECT_CODE`], [`SUBSCRIPTION_LAG_CODE`],
    /// [`NOTICE_STREAM_LAG_CODE`]). TWS uses codes 0 and up. Informational: a
    /// stream delivers them as notices and goes on, except that readers which
    /// assemble a complete result fail with [`SUBSCRIPTION_LAG_CODE`] as
    /// `Err(Error::Notice)`; see that constant. Match the code to tell them apart.
    ClientSynthesized,
    /// Raised by this client, not TWS, for a frame it could not handle and
    /// dropped: [`HANDSHAKE_UNKNOWN_FRAME_CODE`], [`HANDSHAKE_DECODE_FAILURE_CODE`]
    /// and [`UNKNOWN_MESSAGE_TYPE_CODE`], the main sign of a desynchronized stream.
    /// An error: [`Notice::is_error`] is true. These arrive on the notice stream,
    /// not on a request's subscription.
    UnhandledFrame,
}

/// Connectivity sub-state of a data-farm notice within [`WARNING_CODE_RANGE`].
///
/// Returned by [`Notice::connectivity_status`] (and [`ConnectivityStatus::from_code`]
/// for a raw code) for the data-farm status codes; `None` for every other notice.
/// Lets reconnect/health logic tell "farm came back online" from "farm went
/// inactive" without re-parsing codes. Additive to [`NoticeCategory`], which still
/// classifies all of [`WARNING_CODE_RANGE`] as [`NoticeCategory::Warning`]
/// (bar the advisory 2188).
///
/// The code→state vocabulary follows IB's published Message Codes table:
///
/// | State | Codes | Wire meaning |
/// |---|---|---|
/// | [`Ok`](Self::Ok) | 2104, 2106, 2158 | …data farm connection is OK |
/// | [`Broken`](Self::Broken) | 2103, 2105, 2157 | …data farm connection is broken |
/// | [`Inactive`](Self::Inactive) | 2107, 2108 | …connection is inactive but should be available upon demand |
/// | [`Connecting`](Self::Connecting) | 2119 | …data farm is connecting |
///
/// The variant set is closed: an unrecognized code classifies as `None`
/// (via [`ConnectivityStatus::from_code`]), not a new variant — so callers can
/// match exhaustively and handle unknowns through the `Option`.
///
/// # Examples
///
/// ```no_run
/// use ibapi::{Notice, ConnectivityStatus};
/// # let notice: Notice = unimplemented!();
/// match notice.connectivity_status() {
///     Some(ConnectivityStatus::Ok)         => {/* farm healthy */}
///     Some(ConnectivityStatus::Broken)     => {/* link down */}
///     Some(ConnectivityStatus::Inactive)   => {/* dormant, available on demand */}
///     Some(ConnectivityStatus::Connecting) => {/* reconnecting */}
///     None => {/* not a data-farm notice */}
/// }
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ConnectivityStatus {
    /// Data-farm connection is OK.
    Ok,
    /// Data-farm connection is broken.
    Broken,
    /// Connection inactive but available upon demand.
    Inactive,
    /// Connection is in the process of connecting.
    Connecting,
}

impl ConnectivityStatus {
    /// Classify a raw TWS error code into a data-farm connectivity sub-state.
    ///
    /// Returns `Some(..)` for the data-farm status codes inside
    /// [`WARNING_CODE_RANGE`]; `None` for every other code. Use this when you
    /// hold a raw code; use [`Notice::connectivity_status`] when you hold a
    /// [`Notice`].
    ///
    /// # Examples
    ///
    /// ```
    /// use ibapi::ConnectivityStatus;
    /// assert_eq!(ConnectivityStatus::from_code(2104), Some(ConnectivityStatus::Ok));
    /// assert_eq!(ConnectivityStatus::from_code(2105), Some(ConnectivityStatus::Broken));
    /// assert_eq!(ConnectivityStatus::from_code(500), None);
    /// ```
    pub fn from_code(code: i32) -> Option<ConnectivityStatus> {
        farm_entry(code).map(|(_, status)| status)
    }
}

/// Which data farm a data-farm notice is about, by its code.
///
/// | Kind | Codes | Wire text |
/// |---|---|---|
/// | [`MarketData`](Self::MarketData) | 2103, 2104, 2108, 2119 | Market data farm … |
/// | [`HistoricalData`](Self::HistoricalData) | 2105, 2106, 2107 | HMDS data farm … |
/// | [`SecurityDefinition`](Self::SecurityDefinition) | 2157, 2158 | Sec-def data farm … |
///
/// The codes are those of [`ConnectivityStatus`], so a notice has a kind exactly
/// when it has a status.
///
/// The variant set is closed: an unrecognized code classifies as `None` (via
/// [`DataFarmKind::from_code`]), not a new variant, so callers can match
/// exhaustively and handle unknowns through the `Option`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DataFarmKind {
    /// Live market data (`usfarm`, `usopt`, `cashfarm`, ...).
    MarketData,
    /// Historical market data, IB's HMDS (`ushmds`, ...).
    HistoricalData,
    /// Security definitions: contract details and option chains (`secdefnj`, ...).
    SecurityDefinition,
}

impl DataFarmKind {
    /// The farm kind a data-farm status code reports on; `None` for every other code.
    ///
    /// # Examples
    ///
    /// ```
    /// use ibapi::DataFarmKind;
    /// assert_eq!(DataFarmKind::from_code(2104), Some(DataFarmKind::MarketData));
    /// assert_eq!(DataFarmKind::from_code(2105), Some(DataFarmKind::HistoricalData));
    /// assert_eq!(DataFarmKind::from_code(500), None);
    /// ```
    pub fn from_code(code: i32) -> Option<DataFarmKind> {
        farm_entry(code).map(|(kind, _)| kind)
    }
}

/// The data farm a notice reports on and its state, from [`Notice::data_farm`].
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct DataFarm {
    /// The farm's kind, from the notice code.
    pub kind: DataFarmKind,
    /// The farm's connectivity state, from the notice code; the same value as
    /// [`Notice::connectivity_status`].
    pub status: ConnectivityStatus,
    /// The farm's name, parsed from the message text: `usfarm` in
    /// "Market data farm connection is OK:usfarm" or in "…available upon
    /// demand.usfarm" (the inactive shape, 2107 and 2108). `None` when the
    /// message names none. Best-effort: TWS carries the name only in free text.
    pub name: Option<String>,
}

/// What a notice says about a cancel of an order, from [`Notice::cancel_reply`].
///
/// One notice cannot always say what became of the order. Combine it with the
/// order's status updates (`order_status_stream`, or the `cancel_order`
/// subscription, which delivers both): a Cancelled status is what ends an
/// order. Each reply arrives with the order id as its request id, and a reply to
/// one cancel can reach the subscription of another cancel of the same order.
/// `discarded` and the 10148 state are read from TWS's English text; a TWS set
/// to another language was not probed. The variants cite
/// `docs/wire-facts/orders.md`; `docs/state-machines.md` lists them with their
/// evidence.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum CancelReply {
    /// 202 "Order Canceled - reason:...": TWS reports the order cancelled, with
    /// a Cancelled status in the same millisecond. It says nothing of who asked
    /// for it. `discarded` is set when the reason says TWS discarded the order
    /// rather than cancel it at the exchange: a held order (`transmit` false),
    /// or one TWS discarded (461, 10311, a VOL order). A working order's cancel
    /// draws an empty reason (`#held-orders-listings-cancel-sequence-other-clients-release`,
    /// `#161-after-a-discard-and-a-cancel-while-one-is-in-flight`,
    /// `#orders-tws-discards-461-and-10311`).
    Cancelled {
        /// The reason names a discard.
        discarded: bool,
    },
    /// 10147 "OrderId 52 that needs to be cancelled is not found.": TWS does
    /// not know the order for this client id. On TWS it answered ids never
    /// sent, orders rejected at entry (110, 10244), orders TWS never created
    /// during an outage, and, in one run, a held order that another client id
    /// placed; another client id's working order is not probed. A cancelled order
    /// cancelled again from a new connection drew 10148 on TWS, not 10147; a
    /// contributor saw 10147 for that on paper Gateway, and the filled case is
    /// not probed (`#cancel-refusals`, `#orders-tws-names-in-1104`,
    /// `#cancel-from-a-new-connection-of-an-order-finished-on-an-earlier-one`).
    /// On Gateway, read the order lists before treating the order as never
    /// created.
    NotFound,
    /// 10148 "OrderId 1 that needs to be cancelled cannot be cancelled, state:
    /// Filled.": the order is in a state TWS cancels nothing in, and keeps it.
    /// `state` is the state the text names: `Filled` or `Cancelled` for a
    /// finished order, also from a new connection on TWS, and `PendingCancel`
    /// for an order with a cancel in flight, which a second cancel 1 ms after
    /// the first drew, or with an earlier cancel TWS left unanswered, which can
    /// later go back to working (`#cancel-refusals`,
    /// `#161-after-a-discard-and-a-cancel-while-one-is-in-flight`,
    /// `#ext_operator-and-manual_order_indicator-on-orders-and-cancels`).
    /// `None` when the text names no state.
    InState {
        /// The order's state, from the message text.
        state: Option<OrderStatusKind>,
    },
    /// 161 "Cancel attempted when order is not in a cancellable state.":
    /// inconclusive by itself. The rule: when a Cancelled status and a 202 came
    /// before it on the same order, in the same millisecond, the cancel ended
    /// the order (a held order's discard); otherwise the order did not change,
    /// as for a global cancel of a PendingCancel order. A working order's cancel
    /// draws Cancelled and 202 and no 161
    /// (`#held-orders-listings-cancel-sequence-other-clients-release`,
    /// `#161-after-a-discard-and-a-cancel-while-one-is-in-flight`,
    /// `#ext_operator-and-manual_order_indicator-on-orders-and-cancels`).
    ///
    /// A handler that keeps only the last notice gets this wrong: it takes the
    /// Cancelled status, then the 161 that follows in the same millisecond, and
    /// loses the cancel. Let a Cancelled status or a 202 decide, and a 161 never
    /// undo them:
    ///
    /// ```
    /// use ibapi::CancelReply;
    ///
    /// #[derive(Debug, PartialEq)]
    /// enum Order { Working, Ended }
    ///
    /// fn on_reply(order: Order, reply: CancelReply) -> Order {
    ///     match reply {
    ///         CancelReply::Cancelled { .. } => Order::Ended,
    ///         // A 161, like any other reply, leaves the order as it was.
    ///         _ => order,
    ///     }
    /// }
    ///
    /// // A held order's cancel: 202, then 161 in the same millisecond.
    /// let order = on_reply(Order::Working, CancelReply::Cancelled { discarded: true });
    /// assert_eq!(on_reply(order, CancelReply::Inconclusive), Order::Ended);
    /// // A 161 alone leaves the order as it was.
    /// assert_eq!(on_reply(Order::Working, CancelReply::Inconclusive), Order::Working);
    /// ```
    Inconclusive,
    /// 10363 "Non-ASCII symbol in field CancelOrderRequest.orderCancel...":
    /// TWS refused the cancel request for a field it carried, and the order
    /// keeps working (`#ext_operator-and-manual_order_indicator-on-orders-and-cancels`).
    /// A 10363 about an order request is not a cancel reply.
    Refused,
}

impl From<&ResponseMessage> for Notice {
    /// Build a Notice from a protobuf Error frame; at floor 213 every Error
    /// payload arrives proto-encoded. Returns `Notice::from(DecodedError::default())`
    /// (empty / code 0) if the proto bytes are absent or undecodable.
    fn from(message: &ResponseMessage) -> Notice {
        let payload = message
            .raw_bytes()
            .and_then(crate::transport::routing::decode_error_envelope)
            .unwrap_or_default();
        Notice::from(payload)
    }
}

impl Notice {
    /// Build a client-synthesized notice with no wire timestamp and no
    /// advanced-order-reject JSON. Used by the client-side observability
    /// codes (see [`HANDSHAKE_UNKNOWN_FRAME_CODE`],
    /// [`HANDSHAKE_DECODE_FAILURE_CODE`], [`UNKNOWN_MESSAGE_TYPE_CODE`],
    /// [`SUBSCRIPTION_LAG_CODE`], [`NOTICE_STREAM_LAG_CODE`],
    /// [`TRANSPORT_RECONNECT_CODE`]).
    pub(crate) fn synthesized(code: i32, message: String) -> Notice {
        Notice {
            request_id: None,
            code,
            message,
            error_time: None,
            advanced_order_reject_json: String::new(),
        }
    }

    /// Returns `true` if this notice indicates an order was cancelled (code 202).
    ///
    /// Code 202 is sent by TWS to confirm an order cancellation. This is an
    /// informational message, not an error.
    pub fn is_cancellation(&self) -> bool {
        self.category() == NoticeCategory::Cancellation
    }

    /// Returns `true` if this is a warning message.
    ///
    /// Warnings are [`WARNING_CODE_RANGE`], code 399 with a `Warning:` line, code
    /// 10349 (order TIF set from the order preset), and code 0 — a frame whose
    /// `error_code` field was absent on the wire, which
    /// IB Gateway sends for informational notices. Same as
    /// `category() == NoticeCategory::Warning`.
    pub fn is_warning(&self) -> bool {
        self.category() == NoticeCategory::Warning
    }

    /// Returns `true` if this is a system/connectivity message (codes 1100-1102, 1104, 1300).
    ///
    /// System messages indicate connectivity status changes:
    /// - 1100: Connectivity between IB and TWS lost
    /// - 1101: Connectivity restored, market data lost (resubscribe needed)
    /// - 1102: Connectivity restored, market data maintained
    /// - 1104: Orders TWS has not created yet, sent with 1100; see [`Notice::pending_order_ids`]
    /// - 1300: Socket port reset during active connection
    pub fn is_system_message(&self) -> bool {
        self.category() == NoticeCategory::SystemMessage
    }

    /// Returns `true` if this is a data advisory ([`DATA_ADVISORY_CODES`]).
    ///
    /// Data advisories reject nothing: the request stands and data follows —
    /// a fallback, a partial entitlement, or a depth-book reset. The
    /// subscription stays open and the notice is informational, not an error.
    /// This does not guarantee that every requested field will arrive.
    pub fn is_data_advisory(&self) -> bool {
        self.category() == NoticeCategory::DataAdvisory
    }

    /// Returns `true` if this is an informational notice (not an error).
    ///
    /// Informational notices include cancellation confirmations, warnings,
    /// system/connectivity messages, data advisories, and the client-synthesized
    /// notices in [`NoticeCategory::ClientSynthesized`].
    pub fn is_informational(&self) -> bool {
        is_informational_code(self.code, &self.message)
    }

    /// Returns `true` if this is an error requiring attention.
    ///
    /// Returns `false` for informational messages like cancellation confirmations,
    /// warnings, and system messages.
    pub fn is_error(&self) -> bool {
        !self.is_informational()
    }

    /// Returns `true` if this notice is an order rejection
    /// ([`NoticeCategory::OrderRejection`]).
    ///
    /// On a modify of a working order, it rejects the modification only and the
    /// order goes on working; see [`NoticeCategory::OrderRejection`].
    ///
    /// # Examples
    ///
    /// ```no_run
    /// use ibapi::Notice;
    /// # let notice: Notice = unimplemented!();
    /// if notice.is_order_rejection() {
    ///     eprintln!("rejection: {}", notice);
    /// }
    /// ```
    pub fn is_order_rejection(&self) -> bool {
        self.category() == NoticeCategory::OrderRejection
    }

    /// Returns `true` if TWS refused a cancel or modify of an order and the
    /// request changed nothing ([`NoticeCategory::OrderChangeRejection`]).
    ///
    /// The order keeps whatever state it had, which may be working, finished, or
    /// never created; do not treat it as ended on this notice alone.
    ///
    /// # Examples
    ///
    /// ```
    /// use ibapi::Notice;
    ///
    /// let notice = Notice {
    ///     request_id: Some(7),
    ///     code: 10148,
    ///     message: "OrderId 7 that needs to be cancelled cannot be cancelled, state: Filled.".into(),
    ///     error_time: None,
    ///     advanced_order_reject_json: String::new(),
    /// };
    /// assert!(notice.is_order_change_rejection());
    /// assert!(!notice.is_order_rejection());
    /// ```
    pub fn is_order_change_rejection(&self) -> bool {
        self.category() == NoticeCategory::OrderChangeRejection
    }

    /// Returns `true` if a request other than an order failed
    /// ([`REQUEST_ERROR_CODES`], [`NoticeCategory::RequestError`]).
    ///
    /// # Examples
    ///
    /// ```no_run
    /// use ibapi::Notice;
    /// # let notice: Notice = unimplemented!();
    /// if notice.is_request_error() {
    ///     eprintln!("request failed: {}", notice);
    /// }
    /// ```
    pub fn is_request_error(&self) -> bool {
        self.category() == NoticeCategory::RequestError
    }

    /// Returns `true` if this notice was synthesized client-side during the
    /// connection handshake — i.e. carries either
    /// [`HANDSHAKE_UNKNOWN_FRAME_CODE`] (a recognized `IncomingMessages` kind with no
    /// typed `StartupMessage` variant) or [`HANDSHAKE_DECODE_FAILURE_CODE`]
    /// (a typed decoder failed on a known kind).
    ///
    /// Subscribers to [`Client::notice_stream`](crate::Client::notice_stream)
    /// can use this to log + investigate without conflating with TWS-emitted
    /// notices.
    ///
    /// # Examples
    ///
    /// ```no_run
    /// use ibapi::Notice;
    /// # let notice: Notice = unimplemented!();
    /// if notice.is_handshake_synthetic() {
    ///     eprintln!("handshake observability: code={} {}", notice.code, notice);
    /// }
    /// ```
    pub fn is_handshake_synthetic(&self) -> bool {
        self.code == HANDSHAKE_UNKNOWN_FRAME_CODE || self.code == HANDSHAKE_DECODE_FAILURE_CODE
    }

    /// Returns `true` if rust-ibapi synthesized this notice rather than
    /// receiving it from TWS: any negative code. TWS uses codes 0 and up.
    ///
    /// Covers [`HANDSHAKE_UNKNOWN_FRAME_CODE`], [`HANDSHAKE_DECODE_FAILURE_CODE`],
    /// [`UNKNOWN_MESSAGE_TYPE_CODE`], [`SUBSCRIPTION_LAG_CODE`],
    /// [`NOTICE_STREAM_LAG_CODE`] and [`TRANSPORT_RECONNECT_CODE`], and any
    /// code added later: [`NoticeCategory::ClientSynthesized`] and
    /// [`NoticeCategory::UnhandledFrame`].
    ///
    /// # Examples
    ///
    /// ```no_run
    /// use ibapi::Notice;
    /// # let notice: Notice = unimplemented!();
    /// if notice.is_client_synthesized() {
    ///     eprintln!("client-side condition: code={} {}", notice.code, notice);
    /// }
    /// ```
    pub fn is_client_synthesized(&self) -> bool {
        self.code < 0
    }

    /// Classify this notice into a disjoint [`NoticeCategory`].
    ///
    /// See [`NoticeCategory`] for the precedence chain.
    ///
    /// # Examples
    ///
    /// ```no_run
    /// use ibapi::{Notice, NoticeCategory};
    /// # let notice: Notice = unimplemented!();
    /// let kind = match notice.category() {
    ///     NoticeCategory::Cancellation
    ///     | NoticeCategory::Warning
    ///     | NoticeCategory::DataAdvisory
    ///     | NoticeCategory::SystemMessage
    ///     | NoticeCategory::ClientSynthesized => "informational",
    ///     NoticeCategory::RequestError
    ///     | NoticeCategory::OrderRejection
    ///     | NoticeCategory::OrderChangeRejection
    ///     | NoticeCategory::Error
    ///     | NoticeCategory::UnhandledFrame => "error",
    ///     _ => "unknown",
    /// };
    /// # let _ = kind;
    /// ```
    pub fn category(&self) -> NoticeCategory {
        classify(self.code, &self.message)
    }

    /// Classify the data-farm connectivity sub-state of this notice.
    ///
    /// Returns `Some(..)` for the data-farm status codes inside
    /// [`WARNING_CODE_RANGE`]; `None` for every other notice. Additive to
    /// [`Notice::category`], which still classifies the farm codes as
    /// [`NoticeCategory::Warning`]. Thin wrapper over
    /// [`ConnectivityStatus::from_code`].
    ///
    /// # Examples
    ///
    /// ```no_run
    /// use ibapi::{Notice, ConnectivityStatus};
    /// # let notice: Notice = unimplemented!();
    /// if notice.connectivity_status() == Some(ConnectivityStatus::Broken) {
    ///     eprintln!("data farm down: {notice}");
    /// }
    /// ```
    pub fn connectivity_status(&self) -> Option<ConnectivityStatus> {
        ConnectivityStatus::from_code(self.code)
    }

    /// The data farm this notice reports on: its kind, connectivity state and
    /// name, so a caller can track each farm separately; `None` for a notice that
    /// is not about a data farm.
    ///
    /// # Examples
    ///
    /// ```no_run
    /// use ibapi::{ConnectivityStatus, DataFarm, DataFarmKind, Notice};
    /// # let notice: Notice = unimplemented!();
    /// if let Some(DataFarm { kind: DataFarmKind::MarketData, status: ConnectivityStatus::Ok, name }) = notice.data_farm() {
    ///     println!("market data farm {name:?} is back");
    /// }
    /// ```
    pub fn data_farm(&self) -> Option<DataFarm> {
        let (kind, status) = farm_entry(self.code)?;
        let name = self
            .message
            .rsplit_once(':')
            .or_else(|| self.message.rsplit_once(FARM_INACTIVE_NAME_SEPARATOR))
            .map(|(_, name)| name.trim())
            .filter(|name| !name.is_empty())
            .map(str::to_owned);
        Some(DataFarm { kind, status, name })
    }

    /// Returns the order ids a 1104 notice names, as in "Pending to create 2 orders: 55, 57".
    /// Returns `None` for another notice, an empty list, or an invalid entry.
    ///
    /// TWS sends 1104 with request id -1 alongside a 1100 (connectivity lost), and again as
    /// the list grows. In paper-account probes, named orders placed before 1100 received
    /// no further status, were absent from open orders, and returned 10147 on cancellation.
    /// An order placed just after the 1100 was later rejected with 200 on its own id
    /// (`docs/wire-facts/orders.md#orders-tws-names-in-1104`).
    ///
    /// After connectivity returns, reconcile each named order with open orders, completed
    /// orders, executions, and order status updates before deciding whether it is safe to retry.
    ///
    /// Besides the notice stream, the client delivers a request-less 1104 to the `place_order`
    /// subscription and `order_status_stream`s of each order it names, and once to
    /// `order_update_stream`, as a
    /// [`SubscriptionItem::Notice`](crate::subscriptions::SubscriptionItem) that ends none of
    /// them; `wait_for_fill` returns
    /// [`OrderOutcome::PendingCreation`](crate::orders::OrderOutcome::PendingCreation). It is a [`NoticeCategory::SystemMessage`], so it does not fail requests in
    /// flight.
    ///
    /// The ids come from the message text, which TWS writes in English on the paper account
    /// probed. A TWS set to another language was not probed; a message this method cannot read
    /// gives `None`.
    ///
    /// # Examples
    ///
    /// ```
    /// use ibapi::{Notice, ORDER_CREATION_PENDING_CODE};
    ///
    /// let notice = Notice {
    ///     request_id: None,
    ///     code: ORDER_CREATION_PENDING_CODE,
    ///     message: "Pending to create 2 orders: 55, 57".into(),
    ///     error_time: None,
    ///     advanced_order_reject_json: String::new(),
    /// };
    /// assert_eq!(notice.pending_order_ids(), Some(vec![55, 57]));
    /// ```
    pub fn pending_order_ids(&self) -> Option<Vec<i32>> {
        if self.code != ORDER_CREATION_PENDING_CODE {
            return None;
        }
        let (_, ids) = self.message.rsplit_once(':')?;
        let ids = ids.trim();
        ids.strip_suffix(',').unwrap_or(ids).split(',').map(|id| id.trim().parse().ok()).collect()
    }

    /// What this notice says about a cancel of an order: 202 (cancelled), 10147
    /// (not found), 10148 (in a state it cannot be cancelled in, which the text
    /// names), 161 (inconclusive by itself) or 10363 on a cancel request (the
    /// cancel refused); `None` for every other notice. See [`CancelReply`] for
    /// what each says and what to combine it with.
    ///
    /// # Examples
    ///
    /// ```
    /// use ibapi::orders::OrderStatusKind;
    /// use ibapi::{CancelReply, Notice};
    ///
    /// let notice = Notice {
    ///     request_id: Some(7),
    ///     code: 10148,
    ///     message: "OrderId 7 that needs to be cancelled cannot be cancelled, state: Filled.".into(),
    ///     error_time: None,
    ///     advanced_order_reject_json: String::new(),
    /// };
    /// match notice.cancel_reply() {
    ///     Some(CancelReply::InState { state: Some(OrderStatusKind::Filled) }) => println!("order 7 is filled"),
    ///     Some(CancelReply::Inconclusive) => println!("wait for a Cancelled status, or read the order lists"),
    ///     Some(reply) => println!("{reply:?}"),
    ///     None => println!("not about a cancel"),
    /// }
    /// ```
    pub fn cancel_reply(&self) -> Option<CancelReply> {
        match self.code {
            ORDER_CANCELLED_CODE => Some(CancelReply::Cancelled {
                discarded: self
                    .message
                    .split_once("reason:")
                    .is_some_and(|(_, reason)| reason.to_lowercase().contains("discarded")),
            }),
            10147 => Some(CancelReply::NotFound),
            10148 => {
                let state = self
                    .message
                    .split_once("state:")
                    .and_then(|(_, rest)| rest.split_whitespace().next())
                    .map(|state| state.trim_end_matches(['.', ',']))
                    .filter(|state| !state.is_empty())
                    .and_then(|state| state.parse().ok());
                Some(CancelReply::InState { state })
            }
            161 => Some(CancelReply::Inconclusive),
            10363 if self.message.contains("CancelOrderRequest") => Some(CancelReply::Refused),
            _ => None,
        }
    }

    /// Log severity for this notice, derived from [`Notice::category`] so that
    /// every code in a category logs alike regardless of which numeric band it
    /// sits in.
    ///
    /// Informational categories log at `warn` (the caller may want to act:
    /// a fallback engaged, a book must be cleared), with three exceptions at
    /// `info`: the cancellation confirmation, data-farm notices that need no
    /// action, and 165 (an HMDS query report). A farm that is
    /// OK, `Inactive` ("…available upon demand") or `Connecting` is routine on
    /// nearly every connect; only `Broken` warns.
    /// System connectivity codes are graded by how much they matter: 1102
    /// (restored, data maintained) → info; 1101 (restored, data lost —
    /// resubscribe required) → warn; 1100 (connectivity lost) and 1300 (socket
    /// reset) → error. Request errors, order rejections, refused order changes,
    /// errors and unhandled frames log at `error`.
    fn log_level(&self) -> log::Level {
        use log::Level;
        match self.category() {
            NoticeCategory::Cancellation => Level::Info,
            NoticeCategory::Warning
                if matches!(
                    self.connectivity_status(),
                    Some(ConnectivityStatus::Ok | ConnectivityStatus::Inactive | ConnectivityStatus::Connecting)
                ) =>
            {
                Level::Info
            }
            NoticeCategory::Warning if self.code == HMDS_QUERY_MESSAGE_CODE => Level::Info,
            NoticeCategory::Warning | NoticeCategory::DataAdvisory | NoticeCategory::ClientSynthesized => Level::Warn,
            NoticeCategory::SystemMessage => match self.code {
                CONNECTIVITY_RESTORED_DATA_MAINTAINED_CODE => Level::Info,
                CONNECTIVITY_RESTORED_DATA_LOST_CODE => Level::Warn,
                _ => Level::Error,
            },
            NoticeCategory::RequestError
            | NoticeCategory::OrderRejection
            | NoticeCategory::OrderChangeRejection
            | NoticeCategory::Error
            | NoticeCategory::UnhandledFrame => Level::Error,
        }
    }

    /// Log this notice at [`Notice::log_level`].
    pub(crate) fn log(&self) {
        log::log!(self.log_level(), "{self}");
    }
}

impl Display for Notice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "[{}] {}", self.code, self.message)
    }
}

impl From<crate::transport::routing::DecodedError> for Notice {
    /// Build a Notice from a dispatcher-decoded error payload, moving the
    /// `error_message` and `advanced_order_reject_json` strings and converting
    /// `error_time` (millis-since-epoch) to `OffsetDateTime`.
    fn from(payload: crate::transport::routing::DecodedError) -> Notice {
        let error_time = payload
            .error_time
            .and_then(|millis| OffsetDateTime::from_unix_timestamp_nanos(millis as i128 * 1_000_000).ok());
        Notice {
            request_id: (payload.request_id != crate::transport::routing::UNSPECIFIED_REQUEST_ID).then_some(payload.request_id),
            code: payload.error_code,
            message: payload.error_message,
            error_time,
            advanced_order_reject_json: payload.advanced_order_reject_json,
        }
    }
}
