use super::{OrderStatus, OrderStatusKind};
use crate::common::state_machine::warn_spec_gap;
use crate::messages::{CancelReply, Notice, NoticeCategory, ORDER_CREATION_PENDING_CODE};

/// One frame TWS sent about an order, for [`order_meaning`].
#[derive(Clone, Copy, Debug)]
#[non_exhaustive]
pub enum OrderFrame<'a> {
    /// A notice about the order: an error, a warning, or a confirmation.
    Notice(&'a Notice),
    /// An `OrderStatus` frame for the order.
    Status(&'a OrderStatus),
}

/// What the caller knows of an order when a frame about it arrives, for [`order_meaning`].
///
/// The same frame can mean different things for different orders. A 201 after an
/// [`Inactive`](OrderStatusKind::Inactive) status rejects the order. A 201 after a working status
/// rejects only a change to it, and the order goes on working. The last status TWS sent for the
/// order and the request the caller has not seen answered tell the two apart.
///
/// Both fields are the caller's to keep. A stale `last_status` gives a wrong meaning, and the
/// function cannot check it.
#[derive(Clone, Copy, Debug, Default)]
pub struct OrderContext<'a> {
    /// The last status TWS sent for the order before this frame, or `None` when TWS sent none.
    pub last_status: Option<&'a OrderStatus>,
    /// The caller's own request for the order that TWS has not answered, or `None`.
    pub pending: Option<OrderRequest>,
}

/// A request the caller sent for an order, in [`OrderContext::pending`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OrderRequest {
    /// A new order, sent with `place_order` under an order id TWS has not seen.
    Place,
    /// A change to an order, sent with `place_order` under the id of an existing order.
    Modify,
    /// A cancel, sent with `cancel_order`.
    Cancel,
}

/// What a frame says about an order, from [`order_meaning`].
///
/// The meaning is what the frame and its context establish, not what became of the order:
/// [`Unsettled`](Self::Unsettled) is the answer when they do not say, and the caller then reads
/// the order lists. `docs/state-machines.md` lists every frame with the meaning it gets and the
/// recording that shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum OrderMeaning {
    /// TWS has the order but has not created it at IB. It is neither created nor refused.
    AwaitingCreation,
    /// The order works at IB, held or not.
    Working {
        /// Why TWS holds the order, or `None` when it is not held.
        hold: Option<Hold>,
    },
    /// A cancel is in flight, whether the caller asked for it or not. The order can still fill
    /// or go back to working.
    CancelInFlight,
    /// The order filled. A fill can leave a quantity in `remaining`: TWS cancels the rest of an
    /// order sized in cash.
    Filled,
    /// The order is cancelled.
    Cancelled {
        /// TWS's 202 reason says it discarded the order rather than cancel it at the exchange:
        /// a held order, or one TWS refused at entry (461, 10311).
        discarded: bool,
    },
    /// TWS refused the order.
    Rejected {
        /// TWS holds a record of the order, with a permanent id. When `false`, TWS created
        /// nothing, and a cancel of the id draws 10147.
        created: bool,
    },
    /// TWS refused a change to the order. The order is as it was.
    ModifyRefused {
        /// The order had already ended.
        finished: bool,
    },
    /// TWS refused a cancel, or could not settle it.
    CancelRefused(CancelReply),
    /// TWS goes on with the order and tells the caller something about it. The order's state
    /// does not change.
    Advisory,
    /// The frame is one the table knows, or a notice that proves nothing, and the context is
    /// not one where a recording shows what it means. Read the order lists.
    Unsettled,
    /// An `OrderStatus` with a status string this version of the crate does not model
    /// ([`OrderStatusKind::Unknown`]).
    Unmodeled,
}

/// Why TWS holds an order that works at IB, in [`OrderMeaning::Working`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Hold {
    /// TWS sent the order on and has had no answer yet (status `PendingSubmit`).
    Unacknowledged,
    /// A simulated order waits for its trigger.
    Trigger,
    /// A short sale waits for shares to borrow.
    Locate,
}

