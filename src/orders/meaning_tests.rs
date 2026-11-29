//! The rows of [`order_meaning`], for notices and for statuses. Each row names what it covers,
//! the meaning it gives, and its evidence. A row covers the product of its columns: every
//! combination of the values it lists, and a recording shows each value it lists in the
//! combinations the row's evidence names. A combination no row covers falls to a fallback row
//! that gives [`Unsettled`](OrderMeaning::Unsettled). The tests run every listed code and status
//! value, and a sample of unlisted codes, against every last status and pending request, and fail
//! when a combination meets no row or more than one, or when `order_meaning` differs from the
//! row. The text column holds the code's own predicate; the inputs include texts that separate
//! each predicate from its near misses.

use super::*;
use crate::common::state_machine::take_gaps;
use crate::common::test_utils::helpers::test_notice;
use crate::common::test_utils::spec_evidence;

const NAMES_1104: &str = "orders.md#orders-tws-names-in-1104";
const OUTAGE: &str = "orders.md#orders-during-an-internet-outage";
const BAND: &str = "orders.md#order-rejections-outside-the-200-399-band";
const DISCARDS: &str = "orders.md#orders-tws-discards-461-and-10311";
const MODIFYING: &str = "orders.md#modifying-an-order";
const REFUSED_MODIFIES: &str = "orders.md#refused-modifies-leave-the-order-working";
const REJECTED_201: &str = "orders.md#order-rejected-with-201-events-and-listings";
const DELTA_NEUTRAL: &str = "orders.md#adjusted_order_type-and-delta_neutral_order_type-echo";
const CANCEL_REFUSALS: &str = "orders.md#cancel-refusals";
const CANCEL_IN_FLIGHT: &str = "orders.md#161-after-a-discard-and-a-cancel-while-one-is-in-flight";
const CANCEL_REPLIES: &str = "orders.md#cancel-replies-and-a-cancel-that-races-a-fill";
const NEW_CONNECTION: &str = "orders.md#cancel-from-a-new-connection-of-an-order-finished-on-an-earlier-one";
const HELD: &str = "orders.md#held-orders-listings-cancel-sequence-other-clients-release";
const EXT_OPERATOR: &str = "orders.md#ext_operator-and-manual_order_indicator-on-orders-and-cancels";
const NON_US: &str = "orders.md#non-us-orders-outside-and-during-the-trading-session";
const EXERCISE_REPLIES: &str = "orders.md#exercise_options-replies";
const CASH_QUANTITY: &str = "orders.md#cash-quantity";
const OPTION_ACK: &str = "orders.md#option-orders-acknowledged-late";
const WHY_HELD: &str = "orders.md#why_held-values";

const ASSUMED_201_UNSETTLED: &str = "ASSUMED: A 201 for a working order with no request of the caller pending";
const ASSUMED_201_FIRST: &str = "ASSUMED: A 201 that arrives before any status for the order";
const ASSUMED_10147_STATUS: &str =
    "ASSUMED: Cancel from a new connection an order filled on an earlier one (TWS and Gateway), and on Gateway one cancelled on an earlier one";
const ASSUMED_LOCATE: &str = "ASSUMED: A 404 and a locate hold on the short sale of a hard-to-borrow stock";
const ASSUMED_135: &str = "ASSUMED: A 135 for an order id TWS does not know";
const ASSUMED_2109: &str = "ASSUMED: A 2109 for an order that outside_rth does not suit";
const ASSUMED_INACTIVE_MODIFY: &str = "ASSUMED: An Inactive status after a refused modify of a working order";

const LIBRARY_NOT_RECORDED: &str = "LIBRARY: no recording shows this combination, so it settles nothing; read the order lists";

/// The last status TWS sent, in the classes the rows tell apart.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Last {
    None,
    ApiPending,
    Working,
    PendingCancel,
    Filled,
    Cancelled,
    Inactive,
    Other,
}

/// The caller's pending request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Pend {
    None,
    Place,
    Modify,
    Cancel,
}

const ANY_LAST: &[Last] = &[
    Last::None,
    Last::ApiPending,
    Last::Working,
    Last::PendingCancel,
    Last::Filled,
    Last::Cancelled,
    Last::Inactive,
    Last::Other,
];
const NO_STATUS: &[Last] = &[Last::None];
const UNACKNOWLEDGED: &[Last] = &[Last::None, Last::ApiPending];
const WORKING: &[Last] = &[Last::Working];
const NO_STATUS_OR_WORKING: &[Last] = &[Last::None, Last::Working];

const ANY_PEND: &[Pend] = &[Pend::None, Pend::Place, Pend::Modify, Pend::Cancel];
const NO_REQUEST: &[Pend] = &[Pend::None];
const PLACE: &[Pend] = &[Pend::Place];
const MODIFY: &[Pend] = &[Pend::Modify];
const CANCEL: &[Pend] = &[Pend::Cancel];
const NONE_OR_PLACE: &[Pend] = &[Pend::None, Pend::Place];
const NONE_OR_CANCEL: &[Pend] = &[Pend::None, Pend::Cancel];
const NOT_CANCEL: &[Pend] = &[Pend::None, Pend::Place, Pend::Modify];

const KNOWN_STATES: [&str; 9] = [
    "ApiPending",
    "PendingSubmit",
    "PendingCancel",
    "PreSubmitted",
    "Submitted",
    "ApiCancelled",
    "Cancelled",
    "Filled",
    "Inactive",
];

fn warning_line(text: &str) -> bool {
    text.lines().any(|line| line.trim_start().starts_with("Warning:"))
}

fn reason(text: &str) -> Option<&str> {
    text.split_once("reason:").map(|(_, reason)| reason.trim())
}

fn reason_empty(text: &str) -> bool {
    reason(text) == Some("")
}

fn reason_discarded(text: &str) -> bool {
    reason(text).is_some_and(|reason| reason.contains("discarded"))
}

fn state_with_space(text: &str) -> Option<&str> {
    text.split_once("state: ")
        .and_then(|(_, rest)| rest.split_whitespace().next())
        .map(|word| word.trim_end_matches(['.', ',']))
}

fn state_pending_cancel(text: &str) -> bool {
    state_with_space(text) == Some("PendingCancel")
}

fn state_filled(text: &str) -> bool {
    state_with_space(text) == Some("Filled")
}

fn state_cancelled(text: &str) -> bool {
    state_with_space(text) == Some("Cancelled")
}

fn state_word(text: &str) -> Option<&str> {
    text.split_once("state:")
        .and_then(|(_, rest)| rest.split_whitespace().next())
        .map(|word| word.trim_end_matches(['.', ',']))
        .filter(|word| !word.is_empty())
}

fn state_unknown_or_missing(text: &str) -> bool {
    state_word(text).is_none_or(|word| !KNOWN_STATES.contains(&word))
}

fn about_cancel(text: &str) -> bool {
    text.contains("CancelOrderRequest")
}

