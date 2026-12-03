//! Talks to the GitHub GraphQL API and turns the answers into `RawData`.

use anyhow::{Context, Result, bail};
use chrono::{DateTime, NaiveDate, Utc};
use reqwest::blocking::Client;
use serde_json::{Value, json};

use crate::model::{CommitSample, Day, RawData, RepoActivity, Totals};

const ENDPOINT: &str = "https://api.github.com/graphql";

/// How many of the busiest repositories we read commit timestamps from.
const HISTORY_REPOS: usize = 15;
/// Safety cap on commits read per repository (100 per page).
const HISTORY_PAGES: usize = 10;

const SUMMARY_QUERY: &str = r#"
query($login: String!, $from: DateTime!, $to: DateTime!) {
  user(login: $login) {
    id
    login
    name
    avatarUrl
    contributionsCollection(from: $from, to: $to) {
      totalCommitContributions
      totalIssueContributions
      totalPullRequestContributions
      totalPullRequestReviewContributions
      totalRepositoryContributions
      restrictedContributionsCount
      contributionCalendar {
        weeks { contributionDays { date contributionCount } }
      }
      commitContributionsByRepository(maxRepositories: 100) {
        repository {
          nameWithOwner
          isPrivate
          primaryLanguage { name color }
        }
        contributions { totalCount }
      }
    }
  }
}"#;

const HISTORY_QUERY: &str = r#"
query($owner: String!, $name: String!, $uid: ID!, $from: GitTimestamp!, $to: GitTimestamp!, $after: String) {
  repository(owner: $owner, name: $name) {
    defaultBranchRef {
      target {
        ... on Commit {
          history(first: 100, since: $from, until: $to, author: { id: $uid }, after: $after) {
            pageInfo { hasNextPage endCursor }
            nodes { committedDate messageHeadline additions deletions }
          }
        }
      }
    }
  }
}"#;

fn graphql(client: &Client, token: &str, query: &str, variables: Value) -> Result<Value> {
    let response = client
        .post(ENDPOINT)
        .bearer_auth(token)
        .header("User-Agent", "github-wrapped")
        .json(&json!({ "query": query, "variables": variables }))
        .send()
        .context("could not reach api.github.com")?;

    let status = response.status();
    let body: Value = response.json().context("GitHub sent back something that was not JSON")?;

    if !status.is_success() {
        let message = body["message"].as_str().unwrap_or("no message");
        bail!("GitHub answered {status}: {message}");
    }
    if let Some(errors) = body.get("errors") {
        bail!("GitHub reported errors: {errors}");
    }
    Ok(body["data"].clone())
}

pub fn fetch(login: &str, year: i32, token: &str) -> Result<RawData> {
    let client = Client::new();
    let from = format!("{year}-01-01T00:00:00Z");
    let to = format!("{year}-12-31T23:59:59Z");

    let data = graphql(
        &client,
        token,
        SUMMARY_QUERY,
        json!({ "login": login, "from": from, "to": to }),
    )?;

    let user = &data["user"];
    if user.is_null() {
        bail!("no GitHub user called '{login}'");
    }
    let uid = user["id"].as_str().context("missing user id")?.to_string();
    let cc = &user["contributionsCollection"];

    let count = |key: &str| cc[key].as_u64().unwrap_or(0) as u32;
    let totals = Totals {
        commits: count("totalCommitContributions"),
        pull_requests: count("totalPullRequestContributions"),
        issues: count("totalIssueContributions"),
        reviews: count("totalPullRequestReviewContributions"),
        repos_created: count("totalRepositoryContributions"),
        restricted: count("restrictedContributionsCount"),
    };

    let mut calendar = Vec::new();
    for week in cc["contributionCalendar"]["weeks"].as_array().into_iter().flatten() {
        for day in week["contributionDays"].as_array().into_iter().flatten() {
            let date: NaiveDate = day["date"].as_str().unwrap_or_default().parse()?;
            calendar.push(Day {
                date,
                count: day["contributionCount"].as_u64().unwrap_or(0) as u32,
            });
        }
    }
    // The first and last week can spill into the neighbouring years.
    calendar.retain(|d| chrono::Datelike::year(&d.date) == year);

    let mut repos: Vec<RepoActivity> = cc["commitContributionsByRepository"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|r| RepoActivity {
            name: r["repository"]["nameWithOwner"].as_str().unwrap_or("unknown").to_string(),
            is_private: r["repository"]["isPrivate"].as_bool().unwrap_or(false),
            language: r["repository"]["primaryLanguage"]["name"].as_str().map(String::from),
            color: r["repository"]["primaryLanguage"]["color"].as_str().map(String::from),
            commits: r["contributions"]["totalCount"].as_u64().unwrap_or(0) as u32,
        })
        .collect();
    repos.sort_by(|a, b| b.commits.cmp(&a.commits));

    let mut commits = Vec::new();
    for repo in repos.iter().take(HISTORY_REPOS) {
        match fetch_history(&client, token, &repo.name, &uid, &from, &to) {
            Ok(mut found) => commits.append(&mut found),
            // A repo we can no longer read should not sink the whole wrap.
            Err(err) => eprintln!("skipping history of {}: {err:#}", repo.name),
        }
    }

    Ok(RawData {
        login: user["login"].as_str().unwrap_or(login).to_string(),
        name: user["name"].as_str().map(String::from),
        avatar_url: user["avatarUrl"].as_str().unwrap_or_default().to_string(),
        year,
        totals,
        calendar,
        repos,
        commits,
    })
}

fn fetch_history(
    client: &Client,
    token: &str,
    full_name: &str,
    uid: &str,
    from: &str,
    to: &str,
) -> Result<Vec<CommitSample>> {
    let (owner, name) = full_name.split_once('/').context("repo name without an owner")?;
    let mut out = Vec::new();
    let mut after: Option<String> = None;

    for _ in 0..HISTORY_PAGES {
        let data = graphql(
            client,
            token,
            HISTORY_QUERY,
            json!({ "owner": owner, "name": name, "uid": uid, "from": from, "to": to, "after": after }),
        )?;
        let history = &data["repository"]["defaultBranchRef"]["target"]["history"];
        for node in history["nodes"].as_array().into_iter().flatten() {
            let at: DateTime<Utc> = node["committedDate"].as_str().unwrap_or_default().parse()?;
            out.push(CommitSample {
                at,
                headline: node["messageHeadline"].as_str().unwrap_or_default().to_string(),
                additions: node["additions"].as_u64().unwrap_or(0) as u32,
                deletions: node["deletions"].as_u64().unwrap_or(0) as u32,
                repo: full_name.to_string(),
            });
        }
        if history["pageInfo"]["hasNextPage"].as_bool() == Some(true) {
            after = history["pageInfo"]["endCursor"].as_str().map(String::from);
        } else {
            break;
        }
    }
    Ok(out)
}