/// What `frame` means for an order, given what the caller knows of it, or `None` when the
/// frame concerns no order.
///
/// A frame's meaning often depends on context. The notice 201 rejects a new order and also
/// refuses a change to a working one, and a 161 follows a cancel that ended the order as well
/// as one that changed nothing. `context` supplies the last status and the pending request that
/// tell these apart. A row of the table gives a definite meaning only for the contexts where a
/// recording shows the frame; the answer for every other context is
/// [`Unsettled`](OrderMeaning::Unsettled).
///
/// - **`None`**: a notice of a category that never concerns an order (connectivity, data farm,
///   request, and data advisory notices) whose code the table does not list. A status frame
///   always gets `Some`.
/// - **`Unsettled`**: a code or status the table lists, in a context no recording shows, or a
///   notice that proves nothing about an order, such as an unlisted code of the order-rejection
///   range. The caller reads the order lists.
/// - **`Advisory`**: TWS goes on with the order: a 399 with a `Warning:` line, a 10349, and a
///   2109. It changes nothing about the order's state, and an `Advisory` is not a status.
///
/// The rows are in [`docs/state-machines.md`](https://github.com/wboayue/rust-ibapi/blob/main/docs/state-machines.md#order-frames),
/// each with the recording that shows it, or a note that none does yet.
///
/// Pass a 1104 only for an order it names ([`Notice::pending_order_ids`]); the notice carries
/// the ids in its text and nowhere else. A 355 and a 10242 arrive under request id 0 and name no
/// order: pass them for the order of the one modify the caller has pending, and only when it has
/// exactly one.
///
/// # Examples
///
/// ```
/// use ibapi::orders::{order_meaning, OrderContext, OrderFrame, OrderMeaning, OrderRequest, OrderStatus, OrderStatusKind};
/// use ibapi::Notice;
///
/// let notice = Notice {
///     request_id: Some(7),
///     code: 201,
///     message: "Order rejected - reason:Invalid Price".into(),
///     error_time: None,
///     advanced_order_reject_json: String::new(),
/// };
///
/// // The order was working and the caller had sent a change: the change is refused.
/// let working = OrderStatus { status: OrderStatusKind::Submitted, ..Default::default() };
/// let context = OrderContext { last_status: Some(&working), pending: Some(OrderRequest::Modify) };
/// assert_eq!(
///     order_meaning(OrderFrame::Notice(&notice), &context),
///     Some(OrderMeaning::ModifyRefused { finished: false })
/// );
///
/// // The order had an Inactive status: TWS rejected the order itself.
/// let inactive = OrderStatus { status: OrderStatusKind::Inactive, ..Default::default() };
/// let context = OrderContext { last_status: Some(&inactive), pending: Some(OrderRequest::Place) };
/// assert_eq!(
///     order_meaning(OrderFrame::Notice(&notice), &context),
///     Some(OrderMeaning::Rejected { created: true })
/// );
/// ```
pub fn order_meaning(frame: OrderFrame<'_>, context: &OrderContext<'_>) -> Option<OrderMeaning> {
    match frame {
        OrderFrame::Notice(notice) => notice_meaning(notice, context),
        OrderFrame::Status(status) => Some(status_meaning(status, context)),
    }
}

fn when(condition: bool, meaning: OrderMeaning) -> OrderMeaning {
    if condition {
        meaning
    } else {
        OrderMeaning::Unsettled
    }
}

fn is_working(status: Option<&OrderStatusKind>) -> bool {
    matches!(
        status,
        Some(OrderStatusKind::PendingSubmit | OrderStatusKind::PreSubmitted | OrderStatusKind::Submitted)
    )
}