enum Text {
    Any,
    When(&'static str, fn(&str) -> bool),
}

enum Which {
    /// These codes.
    Codes(&'static [i32]),
    /// Any code a row of `Codes` lists, in a context no such row covers.
    Listed,
    /// A code no row lists, of one of these categories.
    Category(&'static [NoticeCategory]),
}

enum Out {
    Is(Option<OrderMeaning>),
    /// `CancelRefused(InState)` with the state the text names, or none.
    InState,
}

struct Row {
    name: &'static str,
    which: Which,
    text: Text,
    last: &'static [Last],
    pending: &'static [Pend],
    out: Out,
    gap: bool,
    evidence: &'static [&'static str],
}

fn row(
    name: &'static str,
    which: Which,
    text: Text,
    last: &'static [Last],
    pending: &'static [Pend],
    out: Out,
    evidence: &'static [&'static str],
) -> Row {
    Row {
        name,
        which,
        text,
        last,
        pending,
        out,
        gap: false,
        evidence,
    }
}

fn is(meaning: OrderMeaning) -> Out {
    Out::Is(Some(meaning))
}

fn rejected(created: bool) -> OrderMeaning {
    OrderMeaning::Rejected { created }
}

fn modify_refused(finished: bool) -> OrderMeaning {
    OrderMeaning::ModifyRefused { finished }
}

fn cancelled(discarded: bool) -> OrderMeaning {
    OrderMeaning::Cancelled { discarded }
}

fn refused(reply: CancelReply) -> OrderMeaning {
    OrderMeaning::CancelRefused(reply)
}

fn in_state(state: Option<OrderStatusKind>) -> OrderMeaning {
    refused(CancelReply::InState { state })
}

fn working(hold: Option<Hold>) -> OrderMeaning {
    OrderMeaning::Working { hold }
}

fn rows() -> Vec<Row> {
    use Which::{Category, Codes, Listed};
    let mut rows = vec![
        row(
            "pending creation",
            Codes(&[1104]),
            Text::Any,
            UNACKNOWLEDGED,
            ANY_PEND,
            is(OrderMeaning::AwaitingCreation),
            &[NAMES_1104],
        ),
        row(
            "200 before creation",
            Codes(&[200]),
            Text::Any,
            UNACKNOWLEDGED,
            NONE_OR_PLACE,
            is(rejected(false)),
            &[OUTAGE, NAMES_1104],
        ),
        row(
            "refused at entry",
            Codes(&[110, 10244, 10317]),
            Text::Any,
            NO_STATUS,
            PLACE,
            is(rejected(false)),
            &[BAND],
        ),
        row(
            "duplicate id on a new order",
            Codes(&[103]),
            Text::Any,
            NO_STATUS,
            PLACE,
            is(rejected(false)),
            &[BAND],
        ),
        row(
            "duplicate id on a change",
            Codes(&[103]),
            Text::Any,
            NO_STATUS,
            MODIFY,
            is(modify_refused(false)),
            &[MODIFYING],
        ),
        row(
            "discarded at entry",
            Codes(&[461, 10311]),
            Text::Any,
            NO_STATUS,
            PLACE,
            is(rejected(true)),
            &[DISCARDS],
        ),
        row(
            "201 after Inactive",
            Codes(&[201]),
            Text::Any,
            &[Last::Inactive],
            NONE_OR_PLACE,
            is(rejected(true)),
            &[REJECTED_201],
        ),
        row(
            "201 or 321 on a change to a working order",
            Codes(&[201, 321]),
            Text::Any,
            WORKING,
            MODIFY,
            is(modify_refused(false)),
            &[REFUSED_MODIFIES],
        ),
        row(
            "201 after Filled",
            Codes(&[201]),
            Text::Any,
            &[Last::Filled],
            MODIFY,
            is(modify_refused(true)),
            &[MODIFYING],
        ),
        row(
            "201 on a working order with nothing pending",
            Codes(&[201]),
            Text::Any,
            WORKING,
            NO_REQUEST,
            is(OrderMeaning::Unsettled),
            &[ASSUMED_201_UNSETTLED],
        ),
        row(
            "201 before any status",
            Codes(&[201]),
            Text::Any,
            NO_STATUS,
            NONE_OR_PLACE,
            is(rejected(true)),
            &[ASSUMED_201_FIRST],
        ),
        row(
            "321 on a new order (IB Gateway)",
            Codes(&[321]),
            Text::Any,
            NO_STATUS,
            PLACE,
            is(rejected(false)),
            &[DELTA_NEUTRAL],
        ),
        row(
            "104 on a change",
            Codes(&[104]),
            Text::Any,
            &[Last::Filled, Last::Cancelled, Last::Inactive],
            MODIFY,
            is(modify_refused(true)),
            &[MODIFYING, REFUSED_MODIFIES],
        ),
        row(
            "change refused, order working",
            Codes(&[105, 329, 434, 10067, 10241]),
            Text::Any,
            WORKING,
            MODIFY,
            is(modify_refused(false)),
            &[MODIFYING, REFUSED_MODIFIES],
        ),
        row(
            "change refused under request id 0",
            Codes(&[355, 10242]),
            Text::Any,
            WORKING,
            MODIFY,
            is(modify_refused(false)),
            &[MODIFYING, REFUSED_MODIFIES],
        ),
        row(
            "202 with a discard",
            Codes(&[202]),
            Text::When("the reason contains `discarded`", reason_discarded),
            &[Last::Cancelled],
            NONE_OR_CANCEL,
            is(cancelled(true)),
            &[HELD, DISCARDS],
        ),
        row(
            "202 with an empty reason",
            Codes(&[202]),
            Text::When("the reason is empty", reason_empty),
            &[Last::Cancelled],
            NONE_OR_CANCEL,
            is(cancelled(false)),
            &[CANCEL_REPLIES, CANCEL_IN_FLIGHT],
        ),
        row(
            "10147 for an order TWS never created",
            Codes(&[10147]),
            Text::Any,
            UNACKNOWLEDGED,
            CANCEL,
            is(refused(CancelReply::NotFound)),
            &[CANCEL_REFUSALS, NAMES_1104, HELD],
        ),
        row(
            "10147 after a status",
            Codes(&[10147]),
            Text::Any,
            &[
                Last::Working,
                Last::PendingCancel,
                Last::Filled,
                Last::Cancelled,
                Last::Inactive,
                Last::Other,
            ],
            CANCEL,
            is(refused(CancelReply::NotFound)),
            &[NON_US, ASSUMED_10147_STATUS],
        ),
        row(
            "10148 for a cancel in flight",
            Codes(&[10148]),
            Text::When("the state is `PendingCancel`", state_pending_cancel),
            &[Last::Working, Last::PendingCancel],
            CANCEL,
            is(OrderMeaning::CancelInFlight),
            &[CANCEL_IN_FLIGHT],
        ),
        row(
            "10148 for a filled order",
            Codes(&[10148]),
            Text::When("the state is `Filled`", state_filled),
            &[Last::Filled],
            CANCEL,
            is(in_state(Some(OrderStatusKind::Filled))),
            &[CANCEL_REFUSALS],
        ),
        row(
            "10148 for a cancelled order",
            Codes(&[10148]),
            Text::When("the state is `Cancelled`", state_cancelled),
            &[Last::None, Last::Cancelled],
            CANCEL,
            is(in_state(Some(OrderStatusKind::Cancelled))),
            &[HELD, NEW_CONNECTION],
        ),
        row(
            "10148 with an unknown or missing state",
            Codes(&[10148]),
            Text::When("the text names no state, or one that is not an order status", state_unknown_or_missing),
            ANY_LAST,
            CANCEL,
            Out::InState,
            &["LIBRARY: a state the crate does not know is kept as Unknown, and a text with no state names none"],
        ),
        row(
            "161 after Cancelled",
            Codes(&[161]),
            Text::Any,
            &[Last::Cancelled],
            NONE_OR_CANCEL,
            is(cancelled(true)),
            &[HELD, DISCARDS],
        ),
        row(
            "10363 about a cancel (IB Gateway, text paraphrased)",
            Codes(&[10363]),
            Text::When("the text names `CancelOrderRequest`", about_cancel),
            WORKING,
            CANCEL,
            is(refused(CancelReply::Refused)),
            &[EXT_OPERATOR],
        ),
        row(
            "399 with a Warning line",
            Codes(&[399]),
            Text::When("a line starts with `Warning:`", warning_line),
            NO_STATUS,
            PLACE,
            is(OrderMeaning::Advisory),
            &[NON_US],
        ),
        row(
            "399 otherwise",
            Codes(&[399]),
            Text::When("no line starts with `Warning:`", |text| !warning_line(text)),
            ANY_LAST,
            ANY_PEND,
            is(OrderMeaning::Unsettled),
            &[CASH_QUANTITY],
        ),
        row(
            "10349",
            Codes(&[10349]),
            Text::Any,
            NO_STATUS,
            PLACE,
            is(OrderMeaning::Advisory),
            &[EXERCISE_REPLIES],
        ),
        row(
            "2109",
            Codes(&[2109]),
            Text::Any,
            ANY_LAST,
            ANY_PEND,
            is(OrderMeaning::Advisory),
            &[ASSUMED_2109],
        ),
        row(
            "404",
            Codes(&[404]),
            Text::Any,
            &[Last::None, Last::ApiPending, Last::Working],
            ANY_PEND,
            is(working(Some(Hold::Locate))),
            &[ASSUMED_LOCATE],
        ),
        row(
            "135",
            Codes(&[135]),
            Text::Any,
            ANY_LAST,
            ANY_PEND,
            is(OrderMeaning::Unsettled),
            &[ASSUMED_135],
        ),
        row(
            "a listed code in another context",
            Listed,
            Text::Any,
            ANY_LAST,
            ANY_PEND,
            is(OrderMeaning::Unsettled),
            &[LIBRARY_NOT_RECORDED],
        ),
        row(
            "another code of the order or error categories",
            Category(&[
                NoticeCategory::OrderRejection,
                NoticeCategory::OrderChangeRejection,
                NoticeCategory::Error,
            ]),
            Text::Any,
            ANY_LAST,
            ANY_PEND,
            is(OrderMeaning::Unsettled),
            &["LIBRARY: a code no row lists proves nothing about an order"],
        ),
        row(
            "another code of no order category",
            Category(&[
                NoticeCategory::Cancellation,
                NoticeCategory::Warning,
                NoticeCategory::SystemMessage,
                NoticeCategory::RequestError,
                NoticeCategory::DataAdvisory,
            ]),
            Text::Any,
            ANY_LAST,
            ANY_PEND,
            Out::Is(None),
            &["LIBRARY: connectivity, data farm, request and data advisory notices concern no order"],
        ),
    ];
    for row in &mut rows {
        row.gap = matches!(row.name, "201 on a working order with nothing pending" | "135");
    }
    rows
}

const TEXT_1104: &str = "Pending to create 2 orders: 55, 57";
const TEXT_200: &str = "No security definition has been found for the request";
const TEXT_110: &str = "The price does not conform to the minimum price variation for this contract.";
const TEXT_10244: &str = "Cash Quantity cannot be used for this order";
const TEXT_10317: &str = "The Cash Quantity size of 0.229 does not conform to minimum variation of 0.01 for this contract";
const TEXT_103_NEW: &str = "Duplicate order id: 1";
const TEXT_103_CHANGE: &str = "Duplicate order id: 5";
const TEXT_461: &str = "BUY 150 700 SEHK @ 320.00: Order size 150 is not correct; it should be a multiple of 100";
const TEXT_10311: &str = "This order will be directly routed to TSEJ. Direct routed orders may result in higher trade fees. Restriction is specified in Precautionary Settings of Global Configuration/API.";
const TEXT_201_INVALID_PRICE: &str = "Order rejected - reason:Invalid Price";
const TEXT_201_TOO_LARGE: &str = "Your order is too large";
const TEXT_201_FILLED: &str = "Order rejected - reason:Order is already filled";
const TEXT_321_SIZE: &str = "Error validating request.-'v' : cause - The size value cannot be zero:";
const TEXT_321_VOL: &str = "Cannot set VOL attribute on non-VOL order";
const TEXT_104: &str = "Cannot modify a filled order.";
const TEXT_105: &str = "Order being modified does not match original order.";
const TEXT_329: &str = "Order modify failed. Cannot change to the new order type.STP";
const TEXT_434: &str = "The order size cannot be zero.";
const TEXT_10067: &str = "Stop price must be changed together with the trailing amount for a trailing order";
const TEXT_10241: &str = "Order Quantity is expressed in monetary terms. Modification is not supported via API.";
const TEXT_355: &str = "Order size does not conform to market rule.";
const TEXT_10242: &str = "Fractional-sized order cannot be modified via API.";
const TEXT_202_DISCARDED: &str = "Order Canceled - reason:Order was discarded.";
const TEXT_202_EMPTY: &str = "Order Canceled - reason:";
const TEXT_202_CAPITALISED: &str = "Order Canceled - reason:Order Was Discarded.";
const TEXT_202_NO_REASON: &str = "Order Canceled";
const TEXT_202_OTHER: &str = "Order Canceled - reason:Cancelled by Trader";
const TEXT_10147: &str = "OrderId 52 that needs to be cancelled is not found.";
const TEXT_10148_IN_FLIGHT: &str = "OrderId 5 that needs to be cancelled cannot be cancelled, state: PendingCancel.";
const TEXT_10148_NO_SPACE: &str = "OrderId 5 that needs to be cancelled cannot be cancelled, state:PendingCancel.";
const TEXT_10148_LONGER: &str = "OrderId 5 that needs to be cancelled cannot be cancelled, state: PendingCancelled.";
const TEXT_10148_FILLED: &str = "OrderId 1 that needs to be cancelled cannot be cancelled, state: Filled.";
const TEXT_10148_CANCELLED: &str = "OrderId 1 that needs to be cancelled cannot be cancelled, state: Cancelled.";
const TEXT_10148_SUBMITTED: &str = "OrderId 1 that needs to be cancelled cannot be cancelled, state: Submitted.";
const TEXT_10148_UNKNOWN: &str = "OrderId 1 that needs to be cancelled cannot be cancelled, state: Frozen.";
const TEXT_10148_NONE: &str = "Order 1 cannot be cancelled.";
const TEXT_161: &str = "Cancel attempted when order is not in a cancellable state.  Order permId =1567012359";
const TEXT_10363_CANCEL: &str = "Non-ASCII symbol in field CancelOrderRequest.orderCancel.extOperator";
const TEXT_10363_PLACE: &str = "Non-ASCII symbol in field PlaceOrderRequest.order.extOperator";
const TEXT_399_WARNING: &str = "Warning: Your order will not be placed at the exchange until 2026-11-25 09:30:00 Hongkong";
const TEXT_399_INDENTED: &str = "Order Message:\n  Warning: your order will be held";
const TEXT_399_CASH: &str = "Order Message: SELL 1,000 USD EUR.USD Forex Warning: ... below the EUR 20000 IdealPro minimum ...";
const TEXT_10349: &str = "Order TIF was set to DAY based on order preset.";
const TEXT_2109: &str = "Order Event Warning: Attribute 'Outside Regular Trading Hours' is ignored";
const TEXT_404: &str = "Order held while securities are located.";
const TEXT_135: &str = "Can't find order with id =5";
const TEXT_320: &str = "Server error when reading an API client request.";

/// Every code the rows list, with the texts that tell its rows apart and their near misses, then
/// a sample of codes no row lists: one in the order-rejection range, one error, and one of each
/// category no order notice belongs to.
fn inputs() -> Vec<(i32, &'static str)> {
    vec![
        (1104, TEXT_1104),
        (200, TEXT_200),
        (110, TEXT_110),
        (10244, TEXT_10244),
        (10317, TEXT_10317),
        (103, TEXT_103_NEW),
        (103, TEXT_103_CHANGE),
        (461, TEXT_461),
        (10311, TEXT_10311),
        (201, TEXT_201_INVALID_PRICE),
        (321, TEXT_321_SIZE),
        (104, TEXT_104),
        (105, TEXT_105),
        (329, TEXT_329),
        (434, TEXT_434),
        (10067, TEXT_10067),
        (10241, TEXT_10241),
        (355, TEXT_355),
        (10242, TEXT_10242),
        (202, TEXT_202_DISCARDED),
        (202, TEXT_202_EMPTY),
        (202, TEXT_202_CAPITALISED),
        (202, TEXT_202_NO_REASON),
        (202, TEXT_202_OTHER),
        (10147, TEXT_10147),
        (10148, TEXT_10148_IN_FLIGHT),
        (10148, TEXT_10148_NO_SPACE),
        (10148, TEXT_10148_LONGER),
        (10148, TEXT_10148_FILLED),
        (10148, TEXT_10148_CANCELLED),
        (10148, TEXT_10148_SUBMITTED),
        (10148, TEXT_10148_UNKNOWN),
        (10148, TEXT_10148_NONE),
        (161, TEXT_161),
        (10363, TEXT_10363_CANCEL),
        (10363, TEXT_10363_PLACE),
        (399, TEXT_399_WARNING),
        (399, TEXT_399_INDENTED),
        (399, TEXT_399_CASH),
        (10349, TEXT_10349),
        (2109, TEXT_2109),
        (404, TEXT_404),
        (135, TEXT_135),
        (388, "Order size 50 does not conform to the lot size."),
        (320, TEXT_320),
        (10020, "A code no category lists"),
        (2104, "Market data farm connection is OK:usfarm"),
        (0, ""),
        (1100, "Connectivity between IBKR and Trader Workstation has been lost."),
        (354, "Requested market data is not subscribed."),
        (10167, "Requested market data is not subscribed. Displaying delayed market data."),
    ]
}

const STATUS_KINDS: [&str; 10] = [
    "ApiPending",
    "PendingSubmit",
    "PendingCancel",
    "PreSubmitted",
    "Submitted",
    "ApiCancelled",
    "Cancelled",
    "Filled",
    "Inactive",
    "Frozen",
];

/// Every status value, and none, that a context can hold.
fn last_statuses() -> Vec<Option<OrderStatusKind>> {
    let mut all = vec![None];
    all.extend(STATUS_KINDS.iter().map(|kind| Some(kind.parse::<OrderStatusKind>().unwrap())));
    all
}

fn pending_requests() -> [Option<OrderRequest>; 4] {
    [None, Some(OrderRequest::Place), Some(OrderRequest::Modify), Some(OrderRequest::Cancel)]
}

fn last_class(last: Option<&OrderStatusKind>) -> Last {
    match last {
        None => Last::None,
        Some(OrderStatusKind::ApiPending) => Last::ApiPending,
        Some(OrderStatusKind::PendingSubmit | OrderStatusKind::PreSubmitted | OrderStatusKind::Submitted) => Last::Working,
        Some(OrderStatusKind::PendingCancel) => Last::PendingCancel,
        Some(OrderStatusKind::Filled) => Last::Filled,
        Some(OrderStatusKind::Cancelled) => Last::Cancelled,
        Some(OrderStatusKind::Inactive) => Last::Inactive,
        Some(OrderStatusKind::ApiCancelled | OrderStatusKind::Unknown(_)) => Last::Other,
    }
}

fn pend_class(pending: Option<OrderRequest>) -> Pend {
    match pending {
        None => Pend::None,
        Some(OrderRequest::Place) => Pend::Place,
        Some(OrderRequest::Modify) => Pend::Modify,
        Some(OrderRequest::Cancel) => Pend::Cancel,
    }
}

impl Row {
    fn covers(&self, code: i32, text: &str, last: Last, pending: Pend) -> bool {
        let who = match &self.which {
            Which::Codes(codes) => codes.contains(&code),
            Which::Listed => true,
            Which::Category(categories) => categories.contains(&test_notice(code, text).category()),
        };
        let text_ok = match &self.text {
            Text::Any => true,
            Text::When(_, predicate) => predicate(text),
        };
        who && text_ok && self.last.contains(&last) && self.pending.contains(&pending)
    }

