//! The notice rows of [`order_meaning`]. Each row names the codes, the text, the last status
//! and the pending request it covers, the meaning it gives, and its evidence. The test runs
//! every code of the table, and a sample of codes it does not list, against every last status
//! and pending request, and fails when a combination has no row or more than one, or when
//! `order_meaning` differs from the row. A code a row lists meets the rows of its category
//! when no row covers the context; the codes of a category no order notice belongs to have no
//! meaning. The text column holds samples: the texts TWS sent and the edge cases the code
//! reads.

use super::*;
use crate::common::test_utils::helpers::test_notice;
use crate::common::test_utils::spec_evidence;

const NAMES_1104: &str = "orders.md#orders-tws-names-in-1104";
const OUTAGE: &str = "orders.md#orders-during-an-internet-outage";
const BAND: &str = "orders.md#order-rejections-outside-the-200-399-band";
const DISCARDS: &str = "orders.md#orders-tws-discards-461-and-10311";
const MODIFYING: &str = "orders.md#modifying-an-order";
const REFUSED_MODIFIES: &str = "orders.md#refused-modifies-leave-the-order-working";
const REJECTED_201: &str = "orders.md#order-rejected-with-201-events-and-listings";
const COMBO: &str = "orders.md#combo-bag-shape-and-identity";
const DELTA_NEUTRAL: &str = "orders.md#adjusted_order_type-and-delta_neutral_order_type-echo";
const CANCEL_REFUSALS: &str = "orders.md#cancel-refusals";
const CANCEL_IN_FLIGHT: &str = "orders.md#161-after-a-discard-and-a-cancel-while-one-is-in-flight";
const HELD: &str = "orders.md#held-orders-listings-cancel-sequence-other-clients-release";
const EXT_OPERATOR: &str = "orders.md#ext_operator-and-manual_order_indicator-on-orders-and-cancels";
const NON_US: &str = "orders.md#non-us-orders-outside-and-during-the-trading-session";
const EXERCISE_REPLIES: &str = "orders.md#exercise_options-replies";

const ASSUMED_201_UNSETTLED: &str = "ASSUMED: A 201 for a working order with no request of the caller pending";
const ASSUMED_201_FIRST: &str = "ASSUMED: A 201 that arrives before any status for the order";
const ASSUMED_10147_STATUS: &str =
    "ASSUMED: Cancel from a new connection an order filled on an earlier one (TWS and Gateway), and on Gateway one cancelled on an earlier one";
const ASSUMED_404: &str = "ASSUMED: A 404 and a locate hold on the short sale of a hard-to-borrow stock";
const ASSUMED_135: &str = "ASSUMED: A 135 for an order id TWS does not know";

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
const SOME_LAST: &[Last] = &[
    Last::ApiPending,
    Last::Working,
    Last::PendingCancel,
    Last::Filled,
    Last::Cancelled,
    Last::Inactive,
    Last::Other,
];
const NOT_CANCELLED: &[Last] = &[
    Last::None,
    Last::ApiPending,
    Last::Working,
    Last::PendingCancel,
    Last::Filled,
    Last::Inactive,
    Last::Other,
];
const ANY_PEND: &[Pend] = &[Pend::None, Pend::Place, Pend::Modify, Pend::Cancel];

