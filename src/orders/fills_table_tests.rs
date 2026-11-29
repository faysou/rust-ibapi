use super::*;
use crate::common::state_machine::take_gaps;
use crate::common::test_utils::spec_evidence;
use crate::contracts::{ComboLeg, Contract, SecurityType};
use crate::orders::{Execution, OptionExerciseType};

const MAX_WAIT: Duration = Duration::from_secs(5);
const MEMORY: usize = 6;

const PLAIN: &str = "0000e1a7.0001.01";
const PERM: i64 = 1290491156;
const COMBO: &str = "0000e1a7.6b0717ad.01.01";
const LEG: &str = "0000e1a7.6b0717ad.02.01";
const LATER: &str = "0000e1a7.6b0717ad.02.02";
const LEG_CONTRACT: i32 = 100;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum S {
    Unknown,
    ExecutionWaiting,
    ReportWaiting,
    PartHeld,
    PartReported,
    Unreported,
    Reported,
    Superseded,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum C {
    None,
    Open,
    Closing,
    Corrected,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum E {
    Execution,
    ExecutionBare,
    Report,
    Expiry,
    BeforeExpiry,
    PutBack,
    ReplyExecution,
    ReplyReport,
    ReplyBoth,
    Eviction,
    MissingPart,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Out {
    Nothing,
    Filled,
    FillBare,
    ComboFill,
    Waiting,
    Paired,
    PairedCombo,
    ComboPending,
    Late,
    Duplicate,
    UnpairedExecutions,
    UnpairedReports,
    UnpairedFills,
    UnpairedFillsOther,
    TakenBack,
    GivenBack,
    ReplyFill,
    ReplyFillBare,
    ReplyComboFill,
}

const STATES: &[S] = &[
    S::Unknown,
    S::ExecutionWaiting,
    S::ReportWaiting,
    S::PartHeld,
    S::PartReported,
    S::Unreported,
    S::Reported,
    S::Superseded,
];
const COMBOS: &[C] = &[C::None, C::Open, C::Closing, C::Corrected];
const EVENTS: &[E] = &[
    E::Execution,
    E::ExecutionBare,
    E::Report,
    E::Expiry,
    E::BeforeExpiry,
    E::PutBack,
    E::ReplyExecution,
    E::ReplyReport,
    E::ReplyBoth,
    E::Eviction,
    E::MissingPart,
];

fn data(id: &str, bare: bool) -> ExecutionData {
    ExecutionData {
        contract: Contract {
            contract_id: LEG_CONTRACT,
            security_type: (id == COMBO).then_some(SecurityType::Spread),
            ..Default::default()
        },
        execution: Execution {
            execution_id: id.to_string(),
            perm_id: if id == PLAIN || id.starts_with('y') { 0 } else { PERM },
            shares: 1.0,
            option_exercise_type: if bare { OptionExerciseType::Exercise } else { OptionExerciseType::None },
            ..Default::default()
        },
        ..Default::default()
    }
}

fn report(id: &str) -> CommissionAndFeesReport {
    CommissionAndFeesReport {
        execution_id: id.to_string(),
        commission_and_fees: 1.25,
        ..Default::default()
    }
}

struct Scenario {
    matcher: FillMatcher,
    start: Instant,
    id: &'static str,
}

impl Scenario {
    fn push(&mut self, id: &str) -> Option<Fill> {
        self.matcher.push_execution_at(data(id, false), self.start)
    }

    fn report(&mut self, id: &str) -> ReportMatch {
        self.matcher.push_report_at(report(id), self.start)
    }

    fn expire_all(&mut self) {
        self.matcher.take_expired_at(Duration::ZERO, self.start);
    }
}

fn build(state: S, combo: C) -> Option<Scenario> {
    let id = match (combo, state) {
        (C::None, _) => PLAIN,
        (_, S::PartHeld) => COMBO,
        _ => LEG,
    };
    let mut matcher = FillMatcher::new().memory(MEMORY);
    if combo != C::None {
        matcher.add_combo(
            PERM,
            &[ComboLeg {
                contract_id: LEG_CONTRACT,
                ratio: 1,
                ..Default::default()
            }],
        );
    }
    let mut scenario = Scenario {
        matcher,
        start: Instant::now(),
        id,
    };
    let reachable = matches!(
        (state, combo),
        (S::Unknown | S::ExecutionWaiting | S::ReportWaiting, _)
            | (S::PartHeld, C::Open)
            | (S::PartReported, C::Open | C::Corrected)
            | (S::Unreported | S::Reported, C::None | C::Open)
            | (S::Superseded, C::Open)
    );
    if !reachable {
        return None;
    }
    match combo {
        C::Closing => {
            scenario.push(COMBO);
        }
        C::Corrected => {
            scenario.push(LATER);
            scenario.report(LATER);
        }
        C::None | C::Open => {}
    }
    match (state, combo) {
        (S::Unknown, _) => {}
        (S::ExecutionWaiting, _) => {
            scenario.push(id);
        }
        (S::ReportWaiting, _) => {
            scenario.report(id);
        }
        (S::PartHeld, _) => {
            scenario.push(id);
        }
        (S::PartReported, _) => {
            scenario.push(id);
            scenario.report(id);
        }
        (S::Unreported, _) => {
            scenario.push(id);
            scenario.expire_all();
        }
        (S::Reported, _) => {
            scenario.push(id);
            scenario.report(id);
            scenario.expire_all();
        }
        (S::Superseded, _) => {
            scenario.push(id);
            scenario.report(id);
            scenario.push(LATER);
            scenario.report(LATER);
            scenario.expire_all();
        }
    }
    Some(scenario)
}

fn state_of(matcher: &FillMatcher, id: &str) -> S {
    let mut at = Vec::new();
    if matcher.executions.iter().any(|(execution, _)| execution.execution.execution_id == id) {
        at.push(S::ExecutionWaiting);
    }
    if matcher.reports.iter().any(|(report, _)| report.execution_id == id) {
        at.push(S::ReportWaiting);
    }
    for parts in &matcher.combo_parts {
        for (fill, _) in parts.fills().filter(|(fill, _)| fill.execution.execution.execution_id == id) {
            at.push(if fill.commission.is_some() { S::PartReported } else { S::PartHeld });
        }
    }
    if let Some((_, handout)) = matcher.handouts.get(id) {
        at.push(match handout {
            Handout::Unreported { .. } => S::Unreported,
            Handout::Reported => S::Reported,
            Handout::Superseded => S::Superseded,
        });
    }
    assert!(at.len() <= 1, "{id} is in several places: {at:?}");
    at.pop().unwrap_or(S::Unknown)
}

fn holds(fill: &Fill, id: &str) -> bool {
    fill.execution.execution.execution_id == id || fill.legs.iter().any(|leg| holds(leg, id))
}

fn out_fill(fill: Option<Fill>) -> Out {
    match fill {
        None => Out::Nothing,
        Some(fill) if !fill.legs.is_empty() => Out::ComboFill,
        Some(fill) if fill.commission.is_some() => Out::Filled,
        Some(_) => Out::FillBare,
    }
}

fn out_report(result: ReportMatch) -> Out {
    match result {
        ReportMatch::Paired(fill) if fill.legs.is_empty() => Out::Paired,
        ReportMatch::Paired(_) => Out::PairedCombo,
        ReportMatch::Waiting => Out::Waiting,
        ReportMatch::ComboPending => Out::ComboPending,
        ReportMatch::Late(_) => Out::Late,
        ReportMatch::Duplicate(_) => Out::Duplicate,
    }
}

fn out_unpaired(unpaired: &Unpaired, id: &str) -> Out {
    if unpaired.executions.iter().any(|execution| execution.execution.execution_id == id) {
        Out::UnpairedExecutions
    } else if unpaired.reports.iter().any(|report| report.execution_id == id) {
        Out::UnpairedReports
    } else if unpaired.fills.iter().any(|fill| holds(fill, id)) {
        Out::UnpairedFills
    } else if !unpaired.fills.is_empty() {
        Out::UnpairedFillsOther
    } else {
        Out::Nothing
    }
}

fn out_reply(fills: &[Fill], unpaired: &Unpaired, id: &str) -> Out {
    match fills.iter().find(|fill| holds(fill, id)) {
        Some(fill) if fill.execution.execution.execution_id != id => Out::ReplyComboFill,
        Some(fill) if fill.commission.is_some() => Out::ReplyFill,
        Some(_) => Out::ReplyFillBare,
        None => out_unpaired(unpaired, id),
    }
}

fn apply(scenario: &mut Scenario, on: E) -> Out {
    let (id, start) = (scenario.id, scenario.start);
    match on {
        E::Execution => out_fill(scenario.push(id)),
        E::ExecutionBare => out_fill(scenario.matcher.push_execution_at(data(id, true), start)),
        E::Report => out_report(scenario.report(id)),
        E::Expiry => out_unpaired(&scenario.matcher.take_expired_at(MAX_WAIT, start + MAX_WAIT), id),
        E::BeforeExpiry => out_unpaired(
            &scenario.matcher.take_expired_at(MAX_WAIT, start + MAX_WAIT - Duration::from_millis(1)),
            id,
        ),
        E::PutBack => match scenario.matcher.put_back(data(id, false)) {
            None => Out::TakenBack,
            Some(_) => Out::GivenBack,
        },
        E::ReplyExecution => {
            let (fills, unpaired) = scenario.matcher.pair_executions([Executions::ExecutionData(data(id, false))]);
            out_reply(&fills, &unpaired, id)
        }
        E::ReplyReport => {
            let (fills, unpaired) = scenario.matcher.pair_executions([Executions::CommissionAndFeesReport(report(id))]);
            out_reply(&fills, &unpaired, id)
        }
        E::ReplyBoth => {
            let (fills, unpaired) = scenario.matcher.pair_executions([
                Executions::ExecutionData(data(id, false)),
                Executions::CommissionAndFeesReport(report(id)),
            ]);
            out_reply(&fills, &unpaired, id)
        }
        E::Eviction => {
            for index in 0..=MEMORY {
                scenario.matcher.push_execution_at(data(&format!("y{index}"), true), start);
            }
            Out::Nothing
        }
        E::MissingPart => {
            if id == COMBO {
                scenario.push(LEG);
                out_report(scenario.report(LEG))
            } else {
                out_fill(scenario.push(COMBO))
            }
        }
    }
}

fn observe(state: S, combo: C, on: E) -> Option<(S, Out, Vec<String>)> {
    let mut scenario = build(state, combo)?;
    assert_eq!(state_of(&scenario.matcher, scenario.id), state, "{state:?} {combo:?} is built");
    take_gaps();
    let out = apply(&mut scenario, on);
    Some((state_of(&scenario.matcher, scenario.id), out, take_gaps()))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Next {
    Same,
    To(S),
}

#[derive(Clone, Copy, Debug)]
enum Id {
    Plain,
    Combo,
    Leg,
    Later,
}

#[derive(Clone, Copy, Debug)]
enum Step {
    Announce,
    Execution(Id),
    Report(Id),
    ExpireAll,
}

/// A hand-written sequence that leaves `subject` in one of the row's states, then applies `on`.
#[derive(Clone, Copy)]
struct Example {
    steps: &'static [Step],
    subject: Id,
    on: E,
}

struct Row {
    name: &'static str,
    states: &'static [S],
    combos: &'static [C],
    events: &'static [E],
    next: Next,
    out: Out,
    logs_gap: bool,
    evidence: &'static [&'static str],
    example: Example,
}

#[allow(clippy::too_many_arguments)]
const fn row(
    name: &'static str,
    states: &'static [S],
    combos: &'static [C],
    events: &'static [E],
    next: Next,
    out: Out,
    evidence: &'static [&'static str],
    example: Example,
) -> Row {
    Row {
        name,
        states,
        combos,
        events,
        next,
        out,
        logs_gap: false,
        evidence,
        example,
    }
}

const fn ex(steps: &'static [Step], subject: Id, on: E) -> Example {
    Example { steps, subject, on }
}

const TIMING: &str = "orders.md#commission-report-timing-and-values";
const REPLY: &str = "orders.md#executions-request-id-on-replies-and-live-fills";
const COMBOS_RECORDED: &str = "orders.md#combo-bag-executions-and-commissions";
const EXERCISE: &str = "orders.md#exercise_options-replies";
const LEG_FIRST: &str = "ASSUMED: record corrected leg executions, a leg before its combo-level execution, and a combo-level report";
const MEMORY_BOUND: &str = "LIBRARY: the matcher remembers a bounded number of handed-out ids";
const EITHER_ORDER: &str = "LIBRARY: TWS sent each report after its execution in every recording; the matcher also takes the report first";
const POLICY_DROP: &str = "LIBRARY: a repeat of a held or handed-out execution is dropped";
const POLICY_REPEAT: &str = "LIBRARY: a second report for an execution is a duplicate";
const POLICY_PUT_BACK: &str = "LIBRARY: put_back returns only an execution handed out without a report";
const POLICY_EXPIRY: &str = "LIBRARY: the expiry takes what has waited at least max_wait; a combo expires with its first part";
const POLICY_ASSEMBLY: &str = "LIBRARY: a combo is handed out when every leg has filled its ratio times the combo quantity";

const ALL_COMBOS: &[C] = COMBOS;
const NO_COMBO: &[C] = &[C::None];
const OPEN: &[C] = &[C::Open];
const CLOSING: &[C] = &[C::Closing];
const CORRECTED: &[C] = &[C::Corrected];
const NONE_OPEN: &[C] = &[C::None, C::Open];
const OPEN_CORRECTED: &[C] = &[C::Open, C::Corrected];
const OPEN_CLOSING: &[C] = &[C::Open, C::Closing];
const CLOSING_CORRECTED: &[C] = &[C::Closing, C::Corrected];
const HANDED_OUT: &[S] = &[S::Unreported, S::Reported, S::Superseded];
const HELD_OR_HANDED_OUT: &[S] = &[
    S::ExecutionWaiting,
    S::PartHeld,
    S::PartReported,
    S::Unreported,
    S::Reported,
    S::Superseded,
];
const EXECUTIONS: &[E] = &[E::Execution, E::ExecutionBare];

use Next::{Same, To};
use Out::*;
use Step::{Announce, ExpireAll};
use S::{ExecutionWaiting, PartHeld, PartReported, ReportWaiting, Reported, Superseded, Unknown, Unreported};

const fn exec(id: Id) -> Step {
    Step::Execution(id)
}

const fn rep(id: Id) -> Step {
    Step::Report(id)
}

const ROWS: &[Row] = &[
    row(
        "execution first",
        &[Unknown],
        ALL_COMBOS,
        &[E::Execution],
        To(ExecutionWaiting),
        Nothing,
        &[TIMING, LEG_FIRST],
        ex(&[], Id::Plain, E::Execution),
    ),
    row(
        "no report expected",
        &[Unknown],
        NO_COMBO,
        &[E::ExecutionBare],
        To(Unreported),
        FillBare,
        &[EXERCISE],
        ex(&[], Id::Plain, E::ExecutionBare),
    ),
    row(
        "no report expected, combo part",
        &[Unknown],
        OPEN_CORRECTED,
        &[E::ExecutionBare],
        To(PartHeld),
        Nothing,
        &[COMBOS_RECORDED, LEG_FIRST],
        ex(&[Announce], Id::Combo, E::ExecutionBare),
    ),
    row(
        "no report expected, completes the combo",
        &[Unknown],
        CLOSING,
        &[E::ExecutionBare],
        To(Unreported),
        ComboFill,
        &[POLICY_ASSEMBLY],
        ex(&[Announce, exec(Id::Combo)], Id::Leg, E::ExecutionBare),
    ),
    row(
        "execution after its report",
        &[ReportWaiting],
        NO_COMBO,
        EXECUTIONS,
        To(Reported),
        Filled,
        &[EITHER_ORDER],
        ex(&[rep(Id::Plain)], Id::Plain, E::Execution),
    ),
    row(
        "execution after its report, combo part",
        &[ReportWaiting],
        OPEN_CORRECTED,
        EXECUTIONS,
        To(PartReported),
        Nothing,
        &[EITHER_ORDER, LEG_FIRST],
        ex(&[Announce, rep(Id::Leg)], Id::Leg, E::Execution),
    ),
    row(
        "execution after its report, completes the combo",
        &[ReportWaiting],
        CLOSING,
        EXECUTIONS,
        To(Reported),
        ComboFill,
        &[EITHER_ORDER, POLICY_ASSEMBLY],
        ex(&[Announce, exec(Id::Combo), rep(Id::Leg)], Id::Leg, E::Execution),
    ),
    row(
        "execution repeated",
        HELD_OR_HANDED_OUT,
        ALL_COMBOS,
        EXECUTIONS,
        Same,
        Nothing,
        &[REPLY, POLICY_DROP, MEMORY_BOUND],
        ex(&[exec(Id::Plain)], Id::Plain, E::Execution),
    ),
    row(
        "report first",
        &[Unknown],
        ALL_COMBOS,
        &[E::Report],
        To(ReportWaiting),
        Waiting,
        &[EITHER_ORDER, "LIBRARY: a report for an id the memory dropped is new"],
        ex(&[], Id::Plain, E::Report),
    ),
    row(
        "report pairs",
        &[ExecutionWaiting],
        NO_COMBO,
        &[E::Report],
        To(Reported),
        Paired,
        &[TIMING],
        ex(&[exec(Id::Plain)], Id::Plain, E::Report),
    ),
    row(
        "report for a waiting part",
        &[ExecutionWaiting],
        OPEN_CORRECTED,
        &[E::Report],
        To(PartReported),
        ComboPending,
        &[COMBOS_RECORDED, LEG_FIRST],
        ex(&[Announce, exec(Id::Leg)], Id::Leg, E::Report),
    ),
    row(
        "report completes the combo",
        &[ExecutionWaiting],
        CLOSING,
        &[E::Report],
        To(Reported),
        PairedCombo,
        &[COMBOS_RECORDED, POLICY_ASSEMBLY],
        ex(&[Announce, exec(Id::Combo), exec(Id::Leg)], Id::Leg, E::Report),
    ),
    row(
        "report for a held part",
        &[PartHeld],
        OPEN,
        &[E::Report],
        To(PartReported),
        ComboPending,
        &[LEG_FIRST],
        ex(&[Announce, exec(Id::Combo)], Id::Combo, E::Report),
    ),
    row(
        "report repeated for a part",
        &[PartReported],
        OPEN_CORRECTED,
        &[E::Report],
        Same,
        Duplicate,
        &[POLICY_REPEAT, LEG_FIRST],
        ex(&[Announce, exec(Id::Leg), rep(Id::Leg)], Id::Leg, E::Report),
    ),
    row(
        "report repeated while waiting",
        &[ReportWaiting],
        ALL_COMBOS,
        &[E::Report],
        Same,
        Duplicate,
        &[POLICY_REPEAT],
        ex(&[rep(Id::Plain)], Id::Plain, E::Report),
    ),
    row(
        "report after the hand-out",
        &[Unreported],
        NONE_OPEN,
        &[E::Report],
        To(Reported),
        Late,
        &[REPLY, LEG_FIRST],
        ex(&[exec(Id::Plain), ExpireAll], Id::Plain, E::Report),
    ),
    row(
        "report repeated after the hand-out",
        &[Reported],
        NONE_OPEN,
        &[E::Report],
        Same,
        Duplicate,
        &[REPLY, POLICY_REPEAT],
        ex(&[exec(Id::Plain), rep(Id::Plain)], Id::Plain, E::Report),
    ),
    Row {
        logs_gap: true,
        ..row(
            "report of a superseded revision",
            &[Superseded],
            OPEN,
            &[E::Report],
            Same,
            Duplicate,
            &[LEG_FIRST],
            ex(
                &[Announce, exec(Id::Leg), rep(Id::Leg), exec(Id::Later), rep(Id::Later), ExpireAll],
                Id::Leg,
                E::Report,
            ),
        )
    },
    row(
        "before the expiry",
        &[
            Unknown,
            ExecutionWaiting,
            ReportWaiting,
            PartHeld,
            PartReported,
            Unreported,
            Reported,
            Superseded,
        ],
        ALL_COMBOS,
        &[E::BeforeExpiry],
        Same,
        Nothing,
        &[POLICY_EXPIRY],
        ex(&[exec(Id::Plain)], Id::Plain, E::BeforeExpiry),
    ),
    row(
        "expiry, nothing held",
        &[Unknown],
        NONE_OPEN,
        &[E::Expiry],
        Same,
        Nothing,
        &[POLICY_EXPIRY],
        ex(&[], Id::Plain, E::Expiry),
    ),
    row(
        "expiry, nothing held, handed out",
        HANDED_OUT,
        ALL_COMBOS,
        &[E::Expiry],
        Same,
        Nothing,
        &[POLICY_EXPIRY],
        ex(&[exec(Id::Plain), ExpireAll], Id::Plain, E::Expiry),
    ),
    row(
        "expiry gives up the combo",
        &[Unknown],
        CLOSING_CORRECTED,
        &[E::Expiry],
        Same,
        UnpairedFillsOther,
        &[POLICY_EXPIRY, LEG_FIRST],
        ex(&[Announce, exec(Id::Combo)], Id::Leg, E::Expiry),
    ),
    row(
        "waiting execution expires",
        &[ExecutionWaiting],
        NO_COMBO,
        &[E::Expiry],
        To(Unreported),
        UnpairedExecutions,
        &[REPLY, POLICY_EXPIRY],
        ex(&[exec(Id::Plain)], Id::Plain, E::Expiry),
    ),
    row(
        "waiting part expires",
        &[ExecutionWaiting],
        OPEN_CLOSING,
        &[E::Expiry],
        To(Unreported),
        UnpairedFills,
        &[POLICY_EXPIRY, LEG_FIRST],
        ex(&[Announce, exec(Id::Leg)], Id::Leg, E::Expiry),
    ),
    row(
        "waiting part expires, corrected",
        &[ExecutionWaiting],
        CORRECTED,
        &[E::Expiry],
        To(Superseded),
        UnpairedFillsOther,
        &[POLICY_EXPIRY, LEG_FIRST],
        ex(&[Announce, exec(Id::Later), rep(Id::Later), exec(Id::Leg)], Id::Leg, E::Expiry),
    ),
    row(
        "waiting report expires",
        &[ReportWaiting],
        ALL_COMBOS,
        &[E::Expiry],
        To(Unknown),
        UnpairedReports,
        &[COMBOS_RECORDED, POLICY_EXPIRY],
        ex(&[rep(Id::Plain)], Id::Plain, E::Expiry),
    ),
    row(
        "held part expires",
        &[PartHeld],
        OPEN,
        &[E::Expiry],
        To(Unreported),
        UnpairedFills,
        &[POLICY_EXPIRY, LEG_FIRST],
        ex(&[Announce, exec(Id::Combo)], Id::Combo, E::Expiry),
    ),
    row(
        "reported part expires",
        &[PartReported],
        OPEN,
        &[E::Expiry],
        To(Reported),
        UnpairedFills,
        &[POLICY_EXPIRY, LEG_FIRST],
        ex(&[Announce, exec(Id::Leg), rep(Id::Leg)], Id::Leg, E::Expiry),
    ),
    row(
        "reported part expires, corrected",
        &[PartReported],
        CORRECTED,
        &[E::Expiry],
        To(Superseded),
        UnpairedFillsOther,
        &[POLICY_EXPIRY, LEG_FIRST],
        ex(
            &[Announce, exec(Id::Later), rep(Id::Later), exec(Id::Leg), rep(Id::Leg)],
            Id::Leg,
            E::Expiry,
        ),
    ),
    row(
        "put back",
        &[Unreported],
        NONE_OPEN,
        &[E::PutBack],
        To(ExecutionWaiting),
        TakenBack,
        &[POLICY_PUT_BACK],
        ex(&[exec(Id::Plain), ExpireAll], Id::Plain, E::PutBack),
    ),
    row(
        "put back refused",
        &[Unknown, ExecutionWaiting, ReportWaiting, PartHeld, PartReported, Reported, Superseded],
        ALL_COMBOS,
        &[E::PutBack],
        Same,
        GivenBack,
        &[POLICY_PUT_BACK],
        ex(&[exec(Id::Plain)], Id::Plain, E::PutBack),
    ),
    row(
        "reply lists an unseen execution",
        &[Unknown],
        NO_COMBO,
        &[E::ReplyExecution],
        To(Unreported),
        UnpairedExecutions,
        &[REPLY],
        ex(&[], Id::Plain, E::ReplyExecution),
    ),
    row(
        "reply lists an unseen part",
        &[Unknown],
        OPEN,
        &[E::ReplyExecution],
        To(Unreported),
        UnpairedFills,
        &[REPLY, LEG_FIRST],
        ex(&[Announce], Id::Leg, E::ReplyExecution),
    ),
    row(
        "reply lists a part of a live combo",
        &[Unknown],
        CLOSING_CORRECTED,
        &[E::ReplyExecution],
        To(ExecutionWaiting),
        Nothing,
        &[REPLY, LEG_FIRST],
        ex(&[Announce, exec(Id::Combo)], Id::Leg, E::ReplyExecution),
    ),
    row(
        "reply lists the execution of a waiting report",
        &[ReportWaiting],
        NO_COMBO,
        &[E::ReplyExecution],
        To(Reported),
        ReplyFill,
        &[REPLY],
        ex(&[rep(Id::Plain)], Id::Plain, E::ReplyExecution),
    ),
    row(
        "reply lists the part of a waiting report",
        &[ReportWaiting],
        OPEN,
        &[E::ReplyExecution],
        To(Reported),
        UnpairedFills,
        &[REPLY, LEG_FIRST],
        ex(&[Announce, rep(Id::Leg)], Id::Leg, E::ReplyExecution),
    ),
    row(
        "reply lists the part of a waiting report, completes the combo",
        &[ReportWaiting],
        CLOSING,
        &[E::ReplyExecution],
        To(Reported),
        ReplyComboFill,
        &[REPLY, POLICY_ASSEMBLY],
        ex(&[Announce, exec(Id::Combo), rep(Id::Leg)], Id::Leg, E::ReplyExecution),
    ),
    row(
        "reply lists the part of a waiting report, combo incomplete",
        &[ReportWaiting],
        CORRECTED,
        &[E::ReplyExecution],
        To(PartReported),
        Nothing,
        &[REPLY, LEG_FIRST],
        ex(&[Announce, exec(Id::Later), rep(Id::Later), rep(Id::Leg)], Id::Leg, E::ReplyExecution),
    ),
    row(
        "reply repeats an execution",
        HELD_OR_HANDED_OUT,
        ALL_COMBOS,
        &[E::ReplyExecution],
        Same,
        Nothing,
        &[REPLY, POLICY_DROP],
        ex(&[exec(Id::Plain)], Id::Plain, E::ReplyExecution),
    ),
    row(
        "reply lists a report with no execution",
        &[Unknown],
        ALL_COMBOS,
        &[E::ReplyReport],
        Same,
        UnpairedReports,
        &[REPLY],
        ex(&[], Id::Plain, E::ReplyReport),
    ),
    row(
        "reply lists the report of a waiting execution",
        &[ExecutionWaiting],
        NO_COMBO,
        &[E::ReplyReport],
        To(Reported),
        ReplyFill,
        &[REPLY, TIMING],
        ex(&[exec(Id::Plain)], Id::Plain, E::ReplyReport),
    ),
    row(
        "reply lists the report of a waiting part",
        &[ExecutionWaiting],
        OPEN_CORRECTED,
        &[E::ReplyReport],
        To(PartReported),
        Nothing,
        &[REPLY, LEG_FIRST],
        ex(&[Announce, exec(Id::Leg)], Id::Leg, E::ReplyReport),
    ),
    row(
        "reply lists the report of a waiting part, completes the combo",
        &[ExecutionWaiting],
        CLOSING,
        &[E::ReplyReport],
        To(Reported),
        ReplyComboFill,
        &[REPLY, POLICY_ASSEMBLY],
        ex(&[Announce, exec(Id::Combo), exec(Id::Leg)], Id::Leg, E::ReplyReport),
    ),
    row(
        "reply repeats a waiting report",
        &[ReportWaiting],
        ALL_COMBOS,
        &[E::ReplyReport],
        Same,
        Nothing,
        &[REPLY, POLICY_REPEAT],
        ex(&[rep(Id::Plain)], Id::Plain, E::ReplyReport),
    ),
    row(
        "reply lists the report of a held part",
        &[PartHeld],
        OPEN,
        &[E::ReplyReport],
        To(PartReported),
        Nothing,
        &[LEG_FIRST],
        ex(&[Announce, exec(Id::Combo)], Id::Combo, E::ReplyReport),
    ),
    row(
        "reply repeats a report",
        &[PartReported, Reported],
        ALL_COMBOS,
        &[E::ReplyReport, E::ReplyBoth],
        Same,
        Nothing,
        &[REPLY, POLICY_REPEAT],
        ex(&[exec(Id::Plain), rep(Id::Plain)], Id::Plain, E::ReplyReport),
    ),
    row(
        "reply lists the report after the hand-out",
        &[Unreported],
        NONE_OPEN,
        &[E::ReplyReport, E::ReplyBoth],
        To(Reported),
        UnpairedReports,
        &[REPLY, LEG_FIRST],
        ex(&[exec(Id::Plain), ExpireAll], Id::Plain, E::ReplyReport),
    ),
    Row {
        logs_gap: true,
        ..row(
            "reply lists the report of a superseded revision",
            &[Superseded],
            OPEN,
            &[E::ReplyReport, E::ReplyBoth],
            Same,
            Nothing,
            &[LEG_FIRST],
            ex(
                &[Announce, exec(Id::Leg), rep(Id::Leg), exec(Id::Later), rep(Id::Later), ExpireAll],
                Id::Leg,
                E::ReplyReport,
            ),
        )
    },
    row(
        "reply lists both",
        &[Unknown, ExecutionWaiting, ReportWaiting],
        NO_COMBO,
        &[E::ReplyBoth],
        To(Reported),
        ReplyFill,
        &[REPLY, TIMING],
        ex(&[], Id::Plain, E::ReplyBoth),
    ),
    row(
        "reply lists both parts, combo incomplete for the reply",
        &[Unknown, ReportWaiting],
        OPEN,
        &[E::ReplyBoth],
        To(Reported),
        UnpairedFills,
        &[REPLY, LEG_FIRST],
        ex(&[Announce], Id::Leg, E::ReplyBoth),
    ),
    row(
        "reply lists both parts, completes the combo",
        &[Unknown, ExecutionWaiting, ReportWaiting],
        CLOSING,
        &[E::ReplyBoth],
        To(Reported),
        ReplyComboFill,
        &[REPLY, POLICY_ASSEMBLY],
        ex(&[Announce, exec(Id::Combo)], Id::Leg, E::ReplyBoth),
    ),
    row(
        "reply lists both parts, combo stays open",
        &[Unknown, ExecutionWaiting, ReportWaiting],
        CORRECTED,
        &[E::ReplyBoth],
        To(PartReported),
        Nothing,
        &[REPLY, LEG_FIRST],
        ex(&[Announce, exec(Id::Later), rep(Id::Later)], Id::Leg, E::ReplyBoth),
    ),
    row(
        "reply lists both parts of a waiting execution",
        &[ExecutionWaiting],
        OPEN,
        &[E::ReplyBoth],
        To(PartReported),
        Nothing,
        &[REPLY, LEG_FIRST],
        ex(&[Announce, exec(Id::Leg)], Id::Leg, E::ReplyBoth),
    ),
    row(
        "reply lists both parts of a held part",
        &[PartHeld],
        OPEN,
        &[E::ReplyBoth],
        To(PartReported),
        Nothing,
        &[LEG_FIRST],
        ex(&[Announce, exec(Id::Combo)], Id::Combo, E::ReplyBoth),
    ),
    row(
        "memory drops a handed-out id",
        HANDED_OUT,
        ALL_COMBOS,
        &[E::Eviction],
        To(Unknown),
        Nothing,
        &[MEMORY_BOUND],
        ex(&[exec(Id::Plain), ExpireAll], Id::Plain, E::Eviction),
    ),
    row(
        "memory keeps what waits",
        &[Unknown, ExecutionWaiting, ReportWaiting, PartHeld, PartReported],
        ALL_COMBOS,
        &[E::Eviction],
        Same,
        Nothing,
        &[MEMORY_BOUND],
        ex(&[exec(Id::Plain)], Id::Plain, E::Eviction),
    ),
    row(
        "last leg completes the combo of a held part",
        &[PartHeld],
        OPEN,
        &[E::MissingPart],
        To(Unreported),
        PairedCombo,
        &[POLICY_ASSEMBLY, LEG_FIRST],
        ex(&[Announce, exec(Id::Combo)], Id::Combo, E::MissingPart),
    ),
    row(
        "combo-level execution completes the combo of a reported part",
        &[PartReported],
        OPEN,
        &[E::MissingPart],
        To(Reported),
        ComboFill,
        &[POLICY_ASSEMBLY, LEG_FIRST],
        ex(&[Announce, exec(Id::Leg), rep(Id::Leg)], Id::Leg, E::MissingPart),
    ),
    row(
        "combo-level execution completes a corrected combo",
        &[PartReported, ExecutionWaiting],
        CORRECTED,
        &[E::MissingPart],
        To(Superseded),
        ComboFill,
        &[POLICY_ASSEMBLY, LEG_FIRST],
        ex(
            &[Announce, exec(Id::Later), rep(Id::Later), exec(Id::Leg), rep(Id::Leg)],
            Id::Leg,
            E::MissingPart,
        ),
    ),
    row(
        "combo-level execution completes a corrected combo of another id",
        &[Unknown, ReportWaiting],
        CORRECTED,
        &[E::MissingPart],
        Same,
        ComboFill,
        &[POLICY_ASSEMBLY, LEG_FIRST],
        ex(&[Announce, exec(Id::Later), rep(Id::Later)], Id::Leg, E::MissingPart),
    ),
    row(
        "combo-level execution leaves an open combo incomplete",
        &[Unknown, ExecutionWaiting, ReportWaiting, Unreported, Reported, Superseded],
        OPEN,
        &[E::MissingPart],
        Same,
        Nothing,
        &[POLICY_ASSEMBLY, LEG_FIRST],
        ex(&[Announce], Id::Leg, E::MissingPart),
    ),
];

const NO_COMBO_PART: &str = "a part is held only for a combo announced with `add_combo`";
const COMPLETE_AT_ONCE: &str = "a combo that holds all its parts is handed out at once, so none waits in one";
const FINISHED_COMBO: &str = "the combo that handed it out is finished, and an open combo gives the same row";
const NO_MISSING_PART: &str = "no combo is missing a part";

/// States, combos and events of the cells no scenario reaches, and why.
type Unreachable = (&'static [S], &'static [C], &'static [E], &'static str);

const UNREACHABLE: &[Unreachable] = &[
    (&[PartHeld, PartReported], NO_COMBO, EVENTS_ALL, NO_COMBO_PART),
    (&[PartHeld], CLOSING_CORRECTED, EVENTS_ALL, COMPLETE_AT_ONCE),
    (&[PartReported], CLOSING, EVENTS_ALL, COMPLETE_AT_ONCE),
    (&[Unreported, Reported], CLOSING_CORRECTED, EVENTS_ALL, FINISHED_COMBO),
    (
        &[Superseded],
        &[C::None, C::Closing, C::Corrected],
        EVENTS_ALL,
        "only a combo's earlier leg revision is superseded, when the combo is handed out",
    ),
    (
        &[Unknown, ExecutionWaiting, ReportWaiting],
        &[C::None, C::Closing],
        &[E::MissingPart],
        NO_MISSING_PART,
    ),
    (&[Unreported, Reported], NO_COMBO, &[E::MissingPart], NO_MISSING_PART),
];

const EVENTS_ALL: &[E] = EVENTS;

const GAP: &str = "spec gap: fill matcher: state superseded, event report";

fn matching(state: S, combo: C, on: E) -> Vec<&'static Row> {
    ROWS.iter()
        .filter(|row| row.states.contains(&state) && row.combos.contains(&combo) && row.events.contains(&on))
        .collect()
}

fn unreachable_reasons(state: S, combo: C, on: E) -> Vec<&'static str> {
    UNREACHABLE
        .iter()
        .filter(|(states, combos, events, _)| states.contains(&state) && combos.contains(&combo) && events.contains(&on))
        .map(|(.., why)| *why)
        .collect()
}