    fn meaning(&self, text: &str) -> Option<OrderMeaning> {
        match &self.out {
            Out::Is(meaning) => meaning.clone(),
            Out::InState => Some(in_state(state_word(text).map(|word| word.parse::<OrderStatusKind>().unwrap()))),
        }
    }
}

/// The rows that cover a combination: the rows of its code, or, when none does, the row for a
/// listed code, or, for a code no row lists, the rows of its category.
fn covering<'a>(rows: &'a [Row], code: i32, text: &str, last: Last, pending: Pend) -> Vec<&'a Row> {
    let hit = |keep: &dyn Fn(&Which) -> bool| {
        rows.iter()
            .filter(|row| keep(&row.which) && row.covers(code, text, last, pending))
            .collect::<Vec<_>>()
    };
    let by_code = hit(&|which| matches!(which, Which::Codes(_)));
    if !by_code.is_empty() {
        return by_code;
    }
    let listed = rows.iter().any(|row| matches!(&row.which, Which::Codes(codes) if codes.contains(&code)));
    if listed {
        hit(&|which| matches!(which, Which::Listed))
    } else {
        hit(&|which| matches!(which, Which::Category(_)))
    }
}

fn status(kind: &OrderStatusKind) -> OrderStatus {
    OrderStatus {
        status: kind.clone(),
        ..Default::default()
    }
}

