//! The limits of apps (`specs/072-agent-apps/plan.md`, Constraints).

use std::time::Duration;

/// The longest app name, in characters, after trimming.
pub const MAX_NAME_CHARS: usize = 60;
/// The longest app description, in characters.
pub const MAX_DESCRIPTION_CHARS: usize = 500;
/// The longest icon name.
pub const MAX_ICON_BYTES: usize = 64;

/// The most functions a manifest may hold.
pub const MAX_FUNCTIONS: usize = 64;
/// The largest function script, in bytes.
pub const MAX_SCRIPT_BYTES: usize = 64 * 1024;
/// The most schedules a manifest may hold.
pub const MAX_SCHEDULES: usize = 16;
/// The longest `ask` instruction, in characters.
pub const MAX_ASK_CHARS: usize = 2_000;
/// The most page tools, the client-tool cap.
pub const MAX_PAGE_TOOLS: usize = 32;
/// The most migrations an app may accumulate.
pub const MAX_MIGRATIONS: usize = 500;
/// The largest manifest JSON, in bytes.
pub const MAX_MANIFEST_BYTES: usize = 256 * 1024;

/// The largest app database file, in bytes (FR-019).
pub const MAX_DATABASE_BYTES: u64 = 256 * 1024 * 1024;
/// The most bytes of files one app keeps (FR-019).
pub const MAX_FILES_BYTES: u64 = 256 * 1024 * 1024;
/// The largest single file an app takes.
pub const MAX_APP_FILE_BYTES: u64 = 25 * 1024 * 1024;
/// Messages an app's page may send to its chat in a minute.
pub const PAGE_SENDS_PER_MINUTE: usize = 20;
/// How soon after the person's press or key a page may send (FR-021a).
pub const GESTURE_WINDOW: Duration = Duration::from_secs(10);
/// The longest message a page may send, in characters.
pub const MAX_SEND_CHARS: usize = 4_000;
/// The most files one message from a page carries.
pub const MAX_SEND_FILES: usize = 10;
/// The largest single value or row in an app database.
pub const MAX_VALUE_BYTES: i32 = 8 * 1024 * 1024;
/// The longest SQL statement a page, a function or the driver may run.
pub const MAX_SQL_BYTES: i32 = 100_000;

/// How long and how much one query may take and return.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QueryLimits {
    pub timeout: Duration,
    pub max_rows: usize,
    /// The approximate size of the returned values.
    pub max_bytes: usize,
}

/// A query from the app's page.
pub const PAGE_QUERY: QueryLimits = QueryLimits {
    timeout: Duration::from_secs(2),
    max_rows: 5_000,
    max_bytes: 4 * 1024 * 1024,
};

/// A query from the driver or a function.
pub const DRIVER_QUERY: QueryLimits = QueryLimits {
    timeout: Duration::from_secs(10),
    max_rows: 20_000,
    max_bytes: 8 * 1024 * 1024,
};

/// How long a migration may run.
pub const MIGRATION_TIMEOUT: Duration = Duration::from_secs(30);

/// Function calls an app's page may make in a minute.
pub const PAGE_CALLS_PER_MINUTE: usize = 30;
/// The longest a call from the page waits for its function.
pub const MAX_CALL_WAIT: Duration = Duration::from_secs(120);
/// The largest input a page may call a function with, in bytes.
pub const MAX_CALL_INPUT_BYTES: usize = 256 * 1024;