fn expected(row: &Row, state: S) -> (S, Out) {
    match row.next {
        Same => (state, row.out),
        To(next) => (next, row.out),
    }
}

#[test]
fn every_state_combo_and_event_is_one_row_or_unreachable() {
    for &state in STATES {
        for &combo in COMBOS {
            for &on in EVENTS {
                let rows = matching(state, combo, on);
                let reasons = unreachable_reasons(state, combo, on);
                let observed = observe(state, combo, on);
                if observed.is_none() {
                    assert_eq!(reasons.len(), 1, "{state:?} {combo:?} {on:?}: no scenario, {reasons:?}");
                    continue;
                }
                assert_eq!(
                    rows.len() + reasons.len(),
                    1,
                    "{state:?} {combo:?} {on:?}: {} rows, {reasons:?}",
                    rows.len()
                );
                if let (Some(row), Some((next, out, gaps))) = (rows.first(), observed) {
                    assert_eq!((next, out), expected(row, state), "{state:?} {combo:?} {on:?}: row {:?}", row.name);
                    let gaps_expected: Vec<&str> = if row.logs_gap { vec![GAP] } else { Vec::new() };
                    assert_eq!(gaps, gaps_expected, "{state:?} {combo:?} {on:?}: row {:?}", row.name);
                }
            }
        }
    }
}