fn meaning_of(code: i32, text: &str, last: Option<&OrderStatusKind>, pending: Option<OrderRequest>) -> Option<OrderMeaning> {
    let last = last.map(status);
    let notice = test_notice(code, text);
    let context = OrderContext {
        last_status: last.as_ref(),
        pending,
    };
    order_meaning(OrderFrame::Notice(&notice), &context)
}

#[test]
fn every_code_and_context_meets_exactly_one_row() {
    let rows = rows();
    let mut combinations = 0;
    for (code, text) in inputs() {
        for last in last_statuses() {
            for pending in pending_requests() {
                let covering = covering(&rows, code, text, last_class(last.as_ref()), pend_class(pending));
                let names: Vec<_> = covering.iter().map(|row| row.name).collect();
                assert_eq!(covering.len(), 1, "{code} {text:?}, last {last:?}, pending {pending:?}: rows {names:?}");
                take_gaps();
                let meaning = meaning_of(code, text, last.as_ref(), pending);
                let gaps = take_gaps();
                assert_eq!(
                    meaning,
                    covering[0].meaning(text),
                    "{code} {text:?}, last {last:?}, pending {pending:?}: row {:?}",
                    covering[0].name
                );
                assert_eq!(
                    !gaps.is_empty(),
                    covering[0].gap,
                    "{code} {text:?}, last {last:?}, pending {pending:?}: gaps {gaps:?}"
                );
                combinations += 1;
            }
        }
    }
    assert_eq!(combinations, inputs().len() * 11 * 4);
}

