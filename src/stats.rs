//! Turns `RawData` into the numbers and labels the story page shows.

use std::collections::HashMap;

use chrono::{Datelike, Duration, NaiveDate, Timelike};
use serde::Serialize;

use crate::model::{Day, RawData, RepoActivity, Totals};

/// Commits with more lines added than this are almost always generated or
/// copied-in files (a build folder, a vendored library), not written work.
const GENERATED_COMMIT_LINES: u32 = 20_000;

const MONTHS: [&str; 12] = [
    "January", "February", "March", "April", "May", "June", "July", "August", "September",
    "October", "November", "December",
];
const WEEKDAYS: [&str; 7] = [
    "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday",
];

const STOP_WORDS: &[&str] = &[
    "the", "and", "for", "with", "from", "into", "this", "that", "was", "are", "not", "but",
    "merge", "branch", "pull", "request", "update", "updated", "commit", "initial",
];

#[derive(Debug, Serialize)]
pub struct Wrap {
    pub login: String,
    pub name: Option<String>,
    pub avatar_url: String,
    pub year: i32,
    pub totals: Totals,
    pub total_contributions: u32,
    pub active_days: u32,
    pub longest_streak: Streak,
    pub busiest_day: Option<Peak>,
    pub busiest_month: Option<Peak>,
    pub busiest_weekday: Option<Peak>,
    pub monthly: [u32; 12],
    pub weekday: [u32; 7],
    pub weekday_names: [&'static str; 7],
    pub month_names: [&'static str; 12],
    pub hours: [u32; 24],
    pub hour_samples: u32,
    pub peak_hour: Option<u32>,
    pub top_repos: Vec<TopRepo>,
    /// All private repositories as one count, when their names are hidden.
    pub private_total: Option<PrivateTotal>,
    pub languages: Vec<Language>,
    pub words: Vec<Word>,
    pub biggest_commit: Option<BigCommit>,
    pub persona: Persona,
    pub compare: Option<Comparison>,
    pub calendar: Vec<Day>,
}

#[derive(Debug, Serialize, Default)]
pub struct Streak {
    pub days: u32,
    pub start: Option<NaiveDate>,
    pub end: Option<NaiveDate>,
}

#[derive(Debug, Serialize)]
pub struct Peak {
    pub label: String,
    pub count: u32,
}

#[derive(Debug, Serialize)]
pub struct TopRepo {
    pub name: String,
    pub commits: u32,
    pub language: Option<String>,
    pub color: Option<String>,
    pub is_private: bool,
}

/// Private work as numbers only: how many repositories, how many commits.
#[derive(Debug, Serialize, PartialEq)]
pub struct PrivateTotal {
    pub repos: u32,
    pub commits: u32,
}

#[derive(Debug, Serialize)]
pub struct Language {
    pub name: String,
    pub color: String,
    pub commits: u32,
    pub percent: f32,
}

#[derive(Debug, Serialize)]
pub struct Word {
    pub word: String,
    pub count: u32,
}

#[derive(Debug, Serialize)]
pub struct BigCommit {
    pub headline: String,
    pub lines: u32,
    pub repo: String,
    pub is_private: bool,
}

/// How this year stacks up against the one before.
#[derive(Debug, Serialize)]
pub struct Comparison {
    pub year: i32,
    pub total: u32,
    pub delta: i64,
    /// None when the previous year had nothing to compare with.
    pub percent: Option<f32>,
    pub commits: u32,
    pub commits_delta: i64,
    pub active_days: u32,
    pub active_days_delta: i64,
    pub streak: u32,
    pub streak_delta: i64,
    /// True when this year is not over yet, so the gap may still change.
    pub this_year_partial: bool,
}

#[derive(Debug, Serialize)]
pub struct Persona {
    pub title: String,
    pub blurb: String,
}

pub struct Options {
    /// Hours to add to UTC so times of day match where the user lives.
    pub utc_offset_hours: i64,
    /// Show names of private repositories instead of hiding them.
    pub show_private: bool,
    /// Today, so the comparison knows whether the year is still running.
    pub today: NaiveDate,
}

pub fn compute(raw: &RawData, opts: &Options) -> Wrap {
    let calendar = {
        let mut days = raw.calendar.clone();
        days.sort_by_key(|d| d.date);
        days
    };

    let total_contributions: u32 = calendar.iter().map(|d| d.count).sum();
    let active_days = calendar.iter().filter(|d| d.count > 0).count() as u32;

    let mut monthly = [0u32; 12];
    let mut weekday = [0u32; 7];
    for d in &calendar {
        monthly[d.date.month0() as usize] += d.count;
        weekday[d.date.weekday().num_days_from_monday() as usize] += d.count;
    }

    let busiest_day = calendar
        .iter()
        .filter(|d| d.count > 0)
        .max_by_key(|d| (d.count, std::cmp::Reverse(d.date)))
        .map(|d| Peak { label: d.date.format("%-d %B").to_string(), count: d.count });
    let busiest_month = peak(&monthly, &MONTHS);
    let busiest_weekday = peak(&weekday, &WEEKDAYS);

    // Time of day, shifted into the user's own timezone.
    let shift = Duration::hours(opts.utc_offset_hours);
    let mut hours = [0u32; 24];
    for c in &raw.commits {
        hours[(c.at + shift).hour() as usize] += 1;
    }
    let hour_samples: u32 = hours.iter().sum();
    let peak_hour = if hour_samples == 0 {
        None
    } else {
        hours.iter().enumerate().max_by_key(|(_, n)| **n).map(|(h, _)| h as u32)
    };

    // The busiest repositories by name. Unless the owner opts in, private ones
    // never appear here: they only count towards `private_total`.
    let hide_private = !opts.show_private;
    let mut ranked: Vec<&RepoActivity> = raw.repos.iter().filter(|r| r.commits > 0).collect();
    ranked.sort_by(|a, b| b.commits.cmp(&a.commits).then_with(|| a.name.cmp(&b.name)));
    let top_repos = ranked
        .iter()
        .filter(|r| !(hide_private && r.is_private))
        .take(5)
        .map(|r| TopRepo {
            name: r.name.clone(),
            commits: r.commits,
            language: r.language.clone(),
            color: r.color.clone(),
            is_private: r.is_private,
        })
        .collect();
    let private_total = private_total(raw, hide_private);

    // Ranked by lines added: a commit that deletes a build folder is cleaning
    // up, not the year's biggest piece of work.
    let private_repos: Vec<&str> =
        raw.repos.iter().filter(|r| r.is_private).map(|r| r.name.as_str()).collect();
    let biggest_commit = raw
        .commits
        .iter()
        .filter(|c| c.additions > 0 && c.additions <= GENERATED_COMMIT_LINES)
        .max_by_key(|c| c.additions)
        .map(|c| {
            let is_private = private_repos.contains(&c.repo.as_str());
            let hide = is_private && hide_private;
            BigCommit {
                headline: if hide { "A commit in a private repository".into() } else { c.headline.clone() },
                lines: c.additions,
                repo: if hide { "private".into() } else { c.repo.clone() },
                is_private,
            }
        });

    let longest_streak = longest_streak(&calendar);
    let languages = languages(raw, opts.show_private);
    let words = top_words(raw, opts.show_private);

    let compare = compare(raw, total_contributions, active_days, longest_streak.days, opts.today);

    let avg_lines = if raw.commits.len() >= 30 {
        raw.commits.iter().map(|c| (c.additions + c.deletions) as f32).sum::<f32>() / raw.commits.len() as f32
    } else {
        0.0
    };
    let persona = persona(&PersonaInput {
        totals: &raw.totals,
        total: total_contributions,
        active_days,
        weekday: &weekday,
        hours: &hours,
        hour_samples,
        streak: longest_streak.days,
        languages: &languages,
        top_decile_share: top_decile_share(&calendar),
        avg_lines,
        repo_count: raw.repos.len(),
        growth_percent: compare.as_ref().and_then(|c| c.percent),
        previous_total: compare.as_ref().map(|c| c.total).unwrap_or(0),
    });

    Wrap {
        login: raw.login.clone(),
        name: raw.name.clone(),
        avatar_url: raw.avatar_url.clone(),
        year: raw.year,
        totals: raw.totals.clone(),
        total_contributions,
        active_days,
        longest_streak,
        busiest_day,
        busiest_month,
        busiest_weekday,
        monthly,
        weekday,
        weekday_names: WEEKDAYS,
        month_names: MONTHS,
        hours,
        hour_samples,
        peak_hour,
        top_repos,
        private_total,
        languages,
        words,
        biggest_commit,
        persona,
        compare,
        calendar,
    }
}

fn peak(values: &[u32], names: &[&str]) -> Option<Peak> {
    let (idx, max) = values.iter().enumerate().max_by_key(|(_, n)| **n)?;
    (*max > 0).then(|| Peak { label: names[idx].to_string(), count: *max })
}

/// Longest run of consecutive days with at least one contribution.
pub fn longest_streak(calendar: &[Day]) -> Streak {
    let mut best = Streak::default();
    let mut run_start: Option<NaiveDate> = None;
    let mut run_len = 0u32;
    let mut prev: Option<NaiveDate> = None;

    for d in calendar {
        if d.count == 0 {
            run_start = None;
            run_len = 0;
            prev = None;
            continue;
        }
        let continues = prev.is_some_and(|p| p + Duration::days(1) == d.date);
        if continues {
            run_len += 1;
        } else {
            run_start = Some(d.date);
            run_len = 1;
        }
        if run_len > best.days {
            best = Streak { days: run_len, start: run_start, end: Some(d.date) };
        }
        prev = Some(d.date);
    }
    best
}

/// Private repositories folded into one count, or None when names are shown
/// (they are then listed one by one) or there is no private work.
fn private_total(raw: &RawData, hide_private: bool) -> Option<PrivateTotal> {
    if !hide_private {
        return None;
    }
    let private: Vec<&RepoActivity> = raw.repos.iter().filter(|r| r.is_private && r.commits > 0).collect();
    (!private.is_empty()).then(|| PrivateTotal {
        repos: private.len() as u32,
        commits: private.iter().map(|r| r.commits).sum(),
    })
}

/// Commits per language, using each repository's main language. Private
/// repositories stay out unless the owner opted in: a language's count could
/// otherwise match one private repository and give away what it is written in.
fn languages(raw: &RawData, show_private: bool) -> Vec<Language> {
    let mut by_lang: HashMap<String, (String, u32)> = HashMap::new();
    for r in raw.repos.iter().filter(|r| show_private || !r.is_private) {
        if let Some(lang) = &r.language {
            let entry = by_lang
                .entry(lang.clone())
                .or_insert_with(|| (r.color.clone().unwrap_or_else(|| "#8b949e".into()), 0));
            entry.1 += r.commits;
        }
    }
    let total: u32 = by_lang.values().map(|(_, n)| n).sum();
    let mut list: Vec<Language> = by_lang
        .into_iter()
        .map(|(name, (color, commits))| Language {
            name,
            color,
            commits,
            percent: if total == 0 { 0.0 } else { commits as f32 * 100.0 / total as f32 },
        })
        .collect();
    list.sort_by(|a, b| b.commits.cmp(&a.commits).then_with(|| a.name.cmp(&b.name)));
    list.truncate(6);
    list
}

fn top_words(raw: &RawData, show_private: bool) -> Vec<Word> {
    let mut counts: HashMap<String, u32> = HashMap::new();
    // Words from private repositories stay out unless the owner opted in.
    let private_repos: Vec<&str> = raw.repos.iter().filter(|r| r.is_private).map(|r| r.name.as_str()).collect();
    for c in raw.commits.iter().filter(|c| show_private || !private_repos.contains(&c.repo.as_str())) {
        for w in c.headline.split(|ch: char| !ch.is_alphanumeric()) {
            let w = w.to_lowercase();
            if w.len() >= 3 && !STOP_WORDS.contains(&w.as_str()) && !w.chars().all(|ch| ch.is_numeric()) {
                *counts.entry(w).or_default() += 1;
            }
        }
    }
    let mut list: Vec<Word> = counts.into_iter().map(|(word, count)| Word { word, count }).collect();
    list.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.word.cmp(&b.word)));
    list.truncate(12);
    list
}