#[test]
fn states_without_a_scenario_are_the_unreachable_ones() {
    for &state in STATES {
        for &combo in COMBOS {
            let listed = EVENTS.iter().all(|&on| !unreachable_reasons(state, combo, on).is_empty());
            assert_eq!(build(state, combo).is_none(), listed, "{state:?} {combo:?}");
        }
    }
}

fn id(id: Id) -> &'static str {
    match id {
        Id::Plain => PLAIN,
        Id::Combo => COMBO,
        Id::Leg => LEG,
        Id::Later => LATER,
    }
}

fn run_example(example: Example) -> (S, S, Out, Vec<String>) {
    let mut scenario = Scenario {
        matcher: FillMatcher::new().memory(MEMORY),
        start: Instant::now(),
        id: id(example.subject),
    };
    for step in example.steps {
        match *step {
            Step::Announce => scenario.matcher.add_combo(
                PERM,
                &[ComboLeg {
                    contract_id: LEG_CONTRACT,
                    ratio: 1,
                    ..Default::default()
                }],
            ),
            Step::Execution(who) => {
                scenario.push(id(who));
            }
            Step::Report(who) => {
                scenario.report(id(who));
            }
            Step::ExpireAll => scenario.expire_all(),
        }
    }
    let before = state_of(&scenario.matcher, scenario.id);
    take_gaps();
    let out = apply(&mut scenario, example.on);
    (before, state_of(&scenario.matcher, scenario.id), out, take_gaps())
}