fn notice_meaning(notice: &Notice, context: &OrderContext<'_>) -> Option<OrderMeaning> {
    let last = context.last_status.map(|status| &status.status);
    let pending = context.pending;
    let working = is_working(last);
    let unacknowledged = matches!(last, None | Some(OrderStatusKind::ApiPending));
    let placing = matches!(pending, None | Some(OrderRequest::Place));
    let first_place = last.is_none() && pending == Some(OrderRequest::Place);
    let modifying = pending == Some(OrderRequest::Modify);

    if let Some(reply) = notice.cancel_reply() {
        return Some(cancel_meaning(notice, reply, last, pending));
    }

    let meaning = match notice.code {
        ORDER_CREATION_PENDING_CODE => when(unacknowledged, OrderMeaning::AwaitingCreation),
        200 => when(unacknowledged && placing, OrderMeaning::Rejected { created: false }),
        110 | 10244 | 10317 => when(first_place, OrderMeaning::Rejected { created: false }),
        103 => match (last, pending) {
            (None, Some(OrderRequest::Place)) => OrderMeaning::Rejected { created: false },
            (None, Some(OrderRequest::Modify)) => OrderMeaning::ModifyRefused { finished: false },
            _ => OrderMeaning::Unsettled,
        },
        461 | 10311 => when(first_place, OrderMeaning::Rejected { created: true }),
        201 => match (last, pending) {
            (Some(OrderStatusKind::Inactive) | None, None | Some(OrderRequest::Place)) => OrderMeaning::Rejected { created: true },
            (Some(OrderStatusKind::Filled), Some(OrderRequest::Modify)) => OrderMeaning::ModifyRefused { finished: true },
            (_, Some(OrderRequest::Modify)) if working => OrderMeaning::ModifyRefused { finished: false },
            (_, None) if working => {
                warn_gap(notice, last, pending);
                OrderMeaning::Unsettled
            }
            _ => OrderMeaning::Unsettled,
        },
        321 => match (last, pending) {
            (None, Some(OrderRequest::Place)) => OrderMeaning::Rejected { created: false },
            (_, Some(OrderRequest::Modify)) if working => OrderMeaning::ModifyRefused { finished: false },
            _ => OrderMeaning::Unsettled,
        },
        104 => when(
            modifying
                && matches!(
                    last,
                    Some(OrderStatusKind::Cancelled | OrderStatusKind::Filled | OrderStatusKind::Inactive)
                ),
            OrderMeaning::ModifyRefused { finished: true },
        ),
        105 | 329 | 434 | 10067 | 10241 | 355 | 10242 => when(modifying && working, OrderMeaning::ModifyRefused { finished: false }),
        399 => when(first_place && notice.is_warning(), OrderMeaning::Advisory),
        10349 => when(first_place, OrderMeaning::Advisory),
        2109 => OrderMeaning::Advisory,
        404 => when(unacknowledged || working, OrderMeaning::Working { hold: Some(Hold::Locate) }),
        135 => {
            warn_gap(notice, last, pending);
            OrderMeaning::Unsettled
        }
        10363 => OrderMeaning::Unsettled,
        _ => {
            return match notice.category() {
                NoticeCategory::OrderRejection | NoticeCategory::OrderChangeRejection | NoticeCategory::Error => Some(OrderMeaning::Unsettled),
                NoticeCategory::Cancellation
                | NoticeCategory::Warning
                | NoticeCategory::SystemMessage
                | NoticeCategory::RequestError
                | NoticeCategory::DataAdvisory => None,
            };
        }
    };
    Some(meaning)
}