#[test]
fn a_row_with_no_recording_logs_a_spec_gap() {
    take_gaps();
    let working = status(&OrderStatusKind::Submitted);
    let notice = test_notice(201, TEXT_201_INVALID_PRICE);
    let context = OrderContext {
        last_status: Some(&working),
        pending: None,
    };

    order_meaning(OrderFrame::Notice(&notice), &context);

    assert_eq!(
        take_gaps(),
        ["spec gap: order frames: state last status Submitted, pending none, event [201] Order rejected - reason:Invalid Price"]
    );
}

#[test]
fn a_text_that_nearly_matches_a_predicate_is_unsettled() {
    use OrderRequest::{Cancel, Place};
    let cancelled = OrderStatusKind::Cancelled;
    let submitted = OrderStatusKind::Submitted;
    let none = OrderStatusKind::ApiPending;
    for (code, text, last, pending, expected) in [
        (202, TEXT_202_CAPITALISED, Some(&cancelled), Some(Cancel), OrderMeaning::Unsettled),
        (202, TEXT_202_NO_REASON, Some(&cancelled), Some(Cancel), OrderMeaning::Unsettled),
        (202, TEXT_202_OTHER, Some(&cancelled), Some(Cancel), OrderMeaning::Unsettled),
        (10148, TEXT_10148_NO_SPACE, Some(&submitted), Some(Cancel), OrderMeaning::Unsettled),
        (
            10148,
            TEXT_10148_LONGER,
            Some(&submitted),
            Some(Cancel),
            in_state(Some(OrderStatusKind::Unknown("PendingCancelled".to_string()))),
        ),
        (10148, TEXT_10148_SUBMITTED, Some(&submitted), Some(Cancel), OrderMeaning::Unsettled),
        (10148, TEXT_10148_NONE, Some(&submitted), Some(Cancel), in_state(None)),
        (399, TEXT_399_CASH, None, Some(Place), OrderMeaning::Unsettled),
        (399, TEXT_399_INDENTED, None, Some(Place), OrderMeaning::Advisory),
        (404, TEXT_404, Some(&none), Some(Place), working(Some(Hold::Locate))),
        (404, TEXT_404, Some(&cancelled), Some(Place), OrderMeaning::Unsettled),
    ] {
        assert_eq!(meaning_of(code, text, last, pending), Some(expected), "{code} {text:?}");
    }
}

#[test]
fn the_contexts_cover_every_class_and_every_pending_request() {
    let last: Vec<_> = last_statuses().iter().map(|last| last_class(last.as_ref())).collect();
    let pending: Vec<_> = pending_requests().iter().map(|pending| pend_class(*pending)).collect();

    assert_eq!(ANY_LAST.iter().filter(|class| last.contains(class)).count(), 8);
    assert_eq!(ANY_PEND.iter().filter(|class| pending.contains(class)).count(), 4);
    assert_eq!(last.len(), 11);
}

#[test]
fn the_inputs_include_every_notice_category() {
    let categories: Vec<_> = inputs().iter().map(|(code, text)| test_notice(*code, *text).category()).collect();
    for category in [
        NoticeCategory::Cancellation,
        NoticeCategory::Warning,
        NoticeCategory::SystemMessage,
        NoticeCategory::OrderRejection,
        NoticeCategory::OrderChangeRejection,
        NoticeCategory::RequestError,
        NoticeCategory::DataAdvisory,
        NoticeCategory::Error,
    ] {
        assert!(categories.contains(&category), "no input of category {category:?}");
    }
}

#[test]
fn every_listed_code_has_an_input() {
    let inputs = inputs();
    for row in rows() {
        if let Which::Codes(codes) = row.which {
            for code in codes {
                assert!(inputs.iter().any(|(input, _)| input == code), "{}: no input for code {code}", row.name);
            }
        }
    }
}

/// A hand-written case for each row: the notice, whether TWS sent that text, the last status,
/// the pending request, and the meaning.
type Example = (
    &'static str,
    i32,
    &'static str,
    bool,
    Option<OrderStatusKind>,
    Option<OrderRequest>,
    Option<OrderMeaning>,
);