#[test]
fn each_row_has_an_example_that_holds() {
    for row in ROWS {
        let (before, after, out, gaps) = run_example(row.example);
        assert!(row.states.contains(&before), "{}: the example starts in {before:?}", row.name);
        assert!(
            row.events.contains(&row.example.on),
            "{}: the example's event {:?}",
            row.name,
            row.example.on
        );
        assert_eq!((after, out), expected(row, before), "{}", row.name);
        assert_eq!(gaps.len(), usize::from(row.logs_gap), "{}: {gaps:?}", row.name);
    }
}

#[test]
fn rows_cite_evidence() {
    for row in ROWS {
        spec_evidence::check(row.name, row.evidence);
    }
}

fn state_name(state: S) -> &'static str {
    match state {
        Unknown => "unknown",
        ExecutionWaiting => "execution waiting",
        ReportWaiting => "report waiting",
        PartHeld => "part held",
        PartReported => "part reported",
        Unreported => "handed out, no report",
        Reported => "handed out, reported",
        Superseded => "superseded",
    }
}

fn combo_name(combo: C) -> &'static str {
    match combo {
        C::None => "none",
        C::Open => "open",
        C::Closing => "closing",
        C::Corrected => "corrected",
    }
}

fn event_name(on: E) -> &'static str {
    match on {
        E::Execution => "execution",
        E::ExecutionBare => "execution, no report expected",
        E::Report => "report",
        E::Expiry => "expiry",
        E::BeforeExpiry => "before expiry",
        E::PutBack => "put back",
        E::ReplyExecution => "reply lists the execution",
        E::ReplyReport => "reply lists the report",
        E::ReplyBoth => "reply lists both",
        E::Eviction => "eviction",
        E::MissingPart => "missing part arrives",
    }
}

