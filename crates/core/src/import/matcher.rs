//! Matching (docs/design.md section 11.1, step 3; stage 2 plan, task 2.8): whether each row of a
//! file is a new transaction, the same as one already stored, or a question for the owner.
//!
//! `decide` is a pure function of the file's rows, the account's stored rows near them and the
//! thresholds; it reads and writes nothing. Three layers are tried in order, each over every row
//! of the file before the next: the file's own identifier (only when the file's identifiers are
//! stable), the fingerprint with its ordinal (a stored row's own, or one its raw records were
//! read as), and a loose match. A merge needs exactly one candidate; the rows of one file are
//! never compared with each other, so two of them never merge; and a near miss is a question,
//! never a merge (stage 2 plan, decisions 13, 30, 31 and 36).

use std::collections::{BTreeSet, HashSet};

use super::ReasonCode;
use crate::ledger::{SourceKind, Status, TransactionId};
use crate::settings::Settings;
use crate::time::days_between;

/// One row of the file being imported, normalised (task 2.7).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Incoming {
    pub posted_date: ::time::Date,
    pub amount_minor: i64,
    /// The cleaned description (`clean_description`).
    pub cleaned: String,
    /// The file's own identifier for the row, if it has one.
    pub source_id: Option<String>,
    pub fingerprint: String,
    /// How many rows of the same file with the same fingerprint come before this one.
    pub ordinal: u32,
    pub status: Status,
}

/// One transaction of the account already stored, dated near the file's rows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stored {
    pub id: TransactionId,
    pub posted_date: ::time::Date,
    pub amount_minor: i64,
    pub cleaned: String,
    pub source_id: Option<String>,
    pub fingerprint: String,
    pub ordinal: u32,
    pub status: Status,
    pub source_kind: SourceKind,
    /// The row is posted and a file read with the same profile as this one created it or merged
    /// into it (stage 2 plan, decision 30), so it could have matched exactly and the loose layer
    /// never merges into it.
    pub same_source: bool,
    /// The fingerprints and ordinals the row's raw records were read as, other than its own: a
    /// row of another file that merged into it, by a match or by an answer (task 2.9a). The
    /// fingerprint layer finds the row by these too, so the next file holding that row merges
    /// into it again (stage 2 plan, decision 36).
    pub aliases: Vec<(String, u32)>,
}

/// The layer that found a merge.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Layer {
    SourceId,
    Fingerprint,
    Loose,
}

/// What becomes of one row of the file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Decision {
    /// A new transaction.
    Create,
    /// The same transaction as the stored row `into`.
    Merge { into: TransactionId, layer: Layer },
    /// A new transaction, and a question for the owner: is it the same as `candidate`?
    CreateAndReview {
        candidate: TransactionId,
        reason: ReasonCode,
    },
}

/// One decision per row of `incoming`, in the same order. `stored` holds the account's stored
/// rows near the file's dates; `stable_ids` says whether the file's identifiers can be trusted
/// to name a transaction.
///
/// Three passes over the rows in order share one set of claimed stored rows. Only a merge claims
/// a row, so a stored row is merged into by at most one row of the file:
/// 1. only when `stable_ids`: a row with an identifier merges into the unclaimed stored row with
///    the same identifier and the same amount (the lowest id if several);
/// 2. a row still undecided merges into the unclaimed stored row with the same fingerprint and
///    ordinal, its own or one of its `aliases` (the lowest id if several);
/// 3. a row still undecided goes through the loose layer (`loose`). A question names its
///    candidate without claiming it; among candidates equally near, it names one no earlier
///    question of the file named, if there is one, so that twins read twice can each be merged.
///
/// Rows of `incoming` are never compared with each other.
pub fn decide(
    incoming: &[Incoming],
    stored: &[Stored],
    stable_ids: bool,
    settings: &Settings,
) -> Vec<Decision> {
    let mut claimed: HashSet<TransactionId> = HashSet::new();
    let mut decisions: Vec<Option<Decision>> = vec![None; incoming.len()];

    if stable_ids {
        for (row, decision) in incoming.iter().zip(decisions.iter_mut()) {
            let Some(source_id) = row.source_id.as_deref() else {
                continue;
            };
            let found = lowest_id(stored.iter().filter(|s| {
                !claimed.contains(&s.id)
                    && s.source_id.as_deref() == Some(source_id)
                    && s.amount_minor == row.amount_minor
            }));
            if let Some(into) = found {
                claimed.insert(into);
                *decision = Some(Decision::Merge {
                    into,
                    layer: Layer::SourceId,
                });
            }
        }
    }

    for (row, decision) in incoming.iter().zip(decisions.iter_mut()) {
        if decision.is_some() {
            continue;
        }
        let found = lowest_id(stored.iter().filter(|s| {
            !claimed.contains(&s.id)
                && ((s.fingerprint == row.fingerprint && s.ordinal == row.ordinal)
                    || s.aliases.iter().any(|(print, ordinal)| {
                        *print == row.fingerprint && *ordinal == row.ordinal
                    }))
        }));
        if let Some(into) = found {
            claimed.insert(into);
            *decision = Some(Decision::Merge {
                into,
                layer: Layer::Fingerprint,
            });
        }
    }

    let first_day = incoming.iter().map(|row| row.posted_date).min();
    let last_day = incoming.iter().map(|row| row.posted_date).max();
    let file_days = first_day.zip(last_day);
    let stored_words: Vec<(&Stored, BTreeSet<&str>)> =
        stored.iter().map(|s| (s, words(&s.cleaned))).collect();
    let mut named: HashSet<TransactionId> = HashSet::new();
    for (row, decision) in incoming.iter().zip(decisions.iter_mut()) {
        if decision.is_some() {
            continue;
        }
        let found = loose(row, &stored_words, &claimed, &named, file_days, settings);
        match found {
            Decision::Merge { into, .. } => {
                claimed.insert(into);
            }
            Decision::CreateAndReview { candidate, .. } => {
                named.insert(candidate);
            }
            Decision::Create => {}
        }
        *decision = Some(found);
    }

    decisions
        .into_iter()
        .map(|decision| decision.unwrap_or(Decision::Create))
        .collect()
}