fn examples() -> Vec<Example> {
    use OrderRequest::{Cancel, Modify, Place};
    use OrderStatusKind::{ApiPending, Cancelled, Filled, Inactive, Submitted};
    let unsettled = Some(OrderMeaning::Unsettled);
    vec![
        (
            "pending creation",
            1104,
            TEXT_1104,
            true,
            Some(ApiPending),
            Some(Place),
            Some(OrderMeaning::AwaitingCreation),
        ),
        ("200 before creation", 200, TEXT_200, true, None, Some(Place), Some(rejected(false))),
        ("refused at entry", 110, TEXT_110, true, None, Some(Place), Some(rejected(false))),
        (
            "duplicate id on a new order",
            103,
            TEXT_103_NEW,
            true,
            None,
            Some(Place),
            Some(rejected(false)),
        ),
        (
            "duplicate id on a change",
            103,
            TEXT_103_CHANGE,
            true,
            None,
            Some(Modify),
            Some(modify_refused(false)),
        ),
        ("discarded at entry", 461, TEXT_461, true, None, Some(Place), Some(rejected(true))),
        (
            "201 after Inactive",
            201,
            TEXT_201_TOO_LARGE,
            true,
            Some(Inactive),
            Some(Place),
            Some(rejected(true)),
        ),
        (
            "201 or 321 on a change to a working order",
            321,
            TEXT_321_SIZE,
            true,
            Some(Submitted),
            Some(Modify),
            Some(modify_refused(false)),
        ),
        (
            "201 after Filled",
            201,
            TEXT_201_FILLED,
            true,
            Some(Filled),
            Some(Modify),
            Some(modify_refused(true)),
        ),
        (
            "201 on a working order with nothing pending",
            201,
            TEXT_201_INVALID_PRICE,
            false,
            Some(Submitted),
            None,
            unsettled.clone(),
        ),
        (
            "201 before any status",
            201,
            TEXT_201_INVALID_PRICE,
            false,
            None,
            Some(Place),
            Some(rejected(true)),
        ),
        (
            "321 on a new order (IB Gateway)",
            321,
            TEXT_321_VOL,
            true,
            None,
            Some(Place),
            Some(rejected(false)),
        ),
        (
            "104 on a change",
            104,
            TEXT_104,
            true,
            Some(Cancelled),
            Some(Modify),
            Some(modify_refused(true)),
        ),
        (
            "change refused, order working",
            329,
            TEXT_329,
            true,
            Some(Submitted),
            Some(Modify),
            Some(modify_refused(false)),
        ),
        (
            "change refused under request id 0",
            355,
            TEXT_355,
            true,
            Some(Submitted),
            Some(Modify),
            Some(modify_refused(false)),
        ),
        (
            "202 with a discard",
            202,
            TEXT_202_DISCARDED,
            true,
            Some(Cancelled),
            Some(Cancel),
            Some(cancelled(true)),
        ),
        (
            "202 with an empty reason",
            202,
            TEXT_202_EMPTY,
            true,
            Some(Cancelled),
            Some(Cancel),
            Some(cancelled(false)),
        ),
        (
            "10147 for an order TWS never created",
            10147,
            TEXT_10147,
            true,
            None,
            Some(Cancel),
            Some(refused(CancelReply::NotFound)),
        ),
        (
            "10147 after a status",
            10147,
            TEXT_10147,
            false,
            Some(Filled),
            Some(Cancel),
            Some(refused(CancelReply::NotFound)),
        ),
        (
            "10148 for a cancel in flight",
            10148,
            TEXT_10148_IN_FLIGHT,
            true,
            Some(Submitted),
            Some(Cancel),
            Some(OrderMeaning::CancelInFlight),
        ),
        (
            "10148 for a filled order",
            10148,
            TEXT_10148_FILLED,
            true,
            Some(Filled),
            Some(Cancel),
            Some(in_state(Some(Filled))),
        ),
        (
            "10148 for a cancelled order",
            10148,
            TEXT_10148_CANCELLED,
            true,
            Some(Cancelled),
            Some(Cancel),
            Some(in_state(Some(Cancelled))),
        ),
        (
            "10148 with an unknown or missing state",
            10148,
            TEXT_10148_UNKNOWN,
            false,
            Some(Submitted),
            Some(Cancel),
            Some(in_state(Some(OrderStatusKind::Unknown("Frozen".to_string())))),
        ),
        (
            "161 after Cancelled",
            161,
            TEXT_161,
            true,
            Some(Cancelled),
            Some(Cancel),
            Some(cancelled(true)),
        ),
        (
            "10363 about a cancel (IB Gateway, text paraphrased)",
            10363,
            TEXT_10363_CANCEL,
            false,
            Some(Submitted),
            Some(Cancel),
            Some(refused(CancelReply::Refused)),
        ),
        (
            "399 with a Warning line",
            399,
            TEXT_399_WARNING,
            true,
            None,
            Some(Place),
            Some(OrderMeaning::Advisory),
        ),
        ("399 otherwise", 399, TEXT_399_CASH, true, None, Some(Place), unsettled.clone()),
        ("10349", 10349, TEXT_10349, true, None, Some(Place), Some(OrderMeaning::Advisory)),
        ("2109", 2109, TEXT_2109, false, None, Some(Place), Some(OrderMeaning::Advisory)),
        ("404", 404, TEXT_404, false, None, Some(Place), Some(working(Some(Hold::Locate)))),
        ("135", 135, TEXT_135, false, None, Some(Cancel), unsettled.clone()),
        (
            "a listed code in another context",
            201,
            TEXT_201_INVALID_PRICE,
            false,
            Some(Submitted),
            Some(Place),
            unsettled.clone(),
        ),
        (
            "another code of the order or error categories",
            320,
            TEXT_320,
            false,
            None,
            Some(Place),
            unsettled,
        ),
        (
            "another code of no order category",
            2104,
            "Market data farm connection is OK:usfarm",
            false,
            None,
            Some(Place),
            None,
        ),
    ]
}

/// Each example is the only one for its row, falls under that row, and gets the meaning
/// written out by hand.
#[test]
fn each_row_has_an_example_that_the_function_answers() {
    let rows = rows();
    let examples = examples();
    for row in &rows {
        let named = examples.iter().filter(|example| example.0 == row.name).count();
        assert_eq!(named, 1, "{}: examples", row.name);
    }
    for (name, code, text, _, last, pending, expected) in examples {
        let covering = covering(&rows, code, text, last_class(last.as_ref()), pend_class(pending));
        assert_eq!(covering.iter().map(|row| row.name).collect::<Vec<_>>(), [name], "{code} {text:?}");
        assert_eq!(meaning_of(code, text, last.as_ref(), pending), expected, "{name}");
    }
}

/// Each row cites evidence, and a text marked as sent by TWS is recorded under one of the
/// headings its row cites.
#[test]
fn rows_cite_evidence() {
    let rows = rows();
    for row in &rows {
        spec_evidence::check(row.name, row.evidence);
    }
    for (name, _, text, recorded, _, _, _) in examples() {
        if recorded {
            let row = rows.iter().find(|row| row.name == name).unwrap();
            spec_evidence::check_recorded(name, text, row.evidence);
        }
    }
}

fn last_cell(last: &[Last]) -> String {
    if last == ANY_LAST {
        return "any".to_string();
    }
    last.iter()
        .map(|class| match class {
            Last::None => "none".to_string(),
            Last::ApiPending => "`ApiPending`".to_string(),
            Last::Working => "working".to_string(),
            Last::PendingCancel => "`PendingCancel`".to_string(),
            Last::Filled => "`Filled`".to_string(),
            Last::Cancelled => "`Cancelled`".to_string(),
            Last::Inactive => "`Inactive`".to_string(),
            Last::Other => "`ApiCancelled` or unknown".to_string(),
        })
        .collect::<Vec<_>>()
        .join(", ")
}

fn pending_cell(pending: &[Pend]) -> String {
    if pending == ANY_PEND {
        return "any".to_string();
    }
    pending
        .iter()
        .map(|class| match class {
            Pend::None => "none".to_string(),
            Pend::Place => "`Place`".to_string(),
            Pend::Modify => "`Modify`".to_string(),
            Pend::Cancel => "`Cancel`".to_string(),
        })
        .collect::<Vec<_>>()
        .join(", ")
}

#[test]
fn docs_mirror_the_notice_table() {
    let mut table =
        String::from("| Row | Notice | Text | Last status | Pending | Meaning | Evidence |\n| --- | --- | --- | --- | --- | --- | --- |\n");
    for row in rows() {
        let notice = match &row.which {
            Which::Codes(codes) => codes.iter().map(i32::to_string).collect::<Vec<_>>().join(", "),
            Which::Listed => "a code of a row above".to_string(),
            Which::Category(categories) => format!(
                "another code, category {}",
                categories.iter().map(|category| format!("{category:?}")).collect::<Vec<_>>().join(", ")
            ),
        };
        let text = match &row.text {
            Text::Any => "any".to_string(),
            Text::When(shown, _) => (*shown).to_string(),
        };
        let meaning = match &row.out {
            Out::Is(None) => "none: not about an order".to_string(),
            Out::Is(Some(meaning)) => format!("`{meaning:?}`"),
            Out::InState => "`CancelRefused(InState { state })`, the state the text names".to_string(),
        };
        table += &format!(
            "| {} | {notice} | {text} | {} | {} | {meaning} | {} |\n",
            row.name,
            last_cell(row.last),
            pending_cell(row.pending),
            spec_evidence::cell(row.evidence)
        );
    }
    spec_evidence::assert_mirrored("order frames, notices", &table);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    ApiPending,
    PendingSubmit,
    PendingCancel,
    PreSubmitted,
    Submitted,
    ApiCancelled,
    Cancelled,
    Filled,
    Inactive,
    Unknown,
}