enum Text {
    Any,
    Contains(&'static str),
    Lacks(&'static str),
}

enum Which {
    /// These codes.
    Codes(&'static [i32]),
    /// A notice of one of these categories that no row of listed codes covers.
    Category(&'static [NoticeCategory]),
}

enum Out {
    Is(Option<OrderMeaning>),
    /// `CancelRefused(InState)` with the state the text names.
    InState,
}

struct Row {
    name: &'static str,
    which: Which,
    text: Text,
    last: &'static [Last],
    pending: &'static [Pend],
    out: Out,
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

fn rows() -> Vec<Row> {
    use Which::{Category, Codes};
    vec![
        row(
            "pending creation",
            Codes(&[1104]),
            Text::Any,
            ANY_LAST,
            ANY_PEND,
            is(OrderMeaning::AwaitingCreation),
            &[NAMES_1104],
        ),
        row(
            "200 before creation",
            Codes(&[200]),
            Text::Any,
            &[Last::None, Last::ApiPending],
            ANY_PEND,
            is(rejected(false)),
            &[OUTAGE, NAMES_1104],
        ),
        row(
            "refused at entry",
            Codes(&[110, 10244, 10317]),
            Text::Any,
            ANY_LAST,
            &[Pend::Place],
            is(rejected(false)),
            &[BAND],
        ),
        row(
            "duplicate id on a new order",
            Codes(&[103]),
            Text::Any,
            ANY_LAST,
            &[Pend::Place],
            is(rejected(false)),
            &[BAND],
        ),
        row(
            "duplicate id on a change",
            Codes(&[103]),
            Text::Any,
            ANY_LAST,
            &[Pend::Modify],
            is(modify_refused(false)),
            &[MODIFYING],
        ),
        row(
            "discarded at entry",
            Codes(&[461, 10311]),
            Text::Any,
            ANY_LAST,
            &[Pend::Place],
            is(rejected(true)),
            &[DISCARDS],
        ),
        row(
            "201 after Inactive",
            Codes(&[201]),
            Text::Any,
            &[Last::Inactive],
            ANY_PEND,
            is(rejected(true)),
            &[REJECTED_201],
        ),
        row(
            "201 or 321 on a change to a working order",
            Codes(&[201, 321]),
            Text::Any,
            &[Last::Working],
            &[Pend::Modify],
            is(modify_refused(false)),
            &[REFUSED_MODIFIES],
        ),
        row(
            "201 after Filled",
            Codes(&[201]),
            Text::Any,
            &[Last::Filled],
            ANY_PEND,
            is(modify_refused(true)),
            &[MODIFYING],
        ),
        row(
            "201 on a working order with nothing pending",
            Codes(&[201]),
            Text::Any,
            &[Last::Working],
            &[Pend::None],
            is(OrderMeaning::Unsettled),
            &[ASSUMED_201_UNSETTLED],
        ),
        row(
            "201 before any status",
            Codes(&[201]),
            Text::Any,
            &[Last::None],
            ANY_PEND,
            is(rejected(true)),
            &[ASSUMED_201_FIRST],
        ),
        row(
            "321 on a new order",
            Codes(&[321]),
            Text::Any,
            ANY_LAST,
            &[Pend::Place],
            is(rejected(false)),
            &[COMBO, DELTA_NEUTRAL],
        ),
        row(
            "104 on a change",
            Codes(&[104]),
            Text::Any,
            ANY_LAST,
            ANY_PEND,
            is(modify_refused(true)),
            &[MODIFYING],
        ),
        row(
            "change refused, order working",
            Codes(&[105, 329, 434, 10067, 10241]),
            Text::Any,
            ANY_LAST,
            ANY_PEND,
            is(modify_refused(false)),
            &[MODIFYING, REFUSED_MODIFIES],
        ),
        row(
            "change refused under request id 0",
            Codes(&[355, 10242]),
            Text::Any,
            ANY_LAST,
            ANY_PEND,
            is(modify_refused(false)),
            &[MODIFYING, REFUSED_MODIFIES],
        ),
        row(
            "202 with a discard",
            Codes(&[202]),
            Text::Contains("discarded"),
            ANY_LAST,
            ANY_PEND,
            is(cancelled(true)),
            &[HELD, DISCARDS],
        ),
        row(
            "202 without a discard",
            Codes(&[202]),
            Text::Lacks("discarded"),
            ANY_LAST,
            ANY_PEND,
            is(cancelled(false)),
            &[CANCEL_IN_FLIGHT],
        ),
        row(
            "10147 for an order TWS never created",
            Codes(&[10147]),
            Text::Any,
            &[Last::None, Last::ApiPending],
            ANY_PEND,
            is(refused(CancelReply::NotFound)),
            &[CANCEL_REFUSALS, NAMES_1104],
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
            ANY_PEND,
            is(refused(CancelReply::NotFound)),
            &[ASSUMED_10147_STATUS],
        ),
        row(
            "10148 for a cancel in flight",
            Codes(&[10148]),
            Text::Contains("state: PendingCancel"),
            ANY_LAST,
            ANY_PEND,
            is(OrderMeaning::CancelInFlight),
            &[CANCEL_IN_FLIGHT],
        ),
        row(
            "10148 for another state",
            Codes(&[10148]),
            Text::Lacks("state: PendingCancel"),
            ANY_LAST,
            ANY_PEND,
            Out::InState,
            &[CANCEL_REFUSALS],
        ),
        row(
            "161 after Cancelled",
            Codes(&[161]),
            Text::Any,
            &[Last::Cancelled],
            ANY_PEND,
            is(cancelled(true)),
            &[HELD],
        ),
        row(
            "161 otherwise",
            Codes(&[161]),
            Text::Any,
            NOT_CANCELLED,
            ANY_PEND,
            is(OrderMeaning::Unsettled),
            &[CANCEL_IN_FLIGHT, EXT_OPERATOR],
        ),
        row(
            "10363 about a cancel",
            Codes(&[10363]),
            Text::Contains("CancelOrderRequest"),
            ANY_LAST,
            ANY_PEND,
            is(refused(CancelReply::Refused)),
            &[EXT_OPERATOR],
        ),
        row(
            "399 warning",
            Codes(&[399]),
            Text::Contains("Warning:"),
            ANY_LAST,
            ANY_PEND,
            is(OrderMeaning::Advisory),
            &[NON_US],
        ),
        row(
            "10349",
            Codes(&[10349]),
            Text::Any,
            ANY_LAST,
            ANY_PEND,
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
            &["LIBRARY: a code of the warning band, which never rejects; no recording shows it"],
        ),
        row(
            "404",
            Codes(&[404]),
            Text::Any,
            ANY_LAST,
            ANY_PEND,
            is(OrderMeaning::Working { hold: Some(Hold::Locate) }),
            &[ASSUMED_404],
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
            "another code of the band, new order",
            Category(&[NoticeCategory::OrderRejection]),
            Text::Any,
            &[Last::None],
            &[Pend::Place],
            is(rejected(false)),
            &["LIBRARY: ORDER_REJECTION_CODE_RANGE; a code no probe covered rejects a new order"],
        ),
        row(
            "another code of the band, no status and no new order",
            Category(&[NoticeCategory::OrderRejection]),
            Text::Any,
            &[Last::None],
            &[Pend::None, Pend::Modify, Pend::Cancel],
            is(OrderMeaning::Unsettled),
            &["LIBRARY: a code of the band proves nothing about an order TWS has told the caller of"],
        ),
        row(
            "another code of the band, after a status",
            Category(&[NoticeCategory::OrderRejection]),
            Text::Any,
            SOME_LAST,
            ANY_PEND,
            is(OrderMeaning::Unsettled),
            &["LIBRARY: a code of the band proves nothing about an order TWS has told the caller of"],
        ),
        row(
            "another order change code or error",
            Category(&[NoticeCategory::OrderChangeRejection, NoticeCategory::Error]),
            Text::Any,
            ANY_LAST,
            ANY_PEND,
            is(OrderMeaning::Unsettled),
            &["LIBRARY: NoticeCategory::Error proves nothing"],
        ),
        row(
            "a notice of no order category",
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
    ]
}

const TEXT_1104: &str = "Pending to create 2 orders: 55, 57";
const TEXT_200: &str = "No security definition has been found for the request";
const TEXT_110: &str = "The price does not conform to the minimum price variation for this contract.";
const TEXT_10244: &str = "Cash Quantity cannot be used for this order";
const TEXT_10317: &str = "The Cash Quantity size 0.229 does not conform to the minimum variation of 0.01 for this contract";
const TEXT_103_NEW: &str = "Duplicate order id: 1";
const TEXT_103_CHANGE: &str = "Duplicate order id: 5";
const TEXT_461: &str = "BUY 150 700 SEHK @ 320.00: Order size 150 is not correct; it should be a multiple of 100";
const TEXT_201_INVALID_PRICE: &str = "Order rejected - reason:Invalid Price";
const TEXT_201_TOO_LARGE: &str = "Your order is too large";
const TEXT_201_FILLED: &str = "Order rejected - reason:Order is already filled";
const TEXT_321_SIZE: &str = "Error validating request.-'v' : cause - The size value cannot be zero:";
const TEXT_321_EXCHANGE: &str = "Missing order exchange";
const TEXT_104: &str = "Cannot modify a filled order.";
const TEXT_105: &str = "Order being modified does not match the original order.";
const TEXT_329: &str = "Order modify failed. Cannot change to the new order type.STP";
const TEXT_434: &str = "The order size cannot be zero.";
const TEXT_10067: &str = "Stop price must be changed together with the trailing amount for a trailing order";
const TEXT_10241: &str = "Order Quantity is expressed in monetary terms. Modification is not supported via API.";
const TEXT_355: &str = "Order size does not conform to market rule.";
const TEXT_10242: &str = "Fractional-sized order cannot be modified via API.";
const TEXT_202_DISCARDED: &str = "Order Canceled - reason:Order was discarded.";
const TEXT_202_PLAIN: &str = "Order Canceled - reason:";
const TEXT_10147: &str = "OrderId 52 that needs to be cancelled is not found.";
const TEXT_10148_IN_FLIGHT: &str = "OrderId 5 that needs to be cancelled cannot be cancelled, state: PendingCancel.";
const TEXT_10148_FILLED: &str = "OrderId 1 that needs to be cancelled cannot be cancelled, state: Filled.";
const TEXT_10148_CANCELLED: &str = "OrderId 1 that needs to be cancelled cannot be cancelled, state: Cancelled.";
const TEXT_10148_UNKNOWN: &str = "OrderId 1 that needs to be cancelled cannot be cancelled, state: Frozen.";
const TEXT_10148_NONE: &str = "Order 1 cannot be cancelled.";
const TEXT_161: &str = "Cancel attempted when order is not in a cancellable state.  Order permId =1567012359";
const TEXT_10363_CANCEL: &str = "Non-ASCII symbol in field CancelOrderRequest.orderCancel.extOperator";
const TEXT_10363_PLACE: &str = "Non-ASCII symbol in field PlaceOrderRequest.order.extOperator";
const TEXT_399_WARNING: &str = "Warning: Your order will not be placed at the exchange until 2026-11-25 09:30:00 Hongkong";
const TEXT_399_PLAIN: &str = "Order Message: SELL 1,000 USD";
const TEXT_10349: &str = "Order TIF was set to DAY based on order preset.";

/// Every code the rows list, with the texts that tell its rows apart, then a sample of codes no
/// row lists: one in the band, one error, and one of each category no order notice belongs to.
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
        (10311, "This order will be directly routed to TSEJ."),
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
        (202, TEXT_202_PLAIN),
        (10147, TEXT_10147),
        (10148, TEXT_10148_IN_FLIGHT),
        (10148, TEXT_10148_FILLED),
        (10148, TEXT_10148_CANCELLED),
        (10148, TEXT_10148_UNKNOWN),
        (10148, TEXT_10148_NONE),
        (161, TEXT_161),
        (10363, TEXT_10363_CANCEL),
        (10363, TEXT_10363_PLACE),
        (399, TEXT_399_WARNING),
        (399, TEXT_399_PLAIN),
        (10349, TEXT_10349),
        (2109, "Order Event Warning: Attribute 'Outside Regular Trading Hours' is ignored"),
        (404, "Order held while securities are located."),
        (135, "Can't find order with id =5"),
        (388, "Order size 50 does not conform to the lot size."),
        (320, "Server error when reading an API client request."),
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

impl Text {
    fn covers(&self, text: &str) -> bool {
        match self {
            Text::Any => true,
            Text::Contains(part) => text.contains(part),
            Text::Lacks(part) => !text.contains(part),
        }
    }
}

impl Row {
    fn covers(&self, code: i32, text: &str, last: Last, pending: Pend) -> bool {
        let who = match &self.which {
            Which::Codes(codes) => codes.contains(&code),
            Which::Category(categories) => categories.contains(&test_notice(code, text).category()),
        };
        who && self.text.covers(text) && self.last.contains(&last) && self.pending.contains(&pending)
    }

    fn meaning(&self, text: &str) -> Option<OrderMeaning> {
        match &self.out {
            Out::Is(meaning) => meaning.clone(),
            Out::InState => {
                let state = ["Filled", "Cancelled", "Frozen"]
                    .iter()
                    .find(|state| text.contains(&format!("state: {state}")))
                    .map(|state| state.parse::<OrderStatusKind>().unwrap());
                Some(refused(CancelReply::InState { state }))
            }
        }
    }
}

/// The rows that cover a combination: the rows of listed codes, or, when none does, the rows of
/// its category.
fn covering<'a>(rows: &'a [Row], code: i32, text: &str, last: Last, pending: Pend) -> Vec<&'a Row> {
    let hit = |codes: bool| {
        rows.iter()
            .filter(|row| matches!(row.which, Which::Codes(_)) == codes && row.covers(code, text, last, pending))
            .collect::<Vec<_>>()
    };
    let listed = hit(true);
    if listed.is_empty() {
        hit(false)
    } else {
        listed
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
                assert_eq!(
                    meaning_of(code, text, last.as_ref(), pending),
                    covering[0].meaning(text),
                    "{code} {text:?}, last {last:?}, pending {pending:?}: row {:?}",
                    covering[0].name
                );
                combinations += 1;
            }
        }
    }
    assert_eq!(combinations, 44 * 11 * 4);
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
    use OrderRequest::{Modify, Place};
    let working = Some(OrderStatusKind::Submitted);
    let state = |state| Some(refused(CancelReply::InState { state }));
    vec![
        (
            "pending creation",
            1104,
            TEXT_1104,
            true,
            None,
            None,
            Some(OrderMeaning::AwaitingCreation),
        ),
        (
            "200 before creation",
            200,
            TEXT_200,
            true,
            Some(OrderStatusKind::ApiPending),
            None,
            Some(rejected(false)),
        ),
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
            Some(OrderStatusKind::Inactive),
            None,
            Some(rejected(true)),
        ),
        (
            "201 or 321 on a change to a working order",
            321,
            TEXT_321_SIZE,
            true,
            working.clone(),
            Some(Modify),
            Some(modify_refused(false)),
        ),
        (
            "201 after Filled",
            201,
            TEXT_201_FILLED,
            true,
            Some(OrderStatusKind::Filled),
            None,
            Some(modify_refused(true)),
        ),
        (
            "201 on a working order with nothing pending",
            201,
            TEXT_201_INVALID_PRICE,
            false,
            working,
            None,
            Some(OrderMeaning::Unsettled),
        ),
        (
            "201 before any status",
            201,
            TEXT_201_INVALID_PRICE,
            false,
            None,
            None,
            Some(rejected(true)),
        ),
        (
            "321 on a new order",
            321,
            TEXT_321_EXCHANGE,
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
            Some(OrderStatusKind::Cancelled),
            Some(Modify),
            Some(modify_refused(true)),
        ),
        (
            "change refused, order working",
            329,
            TEXT_329,
            true,
            Some(OrderStatusKind::Submitted),
            Some(Modify),
            Some(modify_refused(false)),
        ),
        (
            "change refused under request id 0",
            355,
            TEXT_355,
            true,
            Some(OrderStatusKind::Submitted),
            Some(Modify),
            Some(modify_refused(false)),
        ),
        ("202 with a discard", 202, TEXT_202_DISCARDED, true, None, None, Some(cancelled(true))),
        ("202 without a discard", 202, TEXT_202_PLAIN, true, None, None, Some(cancelled(false))),
        (
            "10147 for an order TWS never created",
            10147,
            TEXT_10147,
            true,
            None,
            Some(OrderRequest::Cancel),
            Some(refused(CancelReply::NotFound)),
        ),
        (
            "10147 after a status",
            10147,
            TEXT_10147,
            false,
            Some(OrderStatusKind::Filled),
            Some(OrderRequest::Cancel),
            Some(refused(CancelReply::NotFound)),
        ),
        (
            "10148 for a cancel in flight",
            10148,
            TEXT_10148_IN_FLIGHT,
            true,
            Some(OrderStatusKind::PendingCancel),
            None,
            Some(OrderMeaning::CancelInFlight),
        ),
        (
            "10148 for another state",
            10148,
            TEXT_10148_FILLED,
            true,
            Some(OrderStatusKind::Filled),
            Some(OrderRequest::Cancel),
            state(Some(OrderStatusKind::Filled)),
        ),
        (
            "161 after Cancelled",
            161,
            TEXT_161,
            true,
            Some(OrderStatusKind::Cancelled),
            None,
            Some(cancelled(true)),
        ),
        (
            "161 otherwise",
            161,
            TEXT_161,
            false,
            Some(OrderStatusKind::PendingCancel),
            None,
            Some(OrderMeaning::Unsettled),
        ),
        (
            "10363 about a cancel",
            10363,
            TEXT_10363_CANCEL,
            false,
            Some(OrderStatusKind::Submitted),
            Some(OrderRequest::Cancel),
            Some(refused(CancelReply::Refused)),
        ),
        (
            "399 warning",
            399,
            TEXT_399_WARNING,
            true,
            None,
            Some(Place),
            Some(OrderMeaning::Advisory),
        ),
        ("10349", 10349, TEXT_10349, true, None, Some(Place), Some(OrderMeaning::Advisory)),
        (
            "2109",
            2109,
            "Order Event Warning: Attribute 'Outside Regular Trading Hours' is ignored",
            false,
            None,
            Some(Place),
            Some(OrderMeaning::Advisory),
        ),
        (
            "404",
            404,
            "Order held while securities are located.",
            false,
            None,
            Some(Place),
            Some(OrderMeaning::Working { hold: Some(Hold::Locate) }),
        ),
        (
            "135",
            135,
            "Can't find order with id =5",
            false,
            None,
            Some(OrderRequest::Cancel),
            Some(OrderMeaning::Unsettled),
        ),
        (
            "another code of the band, new order",
            320,
            "Server error when reading an API client request.",
            false,
            None,
            Some(Place),
            Some(rejected(false)),
        ),
        (
            "another code of the band, no status and no new order",
            320,
            "Server error when reading an API client request.",
            false,
            None,
            Some(Modify),
            Some(OrderMeaning::Unsettled),
        ),
        (
            "another code of the band, after a status",
            399,
            TEXT_399_PLAIN,
            false,
            Some(OrderStatusKind::Submitted),
            Some(Place),
            Some(OrderMeaning::Unsettled),
        ),
        (
            "another order change code or error",
            10363,
            TEXT_10363_PLACE,
            false,
            None,
            Some(Place),
            Some(OrderMeaning::Unsettled),
        ),
        (
            "a notice of no order category",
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

/// Each row cites evidence, and a text marked as TWS sent it is recorded under one of the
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
fn docs_mirror_the_order_frame_table() {
    let mut table =
        String::from("| Row | Notice | Text | Last status | Pending | Meaning | Evidence |\n| --- | --- | --- | --- | --- | --- | --- |\n");
    for row in rows() {
        let notice = match &row.which {
            Which::Codes(codes) => codes.iter().map(i32::to_string).collect::<Vec<_>>().join(", "),
            Which::Category(categories) => format!("another code, category {categories:?}").replace('[', "").replace(']', ""),
        };
        let text = match &row.text {
            Text::Any => "any".to_string(),
            Text::Contains(part) => format!("has `{part}`"),
            Text::Lacks(part) => format!("lacks `{part}`"),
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
    spec_evidence::assert_mirrored("order frames", &table);
}