/// The loose layer for one row. `stored` pairs each stored row with its words; `named` holds the
/// candidates earlier questions of the file named; `file_days` is the first and last posted
/// dates of the file's rows.
///
/// `L` is the unclaimed stored rows with the row's amount, dated at most `loose_match_days` from
/// it, whose descriptions share enough words; `open` is the rows of `L` that are not
/// `same_source`. Exactly one open row: merge into it, unless it is a posted row from elsewhere
/// (`from_elsewhere`) dated another day, which raises `match.other_source_other_day` instead (a
/// merge would keep that row's date and lose the row's own, so last week's purchase read in
/// another format would swallow this week's: review focus 4). Several: a question naming the
/// nearest, `match.several_candidates`. None: the first of these that finds an unclaimed stored
/// row raises a question naming the nearest such row:
/// - a `same_source` row of `L` dated within `file_days`, `match.same_source_lookalike`;
/// - for a posted row, a pending row within the days, with enough shared words and another
///   amount of the same sign, `match.pending_amount_changed`;
/// - a row that is not `same_source`, with the same amount, within the days and with too few
///   shared words, `match.different_wording`.
///
/// Otherwise the row is new. "Nearest" is the fewest days from the row, then the lowest id, with
/// the rows of those fewest days not in `named` taken first when there are any
/// (`nearest_unnamed`).
fn loose(
    row: &Incoming,
    stored: &[(&Stored, BTreeSet<&str>)],
    claimed: &HashSet<TransactionId>,
    named: &HashSet<TransactionId>,
    file_days: Option<(::time::Date, ::time::Date)>,
    settings: &Settings,
) -> Decision {
    let row_words = words(&row.cleaned);
    // The unclaimed stored rows within the days, each with whether it shares enough words.
    let near: Vec<(&Stored, bool)> = stored
        .iter()
        .filter(|(s, _)| {
            !claimed.contains(&s.id)
                && days_apart(row.posted_date, s.posted_date)
                    <= u64::from(settings.loose_match_days)
        })
        .map(|(s, s_words)| {
            let shares = shares_enough(
                &row_words,
                s_words,
                settings.loose_match_shared_words_permille,
            );
            (*s, shares)
        })
        .collect();
    let question = |candidate, reason| Decision::CreateAndReview { candidate, reason };

    let loose: Vec<&Stored> = near
        .iter()
        .filter(|(s, shares)| *shares && s.amount_minor == row.amount_minor)
        .map(|(s, _)| *s)
        .collect();
    let open: Vec<&Stored> = loose.iter().copied().filter(|s| !s.same_source).collect();
    if let [only] = open.as_slice() {
        if from_elsewhere(only) && only.posted_date != row.posted_date {
            return question(only.id, "match.other_source_other_day");
        }
        return Decision::Merge {
            into: only.id,
            layer: Layer::Loose,
        };
    }
    let nearest = |rows: &[&Stored]| nearest_unnamed(row.posted_date, rows, named);
    if let Some(candidate) = nearest(&open) {
        return question(candidate, "match.several_candidates");
    }

    let in_file_days = |s: &Stored| {
        file_days.is_some_and(|(first, last)| first <= s.posted_date && s.posted_date <= last)
    };
    let lookalikes: Vec<&Stored> = loose
        .iter()
        .copied()
        .filter(|s| s.same_source && in_file_days(s))
        .collect();
    if let Some(candidate) = nearest(&lookalikes) {
        return question(candidate, "match.same_source_lookalike");
    }

    if row.status == Status::Posted {
        let held: Vec<&Stored> = near
            .iter()
            .filter(|(s, shares)| {
                *shares
                    && s.status == Status::Pending
                    && s.amount_minor != row.amount_minor
                    && s.amount_minor.signum() == row.amount_minor.signum()
            })
            .map(|(s, _)| *s)
            .collect();
        if let Some(candidate) = nearest(&held) {
            return question(candidate, "match.pending_amount_changed");
        }
    }

    let worded: Vec<&Stored> = near
        .iter()
        .filter(|(s, shares)| !*shares && !s.same_source && s.amount_minor == row.amount_minor)
        .map(|(s, _)| *s)
        .collect();
    if let Some(candidate) = nearest(&worded) {
        return question(candidate, "match.different_wording");
    }
    Decision::Create
}

