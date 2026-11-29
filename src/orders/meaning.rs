use super::{OrderStatus, OrderStatusKind};
use crate::messages::{CancelReply, Notice, NoticeCategory, ORDER_CREATION_PENDING_CODE};

/// One frame TWS sent about an order, for [`order_meaning`].
#[derive(Clone, Copy, Debug)]
#[non_exhaustive]
pub enum OrderFrame<'a> {
    /// A notice about the order: an error, a warning, or a confirmation.
    Notice(&'a Notice),
}

/// What the caller knows of an order when a frame about it arrives, for [`order_meaning`].
///
/// The same code can mean different things for different orders. A 201 after an
/// [`Inactive`](OrderStatusKind::Inactive) status rejects the order. A 201 after a working
/// status rejects only a change to it, and the order goes on working. The last status
/// TWS sent for the order and the request the caller has not seen answered tell the two apart.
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
#[non_exhaustive]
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
    /// The order filled.
    Filled,
    /// The order is cancelled.
    Cancelled {
        /// TWS discarded the order rather than cancel it at the exchange: a held order, or one
        /// TWS never sent on.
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
    /// TWS goes on with the order and tells the caller something about it.
    Advisory,
    /// The frame and its context do not say what became of the order. Read the order lists.
    Unsettled,
    /// A status or cancel reply this version of the crate does not model.
    Unmodeled,
}

/// Why TWS holds an order that works at IB, in [`OrderMeaning::Working`].
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Hold {
    /// TWS sent the order on and has had no answer yet (status `PendingSubmit`).
    Unacknowledged,
    /// A simulated order waits for its trigger.
    Trigger,
    /// A short sale waits for shares to borrow.
    Locate,
    /// Any other reason TWS gives, as it sent it.
    Other(String),
}

/// What `frame` means for an order, given what the caller knows of it, or `None` when the
/// frame is not about an order.
///
/// A notice for an order is a code, and a code often does not settle what became of the order:
/// 201 rejects a new order and also refuses a change to a working one, and 161 follows a
/// cancel that ended the order as well as one that changed nothing. `context` supplies the last
/// status and the pending request that tell these apart. A notice that none of the table's rows
/// covers is [`Unsettled`](OrderMeaning::Unsettled), and a notice that cannot concern an order,
/// such as a data farm status, is `None`.
///
/// The rows are in [`docs/state-machines.md`](https://github.com/wboayue/rust-ibapi/blob/main/docs/state-machines.md#order-frames),
/// each with the recording that shows it, or a note that none does yet.
///
/// Pass a 1104 only for an order it names ([`Notice::pending_order_ids`]); the notice does not
/// carry the order id elsewhere.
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
/// let context = OrderContext { last_status: Some(&inactive), pending: None };
/// assert_eq!(
///     order_meaning(OrderFrame::Notice(&notice), &context),
///     Some(OrderMeaning::Rejected { created: true })
/// );
/// ```
pub fn order_meaning(frame: OrderFrame<'_>, context: &OrderContext<'_>) -> Option<OrderMeaning> {
    match frame {
        OrderFrame::Notice(notice) => notice_meaning(notice, context),
    }
}

fn notice_meaning(notice: &Notice, context: &OrderContext<'_>) -> Option<OrderMeaning> {
    let last = context.last_status.map(|status| &status.status);
    let pending = context.pending;
    let working = matches!(
        last,
        Some(OrderStatusKind::PendingSubmit | OrderStatusKind::PreSubmitted | OrderStatusKind::Submitted)
    );

    if let Some(reply) = notice.cancel_reply() {
        return Some(cancel_meaning(reply, last));
    }

    let row = match notice.code {
        ORDER_CREATION_PENDING_CODE => Some(OrderMeaning::AwaitingCreation),
        200 if matches!(last, None | Some(OrderStatusKind::ApiPending)) => Some(OrderMeaning::Rejected { created: false }),
        110 | 10244 | 10317 if pending == Some(OrderRequest::Place) => Some(OrderMeaning::Rejected { created: false }),
        103 => match pending {
            Some(OrderRequest::Place) => Some(OrderMeaning::Rejected { created: false }),
            Some(OrderRequest::Modify) => Some(OrderMeaning::ModifyRefused { finished: false }),
            Some(OrderRequest::Cancel) | None => None,
        },
        461 | 10311 if pending == Some(OrderRequest::Place) => Some(OrderMeaning::Rejected { created: true }),
        201 => match last {
            Some(OrderStatusKind::Inactive) | None => Some(OrderMeaning::Rejected { created: true }),
            Some(OrderStatusKind::Filled) => Some(OrderMeaning::ModifyRefused { finished: true }),
            Some(_) if working => match pending {
                Some(OrderRequest::Modify) => Some(OrderMeaning::ModifyRefused { finished: false }),
                None => Some(OrderMeaning::Unsettled),
                Some(OrderRequest::Place | OrderRequest::Cancel) => None,
            },
            Some(_) => None,
        },
        321 => match pending {
            Some(OrderRequest::Place) => Some(OrderMeaning::Rejected { created: false }),
            Some(OrderRequest::Modify) if working => Some(OrderMeaning::ModifyRefused { finished: false }),
            Some(OrderRequest::Modify | OrderRequest::Cancel) | None => None,
        },
        104 => Some(OrderMeaning::ModifyRefused { finished: true }),
        105 | 329 | 434 | 10067 | 10241 | 355 | 10242 => Some(OrderMeaning::ModifyRefused { finished: false }),
        399 | 10349 | 2109 if notice.is_warning() => Some(OrderMeaning::Advisory),
        404 => Some(OrderMeaning::Working { hold: Some(Hold::Locate) }),
        135 => Some(OrderMeaning::Unsettled),
        _ => None,
    };
    row.or_else(|| match notice.category() {
        NoticeCategory::OrderRejection if last.is_none() && pending == Some(OrderRequest::Place) => Some(OrderMeaning::Rejected { created: false }),
        NoticeCategory::OrderRejection | NoticeCategory::OrderChangeRejection | NoticeCategory::Error => Some(OrderMeaning::Unsettled),
        NoticeCategory::Cancellation
        | NoticeCategory::Warning
        | NoticeCategory::SystemMessage
        | NoticeCategory::RequestError
        | NoticeCategory::DataAdvisory => None,
    })
}

fn cancel_meaning(reply: CancelReply, last: Option<&OrderStatusKind>) -> OrderMeaning {
    match reply {
        CancelReply::Cancelled { discarded } => OrderMeaning::Cancelled { discarded },
        CancelReply::InState {
            state: Some(OrderStatusKind::PendingCancel),
        } => OrderMeaning::CancelInFlight,
        CancelReply::Inconclusive if last == Some(&OrderStatusKind::Cancelled) => OrderMeaning::Cancelled { discarded: true },
        CancelReply::Inconclusive => OrderMeaning::Unsettled,
        CancelReply::NotFound | CancelReply::InState { .. } | CancelReply::Refused => OrderMeaning::CancelRefused(reply),
    }
}

#[cfg(test)]
#[path = "meaning_tests.rs"]
mod tests;
