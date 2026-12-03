//! Talks to the GitHub GraphQL API and turns the answers into `RawData`.

use anyhow::{Context, Result, bail};
use chrono::{DateTime, NaiveDate, Utc};
use reqwest::blocking::Client;
use serde_json::{Value, json};

use crate::model::{CommitSample, Day, RawData, RepoActivity, Totals};

/// The GraphQL endpoint. Can be pointed at a mock server while developing.
fn endpoint() -> String {
    std::env::var("GITHUB_GRAPHQL_URL").unwrap_or_else(|_| "https://api.github.com/graphql".into())
}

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
        .post(endpoint())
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

/// Swap the one-time code GitHub sent back for an access token.
pub fn exchange_code(oauth_url: &str, client_id: &str, client_secret: &str, code: &str, redirect_uri: &str) -> Result<String> {
    let response = Client::new()
        .post(format!("{}/login/oauth/access_token", oauth_url.trim_end_matches('/')))
        .header("Accept", "application/json")
        .header("User-Agent", "github-wrapped")
        .json(&json!({ "client_id": client_id, "client_secret": client_secret, "code": code, "redirect_uri": redirect_uri }))
        .send()
        .context("could not reach GitHub to finish signing in")?;
    let body: Value = response.json().context("GitHub sent back something that was not JSON")?;
    if let Some(err) = body["error"].as_str() {
        bail!("GitHub did not accept the sign-in ({err})");
    }
    body["access_token"].as_str().map(String::from).context("GitHub did not return an access token")
}

const VIEWER_QUERY: &str = "query { viewer { login } }";

/// The login that owns this token.
pub fn viewer_login(token: &str) -> Result<String> {
    let client = Client::new();
    let data = graphql(&client, token, VIEWER_QUERY, json!({}))?;
    data["viewer"]["login"].as_str().map(String::from).context("GitHub did not say who this token belongs to")
}

/// Everything except the commit timestamps. Also returns the user's id, which
/// the commit history query needs.
fn summary(client: &Client, token: &str, login: &str, year: i32) -> Result<(RawData, String)> {
    let from = format!("{year}-01-01T00:00:00Z");
    let to = format!("{year}-12-31T23:59:59Z");

    let data = graphql(
        client,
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

    let raw = RawData {
        login: user["login"].as_str().unwrap_or(login).to_string(),
        name: user["name"].as_str().map(String::from),
        avatar_url: user["avatarUrl"].as_str().unwrap_or_default().to_string(),
        year,
        totals,
        calendar,
        repos,
        commits: Vec::new(),
        previous: None,
    };
    Ok((raw, uid))
}

/// Fetch a full wrap for `login`. With `compare` set, the year before is read
/// too (summary only) so the story can say how this year stacks up.
pub fn fetch(login: &str, year: i32, token: &str, compare: bool) -> Result<RawData> {
    let client = Client::new();
    let from = format!("{year}-01-01T00:00:00Z");
    let to = format!("{year}-12-31T23:59:59Z");

    let (mut raw, uid) = summary(&client, token, login, year)?;

    for repo in raw.repos.iter().take(HISTORY_REPOS) {
        match fetch_history(&client, token, &repo.name, &uid, &from, &to) {
            Ok(mut found) => raw.commits.append(&mut found),
            // A repo we can no longer read should not sink the whole wrap.
            Err(err) => eprintln!("skipping history of {}: {err:#}", repo.name),
        }
    }

    if compare {
        match summary(&client, token, login, year - 1) {
            Ok((prev, _)) => raw.previous = Some(Box::new(prev)),
            Err(err) => eprintln!("could not read {} for the comparison: {err:#}", year - 1),
        }
    }
    Ok(raw)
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