/// A posted row that is not `same_source` and was not entered by hand: a file of another
/// profile or a connection reached it. A merge into it would keep its fields but for a missing
/// transaction date or identifier (task 2.9a, step 6).
fn from_elsewhere(s: &Stored) -> bool {
    s.status == Status::Posted && !s.same_source && s.source_kind != SourceKind::Manual
}

/// The id of a row of `rows` nearest `date`: among the rows the fewest days away, the lowest id
/// not in `named` when there is one, and the lowest id otherwise. Twins read twice are then asked
/// about one stored twin each, and each answer can be `Merged` (stage 2 plan, decision 31); a
/// farther row is never named while a nearer one is in `rows`, so an earlier question about
/// another purchase cannot send a row's question away from the row it repeats (2026-12-17,
/// re-check, note 0016).
fn nearest_unnamed(
    date: ::time::Date,
    rows: &[&Stored],
    named: &HashSet<TransactionId>,
) -> Option<TransactionId> {
    let fewest = rows.iter().map(|s| days_apart(date, s.posted_date)).min()?;
    let nearest = || {
        rows.iter()
            .filter(move |s| days_apart(date, s.posted_date) == fewest)
            .map(|s| s.id)
    };
    nearest()
        .filter(|id| !named.contains(id))
        .min()
        .or_else(|| nearest().min())
}

/// The id of the row with the lowest id, if any.
fn lowest_id<'a>(rows: impl Iterator<Item = &'a Stored>) -> Option<TransactionId> {
    rows.map(|s| s.id).min()
}

/// How many days apart two dates are, whichever comes first.
fn days_apart(a: ::time::Date, b: ::time::Date) -> u64 {
    days_between(a, b).unsigned_abs()
}

/// The words of a cleaned description: its text split on spaces, as a set. Empty pieces are not
/// words, so an empty description has none.
fn words(cleaned: &str) -> BTreeSet<&str> {
    cleaned.split(' ').filter(|word| !word.is_empty()).collect()
}