const KINDS: [Kind; 10] = [
    Kind::ApiPending,
    Kind::PendingSubmit,
    Kind::PendingCancel,
    Kind::PreSubmitted,
    Kind::Submitted,
    Kind::ApiCancelled,
    Kind::Cancelled,
    Kind::Filled,
    Kind::Inactive,
    Kind::Unknown,
];

/// The classes of `why_held` the rows tell apart: empty, "trigger", "locate", or another text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Why {
    Empty,
    Trigger,
    Locate,
    Other,
}

const ANY_WHY: &[Why] = &[Why::Empty, Why::Trigger, Why::Locate, Why::Other];

/// Whether anything filled.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Fill {
    Zero,
    Some,
}

const ANY_FILL: &[Fill] = &[Fill::Zero, Fill::Some];

struct StatusRow {
    name: &'static str,
    kinds: &'static [Kind],
    why: &'static [Why],
    fill: &'static [Fill],
    last: &'static [Last],
    pending: &'static [Pend],
    meaning: OrderMeaning,
    evidence: &'static [&'static str],
}

#[allow(clippy::too_many_arguments)]
fn status_row(
    name: &'static str,
    kinds: &'static [Kind],
    why: &'static [Why],
    fill: &'static [Fill],
    last: &'static [Last],
    pending: &'static [Pend],
    meaning: OrderMeaning,
    evidence: &'static [&'static str],
) -> StatusRow {
    StatusRow {
        name,
        kinds,
        why,
        fill,
        last,
        pending,
        meaning,
        evidence,
    }
}

const FALLBACK: &str = "another combination";

fn status_rows() -> Vec<StatusRow> {
    use Kind::*;
    const UNACKNOWLEDGED_OR_WORKING: &[Last] = &[Last::None, Last::ApiPending, Last::Working];
    const WORKING_OR_PENDING_CANCEL: &[Last] = &[Last::Working, Last::PendingCancel];
    const EMPTY: &[Why] = &[Why::Empty];
    const ZERO: &[Fill] = &[Fill::Zero];
    vec![
        status_row(
            "ApiPending",
            &[ApiPending],
            EMPTY,
            ZERO,
            NO_STATUS,
            NONE_OR_PLACE,
            OrderMeaning::AwaitingCreation,
            &[OUTAGE, NAMES_1104],
        ),
        status_row(
            "PendingSubmit",
            &[PendingSubmit],
            EMPTY,
            ANY_FILL,
            NO_STATUS_OR_WORKING,
            NOT_CANCEL,
            working(Some(Hold::Unacknowledged)),
            &[OPTION_ACK, MODIFYING],
        ),
        status_row(
            "PreSubmitted or Submitted",
            &[PreSubmitted, Submitted],
            EMPTY,
            ANY_FILL,
            NO_STATUS_OR_WORKING,
            NOT_CANCEL,
            working(None),
            &[CANCEL_REPLIES, NON_US, WHY_HELD, MODIFYING],
        ),
        status_row(
            "PreSubmitted, trigger",
            &[PreSubmitted],
            &[Why::Trigger],
            ZERO,
            NO_STATUS_OR_WORKING,
            NONE_OR_PLACE,
            working(Some(Hold::Trigger)),
            &[WHY_HELD],
        ),
        status_row(
            "PendingCancel",
            &[PendingCancel],
            EMPTY,
            ANY_FILL,
            NO_STATUS_OR_WORKING,
            CANCEL,
            OrderMeaning::CancelInFlight,
            &[CANCEL_REPLIES, OPTION_ACK, CASH_QUANTITY],
        ),
        status_row(
            "Filled",
            &[Filled],
            EMPTY,
            &[Fill::Some],
            WORKING_OR_PENDING_CANCEL,
            ANY_PEND,
            OrderMeaning::Filled,
            &[CASH_QUANTITY, CANCEL_REPLIES],
        ),
        status_row(
            "Cancelled",
            &[Cancelled],
            EMPTY,
            ANY_FILL,
            WORKING_OR_PENDING_CANCEL,
            CANCEL,
            cancelled(false),
            &[CANCEL_REPLIES, OPTION_ACK, MODIFYING],
        ),
        status_row(
            "ApiCancelled",
            &[ApiCancelled],
            EMPTY,
            ZERO,
            UNACKNOWLEDGED,
            CANCEL,
            cancelled(false),
            &[OUTAGE, MODIFYING],
        ),
        status_row(
            "Inactive, rejected",
            &[Inactive],
            EMPTY,
            ZERO,
            NO_STATUS_OR_WORKING,
            PLACE,
            rejected(true),
            &[REJECTED_201],
        ),
        status_row(
            "Inactive, locate",
            &[Inactive],
            &[Why::Locate],
            ZERO,
            UNACKNOWLEDGED_OR_WORKING,
            ANY_PEND,
            working(Some(Hold::Locate)),
            &[ASSUMED_LOCATE],
        ),
        status_row(
            "Inactive after a refused modify",
            &[Inactive],
            EMPTY,
            ANY_FILL,
            WORKING,
            MODIFY,
            OrderMeaning::Unsettled,
            &[ASSUMED_INACTIVE_MODIFY],
        ),
        status_row(
            "a status the crate does not model",
            &[Unknown],
            ANY_WHY,
            ANY_FILL,
            ANY_LAST,
            ANY_PEND,
            OrderMeaning::Unmodeled,
            &["LIBRARY: a status string this version of the crate does not model"],
        ),
        status_row(
            FALLBACK,
            &KINDS,
            ANY_WHY,
            ANY_FILL,
            ANY_LAST,
            ANY_PEND,
            OrderMeaning::Unsettled,
            &[LIBRARY_NOT_RECORDED],
        ),
    ]
}

fn status_input(kind: Kind, why: Why, fill: Fill) -> OrderStatus {
    OrderStatus {
        status: match kind {
            Kind::ApiPending => OrderStatusKind::ApiPending,
            Kind::PendingSubmit => OrderStatusKind::PendingSubmit,
            Kind::PendingCancel => OrderStatusKind::PendingCancel,
            Kind::PreSubmitted => OrderStatusKind::PreSubmitted,
            Kind::Submitted => OrderStatusKind::Submitted,
            Kind::ApiCancelled => OrderStatusKind::ApiCancelled,
            Kind::Cancelled => OrderStatusKind::Cancelled,
            Kind::Filled => OrderStatusKind::Filled,
            Kind::Inactive => OrderStatusKind::Inactive,
            Kind::Unknown => OrderStatusKind::Unknown("Frozen".to_string()),
        },
        why_held: match why {
            Why::Empty => "",
            Why::Trigger => "trigger",
            Why::Locate => "locate",
            Why::Other => "waiting",
        }
        .to_string(),
        filled: match fill {
            Fill::Zero => 0.0,
            Fill::Some => 100.0,
        },
        remaining: 0.0,
        ..Default::default()
    }
}

impl StatusRow {
    fn covers(&self, kind: Kind, why: Why, fill: Fill, last: Last, pending: Pend) -> bool {
        self.kinds.contains(&kind)
            && self.why.contains(&why)
            && self.fill.contains(&fill)
            && self.last.contains(&last)
            && self.pending.contains(&pending)
    }
}

