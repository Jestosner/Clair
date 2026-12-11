use chrono::{DateTime, Utc};
use rs_fsrs::{Card as FsrsCard, FSRS, Rating as FsrsRating, State as FsrsState};
use uuid::Uuid;

use crate::{CardId, CardState, RatingPreview, ReviewRating, ReviewRecord, SrsState};

/// Result of applying a spaced-repetition review grade to a flashcard.
#[derive(Debug, Clone, PartialEq)]
pub struct ScheduleOutcome {
    pub next_srs: SrsState,
    pub review_record: ReviewRecord,
}

/// Abstraction over any spaced-repetition scheduling algorithm (FSRS, SM-2, etc.).
pub trait Scheduler: Send + Sync {
    /// Returns human-readable next-interval labels for all 4 Anki buttons without mutating state.
    fn preview(&self, srs: &SrsState, now: DateTime<Utc>) -> RatingPreview;

    /// Computes the next memory state and review log entry for a chosen rating.
    fn schedule(
        &self,
        card_id: CardId,
        srs: &SrsState,
        rating: ReviewRating,
        now: DateTime<Utc>,
    ) -> ScheduleOutcome;
}

/// Production scheduler backed by the lightweight `rs-fsrs` implementation of FSRS.
#[derive(Debug, Default, Clone)]
pub struct FsrsScheduler {
    engine: FSRS,
}

impl FsrsScheduler {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }
}

impl Scheduler for FsrsScheduler {
    fn preview(&self, srs: &SrsState, now: DateTime<Utc>) -> RatingPreview {
        let record_log = self.engine.repeat(to_fsrs_card(srs, now), now);
        let label_for = |rating: FsrsRating| -> String {
            record_log.get(&rating).map_or_else(
                || "—".to_owned(),
                |info| format_interval(now, info.card.due),
            )
        };

        RatingPreview {
            again: label_for(FsrsRating::Again),
            hard: label_for(FsrsRating::Hard),
            good: label_for(FsrsRating::Good),
            easy: label_for(FsrsRating::Easy),
        }
    }

    fn schedule(
        &self,
        card_id: CardId,
        srs: &SrsState,
        rating: ReviewRating,
        now: DateTime<Utc>,
    ) -> ScheduleOutcome {
        let previous_state = srs.state;
        let info = self
            .engine
            .next(to_fsrs_card(srs, now), now, to_fsrs_rating(rating));

        let next_srs = from_fsrs_card(&info.card);
        let review_record = ReviewRecord {
            id: Uuid::new_v4(),
            card_id,
            rating,
            elapsed_days: info.review_log.elapsed_days,
            scheduled_days: info.review_log.scheduled_days,
            previous_state,
            reviewed_at: now,
        };

        ScheduleOutcome {
            next_srs,
            review_record,
        }
    }
}

fn to_fsrs_card(srs: &SrsState, now: DateTime<Utc>) -> FsrsCard {
    FsrsCard {
        due: srs.due,
        stability: srs.stability,
        difficulty: srs.difficulty,
        elapsed_days: srs.elapsed_days,
        scheduled_days: srs.scheduled_days,
        reps: srs.reps,
        lapses: srs.lapses,
        state: match srs.state {
            CardState::New => FsrsState::New,
            CardState::Learning => FsrsState::Learning,
            CardState::Review => FsrsState::Review,
            CardState::Relearning => FsrsState::Relearning,
        },
        last_review: srs.last_review.unwrap_or(now),
    }
}

fn from_fsrs_card(card: &FsrsCard) -> SrsState {
    SrsState {
        due: card.due,
        stability: card.stability,
        difficulty: card.difficulty,
        elapsed_days: card.elapsed_days,
        scheduled_days: card.scheduled_days,
        reps: card.reps,
        lapses: card.lapses,
        state: match card.state {
            FsrsState::New => CardState::New,
            FsrsState::Learning => CardState::Learning,
            FsrsState::Review => CardState::Review,
            FsrsState::Relearning => CardState::Relearning,
        },
        last_review: Some(card.last_review),
    }
}

const fn to_fsrs_rating(rating: ReviewRating) -> FsrsRating {
    match rating {
        ReviewRating::Again => FsrsRating::Again,
        ReviewRating::Hard => FsrsRating::Hard,
        ReviewRating::Good => FsrsRating::Good,
        ReviewRating::Easy => FsrsRating::Easy,
    }
}

/// Formats the duration between `now` and `due` as an Anki-style short interval label.
#[must_use]
pub fn format_interval(now: DateTime<Utc>, due: DateTime<Utc>) -> String {
    let secs = due.signed_duration_since(now).num_seconds().max(0);
    if secs < 60 {
        return "<1m".to_owned();
    }

    let mins = secs / 60;
    if mins < 60 {
        return format!("{mins}m");
    }

    let hours = mins / 60;
    if hours < 24 {
        return format!("{hours}h");
    }

    let whole_days = (secs + 43_200) / 86_400;
    if whole_days < 30 {
        return format!("{whole_days}d");
    }

    let days_f = f64::from(u32::try_from(whole_days).unwrap_or(u32::MAX));
    if whole_days < 365 {
        return format!("{:.1}mo", days_f / 30.0);
    }

    format!("{:.1}y", days_f / 365.0)
}

#[cfg(test)]
mod tests {
    use chrono::Duration;

    use super::*;

    #[test]
    fn fsrs_scheduler_advances_new_card_and_tracks_lapses() {
        let scheduler = FsrsScheduler::new();
        let card_id = CardId::new();
        let t0 = DateTime::parse_from_rfc3339("2026-12-11T12:00:00Z")
            .expect("valid timestamp")
            .with_timezone(&Utc);

        let initial = SrsState::new(t0);
        let preview = scheduler.preview(&initial, t0);
        assert_ne!(preview.again, "");
        assert_ne!(preview.good, "");
        assert_ne!(preview.easy, "");

        // Grade Easy on first sight -> jumps straight to Review with future due date.
        let first = scheduler.schedule(card_id, &initial, ReviewRating::Easy, t0);
        assert_eq!(first.next_srs.reps, 1);
        assert_eq!(first.next_srs.lapses, 0);
        assert_eq!(first.next_srs.state, CardState::Review);
        assert!(first.next_srs.due > t0);
        assert_eq!(first.review_record.previous_state, CardState::New);

        // Forget it later -> Again increments lapses and enters Relearning.
        let t1 = first.next_srs.due;
        let lapsed = scheduler.schedule(card_id, &first.next_srs, ReviewRating::Again, t1);
        assert_eq!(lapsed.next_srs.lapses, 1);
        assert_eq!(lapsed.next_srs.state, CardState::Relearning);
        assert_eq!(lapsed.review_record.rating, ReviewRating::Again);
    }

    #[test]
    fn format_interval_matches_anki_labels() {
        let base = DateTime::parse_from_rfc3339("2026-12-11T12:00:00Z")
            .expect("valid timestamp")
            .with_timezone(&Utc);

        assert_eq!(format_interval(base, base + Duration::seconds(30)), "<1m");
        assert_eq!(format_interval(base, base + Duration::minutes(10)), "10m");
        assert_eq!(format_interval(base, base + Duration::hours(6)), "6h");
        assert_eq!(format_interval(base, base + Duration::days(4)), "4d");
        assert_eq!(format_interval(base, base + Duration::days(45)), "1.5mo");
        assert_eq!(format_interval(base, base + Duration::days(400)), "1.1y");
    }
}