fn compare(raw: &RawData, total: u32, active_days: u32, streak: u32, today: NaiveDate) -> Option<Comparison> {
    let prev = raw.previous.as_ref()?;
    let prev_total: u32 = prev.calendar.iter().map(|d| d.count).sum();
    if prev_total == 0 {
        return None;
    }
    let mut days = prev.calendar.clone();
    days.sort_by_key(|d| d.date);
    let prev_active = days.iter().filter(|d| d.count > 0).count() as u32;
    let prev_streak = longest_streak(&days).days;

    let year_end = NaiveDate::from_ymd_opt(raw.year, 12, 31)?;
    Some(Comparison {
        year: prev.year,
        total: prev_total,
        delta: total as i64 - prev_total as i64,
        percent: Some((total as f32 - prev_total as f32) * 100.0 / prev_total as f32),
        commits: prev.totals.commits,
        commits_delta: raw.totals.commits as i64 - prev.totals.commits as i64,
        active_days: prev_active,
        active_days_delta: active_days as i64 - prev_active as i64,
        streak: prev_streak,
        streak_delta: streak as i64 - prev_streak as i64,
        this_year_partial: today.year() == raw.year && today < year_end,
    })
}

/// Share of all contributions that landed on the busiest tenth of active days.
/// A steady worker sits near 0.2, someone who works in bursts goes above 0.4.
fn top_decile_share(calendar: &[Day]) -> f32 {
    let mut counts: Vec<u32> = calendar.iter().map(|d| d.count).filter(|c| *c > 0).collect();
    let total: u32 = counts.iter().sum();
    if total == 0 {
        return 0.0;
    }
    counts.sort_unstable_by(|a, b| b.cmp(a));
    let take = (counts.len() as f32 * 0.1).ceil() as usize;
    counts.iter().take(take).sum::<u32>() as f32 / total as f32
}

