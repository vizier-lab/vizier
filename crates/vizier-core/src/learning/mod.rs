//! Learning from chats once they are quiet: when one is due, and what happens to it after a try.

pub mod changes;
pub mod prompt;
pub(crate) mod run;
pub mod stretch;

use std::time::Duration;

/// How long a chat stays quiet after the agent's last turn before it is reflected on. Under the
/// five minutes after which common providers drop a cached prompt.
pub const QUIET_PERIOD: Duration = Duration::from_secs(3 * 60);

/// How long after a failed try the next one is, by the number of failures in a row.
pub const RETRY_DELAYS: [Duration; 2] = [Duration::from_secs(60), Duration::from_secs(5 * 60)];

/// The failures in a row after which a chat waits until it is active again.
pub const MAX_ATTEMPTS: u32 = RETRY_DELAYS.len() as u32 + 1;

/// How long a reflection refused for a rate limit waits. It does not count as a failure.
pub const RATE_LIMIT_DELAY: Duration = Duration::from_secs(5 * 60);

/// How long until a due chat that is busy is looked at again.
pub const BUSY_RECHECK: Duration = Duration::from_secs(30);

/// How long until a due chat that found the limit reached is looked at again, when none of the
/// agent's own reflections ends before.
pub const LIMIT_RECHECK: Duration = Duration::from_secs(10);

/// A chat that has been due this long means reflections are not keeping up.
pub const WAIT_WARNING: Duration = Duration::from_secs(10 * 60);

/// Why a try did not finish.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failure {
    Error,
    RateLimited,
}