fn cancel_meaning(notice: &Notice, reply: CancelReply, last: Option<&OrderStatusKind>, pending: Option<OrderRequest>) -> OrderMeaning {
    let cancelling = pending == Some(OrderRequest::Cancel);
    let after_cancelled = last == Some(&OrderStatusKind::Cancelled) && matches!(pending, None | Some(OrderRequest::Cancel));
    let states = |state: &str| notice.message.contains(&format!("state: {state}"));
    match &reply {
        CancelReply::Cancelled { discarded } => match notice.message.split_once("reason:").map(|(_, reason)| reason.trim()) {
            Some("") => when(after_cancelled && !discarded, OrderMeaning::Cancelled { discarded: false }),
            Some(reason) => when(
                after_cancelled && *discarded && reason.contains("discarded"),
                OrderMeaning::Cancelled { discarded: true },
            ),
            None => OrderMeaning::Unsettled,
        },
        CancelReply::NotFound => when(cancelling, OrderMeaning::CancelRefused(reply)),
        CancelReply::InState { state } => match state {
            Some(OrderStatusKind::PendingCancel) => when(
                cancelling && states("PendingCancel") && (is_working(last) || last == Some(&OrderStatusKind::PendingCancel)),
                OrderMeaning::CancelInFlight,
            ),
            Some(OrderStatusKind::Filled) => when(
                cancelling && states("Filled") && last == Some(&OrderStatusKind::Filled),
                OrderMeaning::CancelRefused(reply),
            ),
            Some(OrderStatusKind::Cancelled) => when(
                cancelling && states("Cancelled") && matches!(last, None | Some(OrderStatusKind::Cancelled)),
                OrderMeaning::CancelRefused(reply),
            ),
            Some(OrderStatusKind::Unknown(_)) | None => when(cancelling, OrderMeaning::CancelRefused(reply)),
            Some(_) => OrderMeaning::Unsettled,
        },
        CancelReply::Inconclusive => when(after_cancelled, OrderMeaning::Cancelled { discarded: true }),
        CancelReply::Refused => when(cancelling && is_working(last), OrderMeaning::CancelRefused(reply)),
    }
}

fn status_meaning(status: &OrderStatus, context: &OrderContext<'_>) -> OrderMeaning {
    let last = context.last_status.map(|status| &status.status);
    let pending = context.pending;
    let working = is_working(last);
    let entering = last.is_none() || working;
    let held = status.why_held.as_str();
    let filled = status.filled > 0.0;
    let answering = matches!(pending, None | Some(OrderRequest::Place));
    let working_or_pending_cancel = working || last == Some(&OrderStatusKind::PendingCancel);
    let cancelling = pending == Some(OrderRequest::Cancel);

    match &status.status {
        OrderStatusKind::ApiPending => when(held.is_empty() && !filled && last.is_none() && answering, OrderMeaning::AwaitingCreation),
        OrderStatusKind::PendingSubmit => when(
            held.is_empty() && entering && !cancelling,
            OrderMeaning::Working {
                hold: Some(Hold::Unacknowledged),
            },
        ),
        OrderStatusKind::PreSubmitted | OrderStatusKind::Submitted => match held {
            "" => when(entering && !cancelling, OrderMeaning::Working { hold: None }),
            "trigger" if status.status == OrderStatusKind::PreSubmitted => {
                when(!filled && entering && answering, OrderMeaning::Working { hold: Some(Hold::Trigger) })
            }
            _ => OrderMeaning::Unsettled,
        },
        OrderStatusKind::PendingCancel => when(held.is_empty() && entering && cancelling, OrderMeaning::CancelInFlight),
        OrderStatusKind::Filled => when(held.is_empty() && filled && working_or_pending_cancel, OrderMeaning::Filled),
        OrderStatusKind::Cancelled => when(
            held.is_empty() && working_or_pending_cancel && cancelling,
            OrderMeaning::Cancelled { discarded: false },
        ),
        OrderStatusKind::ApiCancelled => when(
            held.is_empty() && !filled && unacknowledged(last) && cancelling,
            OrderMeaning::Cancelled { discarded: false },
        ),
        OrderStatusKind::Inactive => match held {
            "" if !filled && entering && pending == Some(OrderRequest::Place) => OrderMeaning::Rejected { created: true },
            "locate" if !filled && (unacknowledged(last) || working) => OrderMeaning::Working { hold: Some(Hold::Locate) },
            _ => OrderMeaning::Unsettled,
        },
        OrderStatusKind::Unknown(_) => OrderMeaning::Unmodeled,
    }
}

fn unacknowledged(last: Option<&OrderStatusKind>) -> bool {
    matches!(last, None | Some(OrderStatusKind::ApiPending))
}

fn warn_gap(notice: &Notice, last: Option<&OrderStatusKind>, pending: Option<OrderRequest>) {
    let state = format!(
        "last status {}, pending {}",
        last.map_or("none", OrderStatusKind::as_str),
        pending.map_or("none".to_string(), |request| format!("{request:?}"))
    );
    warn_spec_gap("order frames", &state, notice);
}

#[cfg(test)]
#[path = "meaning_tests.rs"]
mod tests;
