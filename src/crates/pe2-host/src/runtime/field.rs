use std::time::{Duration, Instant};

pub const FIELD: Duration = Duration::from_nanos(16_683_350);

pub fn next(at: Instant, now: Instant) -> Instant {
    let next = at + FIELD;
    if next < now { now + FIELD } else { next }
}