fn out_name(out: Out) -> &'static str {
    match out {
        Nothing => "nothing returned",
        Filled => "returns the fill with its report",
        FillBare => "returns the fill without a commission",
        ComboFill => "returns the combo fill",
        Waiting => "`ReportMatch::Waiting`",
        Paired => "`ReportMatch::Paired`",
        PairedCombo => "`ReportMatch::Paired` with the combo fill",
        ComboPending => "`ReportMatch::ComboPending`",
        Late => "`ReportMatch::Late`",
        Duplicate => "`ReportMatch::Duplicate`",
        UnpairedExecutions => "in `Unpaired::executions`",
        UnpairedReports => "in `Unpaired::reports`",
        UnpairedFills => "in a combo fill of `Unpaired::fills`",
        UnpairedFillsOther => "`Unpaired::fills` holds a combo fill without it",
        TakenBack => "`put_back` returns `None`",
        GivenBack => "`put_back` returns the execution",
        ReplyFill => "in the reply's fills",
        ReplyFillBare => "in the reply's fills without a commission",
        ReplyComboFill => "in a combo fill of the reply's fills",
    }
}

fn step_name(step: Step) -> String {
    let who = |who| match who {
        Id::Plain => "`e1`",
        Id::Combo => "the combo-level execution",
        Id::Leg => "the leg",
        Id::Later => "a later revision of the leg",
    };
    match step {
        Step::Announce => "announce the combo".to_string(),
        Step::Execution(who_) => format!("execution of {}", who(who_)),
        Step::Report(who_) => format!("report of {}", who(who_)),
        Step::ExpireAll => "expire all".to_string(),
    }
}