/// The rows that cover a combination: its specific rows, or, when none does, the fallback.
fn covering_status(rows: &[StatusRow], kind: Kind, why: Why, fill: Fill, last: Last, pending: Pend) -> Vec<&StatusRow> {
    let specific: Vec<_> = rows
        .iter()
        .filter(|row| row.name != FALLBACK && row.covers(kind, why, fill, last, pending))
        .collect();
    if specific.is_empty() {
        rows.iter().filter(|row| row.name == FALLBACK).collect()
    } else {
        specific
    }
}

fn status_meaning_of(status: &OrderStatus, last: Option<&OrderStatusKind>, pending: Option<OrderRequest>) -> Option<OrderMeaning> {
    let last = last.map(self::status);
    let context = OrderContext {
        last_status: last.as_ref(),
        pending,
    };
    order_meaning(OrderFrame::Status(status), &context)
}

#[test]
fn every_status_and_context_meets_exactly_one_row() {
    let rows = status_rows();
    let mut combinations = 0;
    for kind in KINDS {
        for why in ANY_WHY {
            for fill in ANY_FILL {
                for last in last_statuses() {
                    for pending in pending_requests() {
                        let covering = covering_status(&rows, kind, *why, *fill, last_class(last.as_ref()), pend_class(pending));
                        let names: Vec<_> = covering.iter().map(|row| row.name).collect();
                        let case = format!("{kind:?} {why:?} {fill:?}, last {last:?}, pending {pending:?}");
                        assert_eq!(covering.len(), 1, "{case}: rows {names:?}");
                        take_gaps();
                        let meaning = status_meaning_of(&status_input(kind, *why, *fill), last.as_ref(), pending);
                        assert_eq!(meaning, Some(covering[0].meaning.clone()), "{case}: row {:?}", covering[0].name);
                        assert_eq!(take_gaps(), Vec::<String>::new(), "{case}");
                        combinations += 1;
                    }
                }
            }
        }
    }
    assert_eq!(combinations, 10 * 4 * 2 * 11 * 4);
}

/// A hand-written case for each status row: the status, its `why_held`, `filled`, the last
/// status, the pending request, and the meaning.
type StatusExample = (
    &'static str,
    OrderStatusKind,
    &'static str,
    f64,
    Option<OrderStatusKind>,
    Option<OrderRequest>,
    OrderMeaning,
);

fn status_examples() -> Vec<StatusExample> {
    use OrderRequest::{Cancel, Modify, Place};
    use OrderStatusKind::{ApiCancelled, ApiPending, Cancelled, Filled, Inactive, PendingCancel, PendingSubmit, PreSubmitted, Submitted};
    vec![
        ("ApiPending", ApiPending, "", 0.0, None, Some(Place), OrderMeaning::AwaitingCreation),
        (
            "PendingSubmit",
            PendingSubmit,
            "",
            0.0,
            None,
            Some(Place),
            working(Some(Hold::Unacknowledged)),
        ),
        (
            "PreSubmitted or Submitted",
            Submitted,
            "",
            100.0,
            Some(PreSubmitted),
            Some(Modify),
            working(None),
        ),
        (
            "PreSubmitted, trigger",
            PreSubmitted,
            "trigger",
            0.0,
            None,
            Some(Place),
            working(Some(Hold::Trigger)),
        ),
        (
            "PendingCancel",
            PendingCancel,
            "",
            0.0,
            Some(Submitted),
            Some(Cancel),
            OrderMeaning::CancelInFlight,
        ),
        ("Filled", Filled, "", 911.41, Some(PendingCancel), None, OrderMeaning::Filled),
        ("Cancelled", Cancelled, "", 0.0, Some(PreSubmitted), Some(Cancel), cancelled(false)),
        ("ApiCancelled", ApiCancelled, "", 0.0, Some(ApiPending), Some(Cancel), cancelled(false)),
        ("Inactive, rejected", Inactive, "", 0.0, Some(PreSubmitted), Some(Place), rejected(true)),
        (
            "Inactive, locate",
            Inactive,
            "locate",
            0.0,
            Some(Submitted),
            None,
            working(Some(Hold::Locate)),
        ),
        (
            "Inactive after a refused modify",
            Inactive,
            "",
            0.0,
            Some(Submitted),
            Some(Modify),
            OrderMeaning::Unsettled,
        ),
        (
            "a status the crate does not model",
            OrderStatusKind::Unknown("Frozen".to_string()),
            "",
            0.0,
            None,
            None,
            OrderMeaning::Unmodeled,
        ),
        (FALLBACK, Inactive, "", 100.0, Some(Submitted), Some(Place), OrderMeaning::Unsettled),
    ]
}

#[test]
fn each_status_row_has_an_example_that_the_function_answers() {
    let rows = status_rows();
    let examples = status_examples();
    for row in &rows {
        assert_eq!(
            examples.iter().filter(|example| example.0 == row.name).count(),
            1,
            "{}: examples",
            row.name
        );
    }
    for (name, kind, why_held, filled, last, pending, expected) in examples {
        let input = OrderStatus {
            status: kind,
            why_held: why_held.to_string(),
            filled,
            remaining: 0.0,
            ..Default::default()
        };
        assert_eq!(status_meaning_of(&input, last.as_ref(), pending), Some(expected), "{name}");
    }
}

#[test]
fn a_filled_status_with_a_quantity_remaining_is_filled() {
    let input = OrderStatus {
        status: OrderStatusKind::Filled,
        filled: 911.41,
        remaining: 182.41,
        ..Default::default()
    };

    assert_eq!(
        status_meaning_of(&input, Some(&OrderStatusKind::PendingCancel), None),
        Some(OrderMeaning::Filled)
    );
}

#[test]
fn status_rows_cite_evidence() {
    for row in status_rows() {
        spec_evidence::check(row.name, row.evidence);
    }
}

#[test]
fn docs_mirror_the_status_table() {
    let why = |why: &[Why]| {
        if why == ANY_WHY {
            return "any".to_string();
        }
        why.iter()
            .map(|why| match why {
                Why::Empty => "empty",
                Why::Trigger => "`trigger`",
                Why::Locate => "`locate`",
                Why::Other => "another text",
            })
            .collect::<Vec<_>>()
            .join(", ")
    };
    let fill = |fill: &[Fill]| {
        if fill == ANY_FILL {
            return "any".to_string();
        }
        fill.iter()
            .map(|fill| match fill {
                Fill::Zero => "nothing",
                Fill::Some => "something",
            })
            .collect::<Vec<_>>()
            .join(", ")
    };
    let mut table = String::from(
        "| Row | Status | `why_held` | Filled | Last status | Pending | Meaning | Evidence |\n| --- | --- | --- | --- | --- | --- | --- | --- |\n",
    );
    for row in status_rows() {
        let kinds = if row.kinds == KINDS {
            "any".to_string()
        } else {
            row.kinds.iter().map(|kind| format!("`{kind:?}`")).collect::<Vec<_>>().join(", ")
        };
        table += &format!(
            "| {} | {kinds} | {} | {} | {} | {} | `{:?}` | {} |\n",
            row.name,
            why(row.why),
            fill(row.fill),
            last_cell(row.last),
            pending_cell(row.pending),
            row.meaning,
            spec_evidence::cell(row.evidence)
        );
    }
    spec_evidence::assert_mirrored("order frames, statuses", &table);
}