pub struct PersonaInput<'a> {
    pub totals: &'a Totals,
    pub total: u32,
    pub active_days: u32,
    pub weekday: &'a [u32; 7],
    pub hours: &'a [u32; 24],
    pub hour_samples: u32,
    pub streak: u32,
    pub languages: &'a [Language],
    pub top_decile_share: f32,
    pub avg_lines: f32,
    pub repo_count: usize,
    pub growth_percent: Option<f32>,
    pub previous_total: u32,
}

/// The first rule that matches wins, so the order below is the priority.
fn persona(p: &PersonaInput) -> Persona {
    let share = |range: &[usize]| -> f32 {
        if p.hour_samples == 0 {
            0.0
        } else {
            range.iter().map(|h| p.hours[*h]).sum::<u32>() as f32 / p.hour_samples as f32
        }
    };
    let night = share(&[22, 23, 0, 1, 2, 3, 4]);
    let early = share(&[5, 6, 7, 8]);
    let lunch = share(&[11, 12, 13]);
    let weekend = if p.total == 0 { 0.0 } else { (p.weekday[5] + p.weekday[6]) as f32 / p.total as f32 };
    let top_language = p.languages.first().map(|l| l.percent).unwrap_or(0.0);
    let talk = p.totals.pull_requests + p.totals.reviews + p.totals.issues;

    let (title, blurb): (&str, String) = if p.total == 0 {
        ("The Quiet Observer", "No contributions yet this year. The page is blank and the year is long.".into())
    } else if p.growth_percent.is_some_and(|g| g >= 60.0) && p.previous_total >= 20 {
        ("The Comeback Kid", "You came back far stronger than last year. Look at that climb.".into())
    } else if night > 0.35 {
        ("The Night Owl", "Your best commits land after dark. The rest of the world is asleep and your editor is wide awake.".into())
    } else if early > 0.30 {
        ("The Early Bird", "You ship before most people have finished their first coffee.".into())
    } else if lunch > 0.35 {
        ("The Lunch Break Coder", "Your best work happens around midday, somewhere between meetings and lunch.".into())
    } else if weekend > 0.35 {
        ("The Weekend Warrior", "Weekdays are for work, weekends are for the projects you actually chose.".into())
    } else if p.streak >= 30 {
        ("The Streak Machine", "You showed up day after day. Consistency is your superpower.".into())
    } else if p.active_days >= 250 {
        ("The Marathoner", format!("You showed up on {} days this year. That is stamina.", p.active_days))
    } else if p.top_decile_share > 0.40 {
        ("The Sprinter", "You work in bursts, and when you burst, it counts.".into())
    } else if p.totals.reviews as f32 > p.totals.commits as f32 * 0.3 {
        ("The Code Reviewer", "You read other people's code as much as you write your own, and the team is better for it.".into())
    } else if talk as f32 > p.totals.commits as f32 * 0.5 {
        ("The Collaborator", "Your work happens in conversation: pull requests, reviews and issues.".into())
    } else if p.avg_lines >= 200.0 {
        ("The Architect", "Fewer commits, bigger moves. You change the shape of things.".into())
    } else if p.repo_count >= 10 {
        ("The Tinkerer", format!("You touched {} different repositories this year. Curiosity wins.", p.repo_count))
    } else if top_language >= 80.0 {
        ("The Specialist", "One language, mastered a little more every month.".into())
    } else if p.languages.len() >= 4 {
        ("The Polyglot", "You moved between several languages this year and never got stuck in one.".into())
    } else {
        ("The Steady Builder", "Quietly, steadily, you kept building. That is how big things get made.".into())
    };
    Persona { title: title.into(), blurb }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(s: &str, count: u32) -> Day {
        Day { date: s.parse().unwrap(), count }
    }

    fn lang(name: &str, percent: f32) -> Language {
        Language { name: name.into(), color: "#000".into(), commits: 10, percent }
    }

    /// A neutral input; each test changes the one thing it cares about.
    fn base<'a>(t: &'a Totals, w: &'a [u32; 7], h: &'a [u32; 24], l: &'a [Language]) -> PersonaInput<'a> {
        PersonaInput {
            totals: t, total: 100, active_days: 80, weekday: w, hours: h, hour_samples: 0, streak: 3,
            languages: l, top_decile_share: 0.2, avg_lines: 20.0, repo_count: 3,
            growth_percent: None, previous_total: 0,
        }
    }

    fn totals(commits: u32, prs: u32, issues: u32, reviews: u32) -> Totals {
        Totals { commits, pull_requests: prs, issues, reviews, repos_created: 0, restricted: 0 }
    }

    #[test]
    fn streak_finds_longest_run() {
        let cal = vec![
            day("2026-01-01", 2), day("2026-01-02", 1), day("2026-01-03", 0),
            day("2026-01-04", 1), day("2026-01-05", 3), day("2026-01-06", 1),
        ];
        let s = longest_streak(&cal);
        assert_eq!(s.days, 3);
        assert_eq!(s.start, Some("2026-01-04".parse().unwrap()));
        assert_eq!(s.end, Some("2026-01-06".parse().unwrap()));
    }

    #[test]
    fn streak_breaks_on_missing_day() {
        let cal = vec![day("2026-03-01", 1), day("2026-03-03", 1)];
        assert_eq!(longest_streak(&cal).days, 1);
    }

    #[test]
    fn empty_year_is_quiet_observer() {
        let (t, w, h) = (Totals::default(), [0; 7], [0; 24]);
        let mut i = base(&t, &w, &h, &[]);
        i.total = 0;
        assert_eq!(persona(&i).title, "The Quiet Observer");
    }

    #[test]
    fn late_commits_make_a_night_owl() {
        let (t, w) = (Totals::default(), [10; 7]);
        let mut h = [0u32; 24];
        h[23] = 6; h[1] = 3; h[14] = 1;
        let mut i = base(&t, &w, &h, &[]);
        i.hour_samples = 10;
        assert_eq!(persona(&i).title, "The Night Owl");
    }

    #[test]
    fn midday_commits_make_a_lunch_break_coder() {
        let (t, w) = (Totals::default(), [10; 7]);
        let mut h = [0u32; 24];
        h[12] = 8; h[15] = 2;
        let mut i = base(&t, &w, &h, &[]);
        i.hour_samples = 10;
        assert_eq!(persona(&i).title, "The Lunch Break Coder");
    }

    #[test]
    fn big_growth_makes_a_comeback_kid() {
        let (t, w, h) = (totals(50, 0, 0, 0), [10; 7], [0; 24]);
        let mut i = base(&t, &w, &h, &[]);
        i.growth_percent = Some(120.0);
        i.previous_total = 40;
        assert_eq!(persona(&i).title, "The Comeback Kid");
        // Growth from almost nothing does not count.
        i.previous_total = 5;
        assert_ne!(persona(&i).title, "The Comeback Kid");
    }

    #[test]
    fn showing_up_most_days_is_a_marathoner() {
        let (t, w, h) = (totals(50, 0, 0, 0), [10; 7], [0; 24]);
        let mut i = base(&t, &w, &h, &[]);
        i.active_days = 280;
        assert_eq!(persona(&i).title, "The Marathoner");
    }

    #[test]
    fn bursty_work_is_a_sprinter() {
        let (t, w, h) = (totals(50, 0, 0, 0), [10; 7], [0; 24]);
        let mut i = base(&t, &w, &h, &[]);
        i.top_decile_share = 0.55;
        assert_eq!(persona(&i).title, "The Sprinter");
    }

    #[test]
    fn lots_of_prs_and_issues_is_a_collaborator() {
        let (t, w, h) = (totals(40, 20, 10, 5), [10; 7], [0; 24]);
        let i = base(&t, &w, &h, &[]);
        assert_eq!(persona(&i).title, "The Collaborator");
    }

    #[test]
    fn huge_commits_make_an_architect() {
        let (t, w, h) = (totals(50, 0, 0, 0), [10; 7], [0; 24]);
        let mut i = base(&t, &w, &h, &[]);
        i.avg_lines = 340.0;
        assert_eq!(persona(&i).title, "The Architect");
    }

    #[test]
    fn many_repos_is_a_tinkerer() {
        let (t, w, h) = (totals(50, 0, 0, 0), [10; 7], [0; 24]);
        let mut i = base(&t, &w, &h, &[]);
        i.repo_count = 14;
        assert_eq!(persona(&i).title, "The Tinkerer");
    }

    #[test]
    fn one_dominant_language_is_a_specialist() {
        let (t, w, h) = (totals(50, 0, 0, 0), [10; 7], [0; 24]);
        let l = [lang("Rust", 91.0), lang("HTML", 9.0)];
        let i = base(&t, &w, &h, &l);
        assert_eq!(persona(&i).title, "The Specialist");
    }

    #[test]
    fn four_languages_is_a_polyglot() {
        let (t, w, h) = (totals(50, 0, 0, 0), [10; 7], [0; 24]);
        let l = [lang("A", 30.0), lang("B", 30.0), lang("C", 20.0), lang("D", 20.0)];
        let i = base(&t, &w, &h, &l);
        assert_eq!(persona(&i).title, "The Polyglot");
    }

    #[test]
    fn decile_share_tells_bursts_from_steady_work() {
        let steady: Vec<Day> = (1..=20).map(|d| day(&format!("2026-01-{d:02}"), 3)).collect();
        assert!(top_decile_share(&steady) < 0.2);
        let mut bursty: Vec<Day> = (1..=19).map(|d| day(&format!("2026-01-{d:02}"), 1)).collect();
        bursty.push(day("2026-01-20", 40));
        assert!(top_decile_share(&bursty) > 0.6);
    }

    fn raw_with_previous(prev_counts: &[u32], year_now: i32) -> RawData {
        let mk = |year: i32, counts: &[u32]| RawData {
            login: "x".into(), name: None, avatar_url: String::new(), year,
            totals: Totals::default(),
            calendar: counts.iter().enumerate().map(|(i, c)| day(&format!("{year}-03-{:02}", i + 1), *c)).collect(),
            repos: vec![], commits: vec![], previous: None,
        };
        let mut now = mk(year_now, &[1]);
        now.previous = Some(Box::new(mk(year_now - 1, prev_counts)));
        now
    }

    #[test]
    fn comparison_reports_growth_and_partial_year() {
        let raw = raw_with_previous(&[2, 2, 0, 1], 2026);
        let mid_year: NaiveDate = "2026-06-01".parse().unwrap();
        let c = compare(&raw, 10, 3, 2, mid_year).unwrap();
        assert_eq!((c.year, c.total, c.delta), (2025, 5, 5));
        assert_eq!(c.percent.map(|p| p.round() as i32), Some(100));
        assert_eq!((c.active_days, c.streak), (3, 2));
        assert!(c.this_year_partial);
        let next_year: NaiveDate = "2027-01-02".parse().unwrap();
        assert!(!compare(&raw, 10, 3, 2, next_year).unwrap().this_year_partial);
    }

    #[test]
    fn no_comparison_when_last_year_was_empty() {
        let raw = raw_with_previous(&[0, 0], 2026);
        assert!(compare(&raw, 10, 3, 2, "2026-06-01".parse().unwrap()).is_none());
    }
}

