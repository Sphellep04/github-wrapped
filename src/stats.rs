//! Turns `RawData` into the numbers and labels the story page shows.

use std::collections::HashMap;

use chrono::{Datelike, Duration, NaiveDate, Timelike};
use serde::Serialize;

use crate::model::{Day, RawData, Totals};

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
    pub languages: Vec<Language>,
    pub words: Vec<Word>,
    pub biggest_commit: Option<BigCommit>,
    pub persona: Persona,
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

    let top_repos = raw
        .repos
        .iter()
        .take(5)
        .map(|r| TopRepo {
            name: if r.is_private && !opts.show_private {
                "A private repository".to_string()
            } else {
                r.name.clone()
            },
            commits: r.commits,
            language: r.language.clone(),
            color: r.color.clone(),
            is_private: r.is_private,
        })
        .collect();

    let private_repos: Vec<&str> =
        raw.repos.iter().filter(|r| r.is_private).map(|r| r.name.as_str()).collect();
    let biggest_commit = raw
        .commits
        .iter()
        .max_by_key(|c| c.additions + c.deletions)
        .filter(|c| c.additions + c.deletions > 0)
        .map(|c| {
            let is_private = private_repos.contains(&c.repo.as_str());
            let hide = is_private && !opts.show_private;
            BigCommit {
                headline: if hide { "A commit in a private repository".into() } else { c.headline.clone() },
                lines: c.additions + c.deletions,
                repo: if hide { "private".into() } else { c.repo.clone() },
                is_private,
            }
        });

    let longest_streak = longest_streak(&calendar);
    let languages = languages(raw);
    let words = top_words(raw);

    let persona = persona(
        &raw.totals,
        total_contributions,
        &weekday,
        &hours,
        hour_samples,
        longest_streak.days,
        &languages,
    );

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
        languages,
        words,
        biggest_commit,
        persona,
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

fn languages(raw: &RawData) -> Vec<Language> {
    let mut by_lang: HashMap<String, (String, u32)> = HashMap::new();
    for r in &raw.repos {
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

fn top_words(raw: &RawData) -> Vec<Word> {
    let mut counts: HashMap<String, u32> = HashMap::new();
    for c in &raw.commits {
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

fn persona(
    totals: &Totals,
    total: u32,
    weekday: &[u32; 7],
    hours: &[u32; 24],
    hour_samples: u32,
    streak: u32,
    languages: &[Language],
) -> Persona {
    let share = |range: &[usize]| -> f32 {
        if hour_samples == 0 {
            0.0
        } else {
            range.iter().map(|h| hours[*h]).sum::<u32>() as f32 / hour_samples as f32
        }
    };
    let night = share(&[22, 23, 0, 1, 2, 3, 4]);
    let early = share(&[5, 6, 7, 8]);
    let weekend = if total == 0 {
        0.0
    } else {
        (weekday[5] + weekday[6]) as f32 / total as f32
    };

    let (title, blurb) = if total == 0 {
        ("The Quiet Observer", "No contributions yet this year. The page is blank and the year is long.")
    } else if night > 0.35 {
        ("The Night Owl", "Your best commits land after dark. The rest of the world is asleep and your editor is wide awake.")
    } else if early > 0.30 {
        ("The Early Bird", "You ship before most people have finished their first coffee.")
    } else if weekend > 0.35 {
        ("The Weekend Warrior", "Weekdays are for work, weekends are for the projects you actually chose.")
    } else if streak >= 30 {
        ("The Streak Machine", "You showed up day after day. Consistency is your superpower.")
    } else if totals.reviews as f32 > totals.commits as f32 * 0.3 {
        ("The Code Reviewer", "You read other people's code as much as you write your own, and the team is better for it.")
    } else if languages.len() >= 4 {
        ("The Polyglot", "You moved between several languages this year and never got stuck in one.")
    } else {
        ("The Steady Builder", "Quietly, steadily, you kept building. That is how big things get made.")
    };
    Persona { title: title.into(), blurb: blurb.into() }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(s: &str, count: u32) -> Day {
        Day { date: s.parse().unwrap(), count }
    }

    #[test]
    fn streak_finds_longest_run() {
        let cal = vec![
            day("2026-01-01", 2),
            day("2026-01-02", 1),
            day("2026-01-03", 0),
            day("2026-01-04", 1),
            day("2026-01-05", 3),
            day("2026-01-06", 1),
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
        let p = persona(&Totals::default(), 0, &[0; 7], &[0; 24], 0, 0, &[]);
        assert_eq!(p.title, "The Quiet Observer");
    }

    #[test]
    fn late_commits_make_a_night_owl() {
        let mut hours = [0u32; 24];
        hours[23] = 6;
        hours[1] = 3;
        hours[14] = 1;
        let p = persona(&Totals::default(), 50, &[10; 7], &hours, 10, 3, &[]);
        assert_eq!(p.title, "The Night Owl");
    }
}
