//! Raw data collected from GitHub, before any statistics are worked out.
//! Everything here is serialisable so a fetch can be saved and replayed later.

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RawData {
    pub login: String,
    pub name: Option<String>,
    pub avatar_url: String,
    pub year: i32,
    pub totals: Totals,
    /// One entry per calendar day of the year.
    pub calendar: Vec<Day>,
    /// Commit counts per repository for the year.
    pub repos: Vec<RepoActivity>,
    /// A sample of commits with timestamps (from the busiest repositories).
    pub commits: Vec<CommitSample>,
    /// The year before, for the comparison slide. Has no commit samples.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub previous: Option<Box<RawData>>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Totals {
    pub commits: u32,
    pub pull_requests: u32,
    pub issues: u32,
    pub reviews: u32,
    pub repos_created: u32,
    /// Contributions GitHub hides because they are in private repos.
    pub restricted: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Day {
    pub date: NaiveDate,
    pub count: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RepoActivity {
    pub name: String,
    pub is_private: bool,
    pub language: Option<String>,
    pub color: Option<String>,
    pub commits: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommitSample {
    pub at: DateTime<Utc>,
    pub headline: String,
    pub additions: u32,
    pub deletions: u32,
    pub repo: String,
}