#[cfg(test)]
mod private_word_tests {
    use super::*;
    use crate::model::{CommitSample, RepoActivity};

    #[test]
    fn private_commit_words_stay_out_unless_opted_in() {
        let mut raw = crate::demo::demo("t", 2026);
        raw.repos.push(RepoActivity { name: "me/secret".into(), is_private: true, language: None, color: None, commits: 1 });
        for _ in 0..40 {
            raw.commits.push(CommitSample { at: chrono::Utc::now(), headline: "zebracorp invoice".into(), additions: 1, deletions: 0, repo: "me/secret".into() });
        }
        assert!(!top_words(&raw, false).iter().any(|w| w.word == "zebracorp"));
        assert!(top_words(&raw, true).iter().any(|w| w.word == "zebracorp"));
    }

    fn opts(show_private: bool) -> Options {
        Options { utc_offset_hours: 0, show_private, today: "2026-12-15".parse().unwrap() }
    }

    /// Demo data with only public repositories, plus the private ones given.
    fn raw_with_private(private: &[(&str, &str, u32)]) -> RawData {
        let mut raw = crate::demo::demo("t", 2026);
        raw.repos.retain(|r| !r.is_private);
        for (name, lang, commits) in private {
            raw.repos.push(RepoActivity {
                name: (*name).into(),
                is_private: true,
                language: Some((*lang).into()),
                color: Some("#dea584".into()),
                commits: *commits,
            });
        }
        raw
    }