/// Whether two descriptions share enough words: the words both hold, times 1,000, are at least
/// the words either holds times `permille` (stage 2 plan, decision 12: no floating point). Two
/// descriptions with the same words always do, two empty ones included.
fn shares_enough(a: &BTreeSet<&str>, b: &BTreeSet<&str>, permille: u32) -> bool {
    let both = a.intersection(b).count() as u64;
    let either = a.union(b).count() as u64;
    both.saturating_mul(1000) >= either.saturating_mul(u64::from(permille))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::import::normalise::{clean_description, fingerprint, ordinals};
    use crate::ledger::AccountId;

    const A: AccountId = AccountId(1);
    fn day(d: u8) -> time::Date {
        crate::time::ymd(2026, 9, d).unwrap()
    }
    fn inc(d: u8, minor: i64, text: &str) -> Incoming {
        let cleaned = clean_description(text);
        Incoming {
            posted_date: day(d),
            amount_minor: minor,
            fingerprint: fingerprint(A, day(d), minor, &cleaned),
            cleaned,
            source_id: None,
            ordinal: 0,
            status: Status::Posted,
        }
    }
    fn numbered(mut rows: Vec<Incoming>) -> Vec<Incoming> {
        let n = ordinals(
            &rows
                .iter()
                .map(|r| r.fingerprint.clone())
                .collect::<Vec<_>>(),
        );
        for (row, ordinal) in rows.iter_mut().zip(n) {
            row.ordinal = ordinal;
        }
        rows
    }
    fn st(id: i64, row: &Incoming, same_source: bool) -> Stored {
        Stored {
            id: TransactionId(id),
            posted_date: row.posted_date,
            amount_minor: row.amount_minor,
            cleaned: row.cleaned.clone(),
            source_id: row.source_id.clone(),
            fingerprint: row.fingerprint.clone(),
            ordinal: row.ordinal,
            status: row.status,
            source_kind: if same_source {
                SourceKind::File
            } else {
                SourceKind::Manual
            },
            same_source,
            aliases: Vec::new(),
        }
    }
    fn elsewhere(id: i64, row: &Incoming) -> Stored {
        Stored {
            source_kind: SourceKind::File,
            ..st(id, row, false)
        }
    } // a posted row a file of another profile created (2026-12-17, note 0016)
    fn run(incoming: &[Incoming], stored: &[Stored]) -> Vec<Decision> {
        decide(incoming, stored, false, &Settings::default())
    }
    fn merge(id: i64, layer: Layer) -> Decision {
        Decision::Merge {
            into: TransactionId(id),
            layer,
        }
    }

    #[test]
    fn overlap_creates_nothing_new() {
        let file = numbered(vec![inc(21, -450, "COFFEE"), inc(22, -1200, "BOOKS")]);
        let stored = [st(1, &file[0], true), st(2, &file[1], true)];
        assert_eq!(
            run(&file, &stored),
            [merge(1, Layer::Fingerprint), merge(2, Layer::Fingerprint)]
        );
    }

    #[test]
    fn twins_survive_overlap() {
        let file = numbered(vec![
            inc(24, -450, "COFFEE"),
            inc(24, -450, "COFFEE"),
            inc(24, -450, "COFFEE"),
        ]);
        let stored = [st(1, &file[0], true), st(2, &file[1], true)];
        assert_eq!(
            run(&file, &stored),
            [
                merge(1, Layer::Fingerprint),
                merge(2, Layer::Fingerprint),
                Decision::Create
            ]
        );
    }

    #[test]
    fn rows_from_one_file_never_merge() {
        let file = numbered(vec![inc(24, -450, "COFFEE"), inc(24, -450, "COFFEE")]);
        assert_eq!(run(&file, &[]), [Decision::Create, Decision::Create]);
    }

    #[test]
    fn weekly_identical_purchase_is_not_merged() {
        let last_week = numbered(vec![inc(28, -450, "BRASSFERN COFFEE CO")]);
        let file = numbered(vec![
            inc(28, -450, "BRASSFERN COFFEE CO"),
            inc(30, -450, "BRASSFERN COFFEE CO"),
        ]);
        assert_eq!(
            run(&file, &[st(1, &last_week[0], true)]),
            [merge(1, Layer::Fingerprint), Decision::Create]
        );
        assert_eq!(
            run(
                &file[1..],
                &[st(1, &inc(25, -450, "BRASSFERN COFFEE CO"), true)]
            ),
            [Decision::Create]
        ); // stored row lies before the file's first day: no question raised
    }

    #[test]
    fn same_source_lookalike_inside_the_files_days_is_flagged_not_merged() {
        let file = numbered(vec![
            inc(20, -100, "A"),
            inc(27, -450, "BRASSFERN COFFEE"),
            inc(30, -100, "B"),
        ]);
        let stored = [st(9, &inc(25, -450, "BRASSFERN COFFEE CO"), true)];
        assert_eq!(
            run(&file, &stored)[1],
            Decision::CreateAndReview {
                candidate: TransactionId(9),
                reason: "match.same_source_lookalike"
            }
        );
    }

    #[test]
    fn manual_or_pending_row_is_found_by_the_loose_layer() {
        let file = numbered(vec![inc(4, -450, "BRASSFERN COFFEE CO")]);
        assert_eq!(
            run(&file, &[st(3, &inc(3, -450, "Brassfern coffee"), false)]),
            [merge(3, Layer::Loose)]
        ); // 2 of 3 words shared
        assert_eq!(
            run(&file, &[st(3, &inc(3, -450, "Brassfern"), false)]),
            [Decision::CreateAndReview {
                candidate: TransactionId(3),
                reason: "match.different_wording"
            }]
        ); // 1 of 3: asked, never merged
        assert_eq!(
            run(
                &numbered(vec![inc(12, -450, "BRASSFERN COFFEE CO")]),
                &[st(3, &inc(4, -450, "Brassfern coffee"), false)]
            ),
            [Decision::Create]
        ); // 8 days
        let two = [
            st(3, &inc(1, -450, "Brassfern coffee"), false),
            st(5, &inc(3, -450, "Brassfern coffee"), false),
        ];
        assert_eq!(
            run(&file, &two),
            [Decision::CreateAndReview {
                candidate: TransactionId(5),
                reason: "match.several_candidates"
            }]
        ); // two candidates: the nearest is named, nothing merges
    }

    #[test]
    fn source_id_is_used_only_when_stable_and_the_amount_agrees() {
        let mut row = inc(4, -450, "NEW WORDING");
        row.source_id = Some("F1".into());
        let mut old = st(8, &inc(2, -450, "OLD WORDING"), true);
        old.source_id = Some("F1".into());
        assert_eq!(
            decide(&[row.clone()], &[old.clone()], true, &Settings::default()),
            [merge(8, Layer::SourceId)]
        );
        assert_eq!(
            decide(&[row.clone()], &[old.clone()], false, &Settings::default()),
            [Decision::Create]
        );
        old.amount_minor = -999;
        assert_eq!(
            decide(&[row], &[old], true, &Settings::default()),
            [Decision::Create]
        );
    }

    #[test]
    fn same_days_in_csv_then_ofx_merge_or_ask() {
        // one account's days read once as CSV and once as OFX (task 2.3's wordings): the other
        // profile's row is open, so nothing is silently doubled
        let csv = inc(3, -450, "CARTE X0004 02/09 ÉPICERIE VAUCLOS");
        let ofx = inc(3, -450, "ÉPICERIE VAUCLOS CARTE X0004");
        let asked = [Decision::CreateAndReview {
            candidate: TransactionId(1),
            reason: "match.different_wording",
        }];
        assert_eq!(
            run(&numbered(vec![ofx.clone()]), &[elsewhere(1, &csv)]),
            asked
        );
        assert_eq!(run(&numbered(vec![csv]), &[elsewhere(1, &ofx)]), asked);
    }

    #[test]
    fn pending_row_with_a_different_posted_amount_raises_a_question() {
        let mut hold = st(4, &inc(2, -5000, "HOTEL VAUCLOS"), false);
        hold.status = Status::Pending;
        let file = numbered(vec![inc(5, -6240, "HOTEL VAUCLOS")]);
        assert_eq!(
            run(&file, &[hold.clone()]),
            [Decision::CreateAndReview {
                candidate: TransactionId(4),
                reason: "match.pending_amount_changed"
            }]
        );
        hold.status = Status::Posted;
        assert_eq!(run(&file, &[hold]), [Decision::Create]); // only a pending row is replaced by another amount
    }

    // Tests added beside the plan's (note 0016).

    fn ask(id: i64, reason: ReasonCode) -> Decision {
        Decision::CreateAndReview {
            candidate: TransactionId(id),
            reason,
        }
    }
    fn pending(mut row: Stored) -> Stored {
        row.status = Status::Pending;
        row
    }

    #[test]
    fn no_rows_give_no_decisions() {
        assert!(run(&[], &[]).is_empty());
        assert!(run(&[], &[st(1, &inc(3, -450, "COFFEE"), false)]).is_empty());
    }

    #[test]
    fn a_merge_claims_its_row_and_a_question_does_not() {
        let manual = [st(3, &inc(3, -450, "Brassfern coffee"), false)];
        let twins = numbered(vec![
            inc(4, -450, "BRASSFERN COFFEE CO"),
            inc(4, -450, "BRASSFERN COFFEE CO"),
        ]);
        assert_eq!(
            run(&twins, &manual),
            [merge(3, Layer::Loose), Decision::Create]
        );
        // 1 of 2 words: asked about row 3, which stays open to the next row of the file.
        let file = numbered(vec![
            inc(2, -450, "BRASSFERN"),
            inc(4, -450, "BRASSFERN COFFEE CO"),
        ]);
        assert_eq!(
            run(&file, &manual),
            [ask(3, "match.different_wording"), merge(3, Layer::Loose)]
        );
        // A row merged by an exact layer is offered to no later layer.
        let exact = numbered(vec![
            inc(3, -450, "Brassfern coffee"),
            inc(4, -450, "BRASSFERN COFFEE CO"),
        ]);
        assert_eq!(
            run(&exact, &manual),
            [merge(3, Layer::Fingerprint), Decision::Create]
        );
    }

    #[test]
    fn source_id_layer_comes_first_and_takes_the_lowest_unclaimed_id() {
        let mut first = inc(4, -450, "NEW WORDING");
        first.source_id = Some("F1".into());
        let mut old = st(8, &inc(2, -450, "OLD WORDING"), true);
        old.source_id = Some("F1".into());
        // The second row's fingerprint is row 8's, which the identifier already claimed.
        let rows = [first.clone(), inc(2, -450, "OLD WORDING")];
        assert_eq!(
            decide(&rows, &[old.clone()], true, &Settings::default()),
            [merge(8, Layer::SourceId), Decision::Create]
        );
        let mut twin = old.clone();
        twin.id = TransactionId(6);
        assert_eq!(
            decide(
                &[first.clone(), first.clone(), first],
                &[old, twin],
                true,
                &Settings::default()
            ),
            [
                merge(6, Layer::SourceId),
                merge(8, Layer::SourceId),
                Decision::Create
            ]
        );
    }

    #[test]
    fn fingerprint_layer_needs_the_same_ordinal_and_takes_the_lowest_id() {
        let file = numbered(vec![inc(24, -450, "COFFEE")]);
        let mut second_twin = st(2, &file[0], true);
        second_twin.ordinal = 1;
        assert_eq!(
            run(&file, &[second_twin]),
            [ask(2, "match.same_source_lookalike")]
        );
        assert_eq!(
            run(&file, &[st(5, &file[0], true), st(4, &file[0], true)]),
            [merge(4, Layer::Fingerprint)]
        );
    }

    #[test]
    fn only_open_rows_are_candidates_and_the_nearest_lowest_id_is_named() {
        let file = numbered(vec![inc(4, -450, "BRASSFERN COFFEE CO")]);
        let one_open = [
            st(3, &inc(3, -450, "Brassfern coffee"), true),
            st(5, &inc(2, -450, "Brassfern coffee"), false),
        ];
        assert_eq!(run(&file, &one_open), [merge(5, Layer::Loose)]);
        let tie = [
            st(7, &inc(3, -450, "Brassfern coffee"), false),
            st(6, &inc(5, -450, "Brassfern coffee"), false),
            st(2, &inc(1, -450, "Brassfern coffee"), false),
        ];
        assert_eq!(run(&file, &tie), [ask(6, "match.several_candidates")]);
        let worded = [
            st(9, &inc(6, -450, "Brassfern"), false),
            st(8, &inc(2, -450, "Brassfern"), false),
        ];
        assert_eq!(run(&file, &worded), [ask(8, "match.different_wording")]);
    }

    #[test]
    fn a_lookalike_counts_from_the_files_first_day_to_its_last() {
        let file = numbered(vec![
            inc(10, -100, "A"),
            inc(14, -450, "BRASSFERN COFFEE CO"),
            inc(17, -100, "B"),
        ]);
        for (stored_day, raised) in [(9, false), (10, true), (17, true), (18, false)] {
            let stored = [st(1, &inc(stored_day, -450, "BRASSFERN COFFEE"), true)];
            let expected = if raised {
                ask(1, "match.same_source_lookalike")
            } else {
                Decision::Create
            };
            assert_eq!(run(&file, &stored)[1], expected, "day {stored_day}");
        }
        // A row from the same source with too few shared words is no question at all.
        let stored = [st(1, &inc(12, -450, "BRASSFERN"), true)];
        assert_eq!(run(&file, &stored)[1], Decision::Create);
    }

    #[test]
    fn the_three_questions_come_in_the_stated_order() {
        let file = numbered(vec![inc(4, -450, "BRASSFERN COFFEE CO")]);
        let lookalike = st(1, &inc(4, -450, "BRASSFERN COFFEE"), true);
        let hold = pending(st(2, &inc(4, -400, "BRASSFERN COFFEE CO"), false));
        let worded = st(3, &inc(4, -450, "BRASSFERN"), false);
        assert_eq!(
            run(&file, &[worded.clone(), hold.clone(), lookalike]),
            [ask(1, "match.same_source_lookalike")]
        );
        assert_eq!(
            run(&file, &[worded.clone(), hold]),
            [ask(2, "match.pending_amount_changed")]
        );
        assert_eq!(run(&file, &[worded]), [ask(3, "match.different_wording")]);
    }

    #[test]
    fn a_pending_question_needs_a_posted_row_the_same_sign_and_the_days() {
        let hold = [pending(st(4, &inc(2, -5000, "HOTEL VAUCLOS"), false))];
        let one = |d: u8, minor: i64, text: &str| run(&numbered(vec![inc(d, minor, text)]), &hold);
        assert_eq!(
            one(9, -6240, "HOTEL VAUCLOS"),
            [ask(4, "match.pending_amount_changed")]
        ); // 7 days
        assert_eq!(one(10, -6240, "HOTEL VAUCLOS"), [Decision::Create]); // 8 days
        assert_eq!(one(5, 6240, "HOTEL VAUCLOS"), [Decision::Create]); // a refund
        assert_eq!(one(5, -6240, "HOTEL"), [Decision::Create]); // 1 of 2 words
        assert_eq!(one(5, -5000, "HOTEL VAUCLOS"), [merge(4, Layer::Loose)]);
        let mut held_again = numbered(vec![inc(5, -6240, "HOTEL VAUCLOS")]);
        held_again[0].status = Status::Pending;
        assert_eq!(run(&held_again, &hold), [Decision::Create]);
    }

    #[test]
    fn thresholds_come_from_the_settings() {
        let file = numbered(vec![inc(10, -450, "BRASSFERN COFFEE CO")]);
        let manual = [st(3, &inc(3, -450, "Brassfern coffee"), false)]; // 7 days, 2 of 3 words
        assert_eq!(run(&file, &manual), [merge(3, Layer::Loose)]);
        let six_days = Settings {
            loose_match_days: 6,
            ..Settings::default()
        };
        assert_eq!(decide(&file, &manual, false, &six_days), [Decision::Create]);
        let every_word = Settings {
            loose_match_shared_words_permille: 1000,
            ..Settings::default()
        };
        assert_eq!(
            decide(&file, &manual, false, &every_word),
            [ask(3, "match.different_wording")]
        );
        // 3 of 5 words is exactly 600 thousandths; 2 of 6 is not.
        let file = numbered(vec![inc(4, -450, "ALPHA BRAVO CHARLIE DELTA")]);
        let three = [st(3, &inc(4, -450, "ALPHA BRAVO CHARLIE ECHO"), false)];
        assert_eq!(run(&file, &three), [merge(3, Layer::Loose)]);
        let two = [st(3, &inc(4, -450, "ALPHA BRAVO ECHO FOXTROT"), false)];
        assert_eq!(run(&file, &two), [ask(3, "match.different_wording")]);
    }

    // Tests added for the review of tasks 2.8 to 2.9b (2026-12-17, note 0016).

    #[test]
    fn a_posted_row_from_elsewhere_merges_only_on_its_own_day() {
        let file = numbered(vec![inc(18, -450, "BRASSFERN COFFEE CO")]);
        // Last week's coffee, read in another format: asked about, never merged away.
        let last_week = elsewhere(1, &inc(13, -450, "BRASSFERN COFFEE CO"));
        assert_eq!(
            run(&file, std::slice::from_ref(&last_week)),
            [ask(1, "match.other_source_other_day")]
        );
        // The same day in another wording: merged.
        let same_day = elsewhere(1, &inc(18, -450, "BRASSFERN COFFEE"));
        assert_eq!(run(&file, &[same_day]), [merge(1, Layer::Loose)]);
        // A manual entry, a pending row and a connection's pending row still merge on another day.
        let manual = st(1, &inc(13, -450, "BRASSFERN COFFEE"), false);
        assert_eq!(run(&file, &[manual]), [merge(1, Layer::Loose)]);
        let held = pending(elsewhere(1, &inc(13, -450, "BRASSFERN COFFEE")));
        assert_eq!(run(&file, &[held]), [merge(1, Layer::Loose)]);
        // Beside another open row it is one of several, as before.
        let manual = st(2, &inc(17, -450, "BRASSFERN COFFEE"), false);
        assert_eq!(
            run(&file, &[last_week, manual]),
            [ask(2, "match.several_candidates")]
        );
    }

    #[test]
    fn the_fingerprint_layer_finds_a_row_by_what_its_raw_records_were_read_as() {
        let file = numbered(vec![
            inc(13, -450, "BRASSFERN CAFE ROASTERY"),
            inc(13, -450, "BRASSFERN CAFE ROASTERY"),
        ]);
        // Row 1 was created by another format's file; the second twin of this format merged
        // into it, by a match or an answer. The alias needs its ordinal too.
        let mut kept = st(1, &inc(13, -450, "BRASSFERN COFFEE CO"), true);
        kept.aliases = vec![(file[1].fingerprint.clone(), 1)];
        assert_eq!(
            run(&file, &[kept.clone()]),
            [Decision::Create, merge(1, Layer::Fingerprint)]
        );
        kept.aliases = vec![(file[0].fingerprint.clone(), 0)];
        let own = st(2, &file[1], true);
        assert_eq!(
            run(&file, &[own, kept]),
            [merge(1, Layer::Fingerprint), merge(2, Layer::Fingerprint)]
        );
    }

    #[test]
    fn questions_of_one_file_spread_over_equally_near_candidates() {
        let twins = [
            elsewhere(1, &inc(24, -450, "BRASSFERN COFFEE CO")),
            elsewhere(2, &inc(24, -450, "BRASSFERN COFFEE CO")),
        ];
        let three = numbered(vec![
            inc(24, -450, "BRASSFERN COFFEE CO PORTLAND"),
            inc(24, -450, "BRASSFERN COFFEE CO PORTLAND"),
            inc(24, -450, "BRASSFERN COFFEE CO PORTLAND"),
        ]);
        // One stored twin each; a third row falls back to the nearest.
        assert_eq!(
            run(&three, &twins),
            [
                ask(1, "match.several_candidates"),
                ask(2, "match.several_candidates"),
                ask(1, "match.several_candidates")
            ]
        );
        let worded = numbered(vec![
            inc(24, -450, "BRASSFERN ROASTERS"),
            inc(24, -450, "BRASSFERN ROASTERS"),
        ]);
        assert_eq!(
            run(&worded, &twins),
            [
                ask(1, "match.different_wording"),
                ask(2, "match.different_wording")
            ]
        );
        // Only rows equally near count as one: a farther row is never named while a nearer one
        // is a candidate, named before or not (2026-12-17, re-check, note 0016).
        let near_and_far = [
            elsewhere(1, &inc(24, -450, "BRASSFERN")),
            elsewhere(2, &inc(20, -450, "BRASSFERN")),
        ];
        assert_eq!(
            run(&worded, &near_and_far),
            [
                ask(1, "match.different_wording"),
                ask(1, "match.different_wording")
            ]
        );
    }

    // Test added for the re-check of tasks 2.8 to 2.9b (2026-12-17, note 0016).

    #[test]
    fn an_earlier_question_never_sends_a_later_row_to_a_farther_candidate() {
        // Another format's coffees of the 13th and the 16th; this file's 4.50 newspaper of the
        // 13th, then its coffee of the 13th in other words.
        let coffees = [
            elsewhere(1, &inc(13, -450, "BRASSFERN COFFEE CO")),
            elsewhere(2, &inc(16, -450, "BRASSFERN COFFEE CO")),
        ];
        let file = numbered(vec![
            inc(13, -450, "PINDLEWICK NEWS"),
            inc(13, -450, "BRASSFERN COFFEE CO PDX"),
        ]);
        assert_eq!(
            run(&file, &coffees),
            [
                ask(1, "match.different_wording"),
                ask(1, "match.several_candidates")
            ]
        );
        // Among rows equally near, an unnamed one is still preferred.
        let twins = [
            elsewhere(1, &inc(13, -450, "BRASSFERN COFFEE CO")),
            elsewhere(2, &inc(13, -450, "BRASSFERN COFFEE CO")),
            elsewhere(3, &inc(16, -450, "BRASSFERN COFFEE CO")),
        ];
        assert_eq!(
            run(&file, &twins),
            [
                ask(1, "match.different_wording"),
                ask(2, "match.several_candidates")
            ]
        );
    }

    #[test]
    fn words_are_sets_and_two_empty_descriptions_share_them() {
        assert_eq!(words("A B A"), BTreeSet::from(["A", "B"]));
        assert!(words("").is_empty());
        let none = BTreeSet::new();
        assert!(shares_enough(&none, &none, 600));
        assert!(!shares_enough(&none, &words("A"), 600));
        assert!(!shares_enough(
            &words("COFFEE COFFEE COFFEE SHOP"),
            &words("COFFEE"),
            600
        ));
        assert!(shares_enough(&words("A B"), &words("B A"), 1000));
    }
}
