//! Synthetic data so the page can be built and tested without a GitHub token.
//! Uses a tiny fixed-seed generator so every run gives the same result.

use chrono::{Datelike, Duration, NaiveDate, TimeZone, Utc, Weekday};

use crate::model::{CommitSample, Day, RawData, RepoActivity, Totals};

struct Lcg(u64);

impl Lcg {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        self.0 >> 33
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

const HEADLINES: &[&str] = &[
    "Fix layout bug on dashboard",
    "Add login screen",
    "Wire up Dataverse table",
    "Refactor flow for approvals",
    "Fix typo in README",
    "Add dark mode toggle",
    "Improve loading state",
    "Add unit tests for parser",
    "Fix broken link on portfolio",
    "Tidy up styles",
    "Add new KPI card",
    "Fix date format bug",
];

pub fn demo(login: &str, year: i32) -> RawData {
    let mut this_year = build(login, year, 2026, 100, true);
    // A quieter year before, so the comparison slide has something to say.
    this_year.previous = Some(Box::new(build(login, year - 1, 2025, 72, false)));
    this_year
}

fn build(login: &str, year: i32, seed: u64, activity: u64, with_commits: bool) -> RawData {
    let mut rng = Lcg(seed);
    let start = NaiveDate::from_ymd_opt(year, 1, 1).unwrap();
    let end = NaiveDate::from_ymd_opt(year, 12, 31).unwrap();

    let mut calendar = Vec::new();
    let mut d = start;
    while d <= end {
        let weekend = matches!(d.weekday(), Weekday::Sat | Weekday::Sun);
        // Quiet patches in May and August, a hot streak in October.
        let quiet = matches!(d.month(), 5 | 8);
        let hot = d.month() == 10 && d.day() >= 5 && d.day() <= 28;
        let chance = (if hot { 100 } else if quiet { 15 } else if weekend { 35 } else { 70 }) * activity / 100;
        let count = if rng.below(100) < chance {
            let base = 1 + rng.below(6) as u32;
            if hot { base + 3 } else { base }
        } else {
            0
        };
        calendar.push(Day { date: d, count });
        d += Duration::days(1);
    }

    let repos = vec![
        repo("Sphellep04/portfolio", false, "TypeScript", "#3178c6", 140),
        repo("salt-essential/sip-power-apps", true, "PowerShell", "#012456", 96),
        repo("Sphellep04/monthly-budget", false, "JavaScript", "#f1e05a", 61),
        repo("Sphellep04/rs-pilot", true, "Python", "#3572A5", 44),
        repo("Sphellep04/toybox", false, "HTML", "#e34c26", 31),
        repo("Sphellep04/date-invite", false, "CSS", "#663399", 12),
    ];

    let mut commits = Vec::new();
    let samples = if with_commits { 320 } else { 0 };
    for _ in 0..samples {
        let day = calendar[rng.below(calendar.len() as u64) as usize].date;
        // Skew towards evenings and late nights.
        let hour = match rng.below(10) {
            0..=1 => 9 + rng.below(5),
            2..=4 => 14 + rng.below(4),
            5..=7 => 19 + rng.below(4),
            _ => rng.below(4),
        };
        let at = Utc
            .with_ymd_and_hms(year, day.month(), day.day(), hour as u32, rng.below(60) as u32, 0)
            .unwrap();
        commits.push(CommitSample {
            at,
            headline: HEADLINES[rng.below(HEADLINES.len() as u64) as usize].to_string(),
            additions: rng.below(300) as u32,
            deletions: rng.below(120) as u32,
            repo: repos[rng.below(repos.len() as u64) as usize].name.clone(),
        });
    }

    RawData {
        login: login.to_string(),
        name: Some("Demo Developer".to_string()),
        avatar_url: String::new(),
        year,
        totals: Totals {
            commits: repos.iter().map(|r| r.commits).sum(),
            pull_requests: 23,
            issues: 9,
            reviews: 14,
            repos_created: 7,
            restricted: 140,
        },
        calendar,
        repos,
        commits,
        previous: None,
    }
}

fn repo(name: &str, is_private: bool, lang: &str, color: &str, commits: u32) -> RepoActivity {
    RepoActivity {
        name: name.to_string(),
        is_private,
        language: Some(lang.to_string()),
        color: Some(color.to_string()),
        commits,
    }
}