    #[test]
    fn private_repos_become_one_total_and_never_a_name() {
        let raw = raw_with_private(&[("me/secret", "Rust", 9999), ("me/other", "Go", 1)]);
        let wrap = compute(&raw, &opts(false));
        assert!(wrap.top_repos.iter().all(|r| !r.is_private && r.name != "me/secret" && r.name != "me/other"));
        assert!(!wrap.top_repos.is_empty());
        assert_eq!(wrap.private_total, Some(PrivateTotal { repos: 2, commits: 10_000 }));
        // Nothing in the published data may carry a private name or language.
        let json = serde_json::to_string(&wrap).unwrap();
        assert!(!json.contains("me/secret") && !json.contains("me/other"));
        assert!(!json.contains("\"Rust\"") && !json.contains("\"Go\""));
    }

    #[test]
    fn opting_in_lists_private_repos_by_name() {
        let raw = raw_with_private(&[("me/secret", "Rust", 9999)]);
        let wrap = compute(&raw, &opts(true));
        assert_eq!(wrap.top_repos[0].name, "me/secret");
        assert_eq!(wrap.top_repos[0].language.as_deref(), Some("Rust"));
        assert_eq!(wrap.private_total, None);
        assert_eq!(wrap.languages[0].name, "Rust");
    }