fn example_name(example: Example) -> String {
    let subject = match example.subject {
        Id::Plain => "`e1`",
        Id::Combo => "the combo-level execution",
        Id::Leg => "the leg",
        Id::Later => "a later revision of the leg",
    };
    let mut parts: Vec<String> = example.steps.iter().map(|&step| step_name(step)).collect();
    parts.push(format!("then {} for {subject}", event_name(example.on)));
    parts.join("; ")
}

fn joined<T: Copy>(items: &[T], all: &[T], name: impl Fn(T) -> &'static str) -> String {
    if items.len() == all.len() {
        "any".to_string()
    } else {
        items.iter().map(|&item| name(item)).collect::<Vec<_>>().join("<br>")
    }
}

fn render_rows() -> String {
    let mut table = String::from(
        "| Rule | State | Combo | Event | Next state | Result | Example | Evidence |\n| --- | --- | --- | --- | --- | --- | --- | --- |\n",
    );
    for row in ROWS {
        let next = match row.next {
            Same => "same",
            To(next) => state_name(next),
        };
        let gap = if row.logs_gap { "; log a spec gap" } else { "" };
        table += &format!(
            "| {} | {} | {} | {} | {next} | {}{gap} | {} | {} |\n",
            row.name,
            joined(row.states, STATES, state_name),
            joined(row.combos, COMBOS, combo_name),
            joined(row.events, EVENTS, event_name),
            out_name(row.out),
            example_name(row.example),
            spec_evidence::cell(row.evidence)
        );
    }
    table
}

fn render_unreachable() -> String {
    let mut table = format!(
        "<details>\n<summary>The {} groups of cells no scenario reaches</summary>\n\n| State | Combo | Event | Why |\n| --- | --- | --- | --- |\n",
        UNREACHABLE.len()
    );
    for (states, combos, events, why) in UNREACHABLE {
        table += &format!(
            "| {} | {} | {} | {why} |\n",
            joined(states, STATES, state_name),
            joined(combos, COMBOS, combo_name),
            joined(events, EVENTS, event_name)
        );
    }
    table + "\n</details>\n"
}

#[test]
fn docs_mirror_the_table() {
    spec_evidence::assert_mirrored("fill matcher", &render_rows());
    spec_evidence::assert_mirrored("fill matcher unreachable", &render_unreachable());
}