    #[test]
    fn no_private_total_without_private_work() {
        let raw = raw_with_private(&[]);
        assert_eq!(compute(&raw, &opts(false)).private_total, None);
    }

    #[test]
    fn top_repos_are_the_busiest_public_ones_in_order() {
        let raw = raw_with_private(&[("me/secret", "Rust", 9999)]);
        let top = compute(&raw, &opts(false)).top_repos;
        assert!(top.len() <= 5);
        assert!(top.windows(2).all(|p| p[0].commits >= p[1].commits));
    }

    #[test]
    fn biggest_commit_counts_lines_added_and_skips_generated_files() {
        let mut raw = raw_with_private(&[]);
        let repo = raw.repos[0].name.clone();
        let at = chrono::Utc::now();
        raw.commits.push(CommitSample { at, headline: "Remove dist files".into(), additions: 3, deletions: 248_575, repo: repo.clone() });
        raw.commits.push(CommitSample { at, headline: "Add vendored build".into(), additions: 90_000, deletions: 0, repo: repo.clone() });
        raw.commits.push(CommitSample { at, headline: "Build the parser".into(), additions: 4_200, deletions: 10, repo });
        let big = compute(&raw, &opts(false)).biggest_commit.unwrap();
        assert_eq!(big.headline, "Build the parser");
        assert_eq!(big.lines, 4_200);
    }
}
