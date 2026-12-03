# GitHub Wrapped

A "Spotify Wrapped" style story for your GitHub year, written in Rust.

The program reads your activity from the GitHub GraphQL API, works out the
statistics, and writes a static website you can open in a browser or host
anywhere (Vercel, GitHub Pages and so on).

## What it shows

- Total contributions and the mix (commits, pull requests, issues, reviews)
- A heatmap of the whole year
- Longest streak, busiest day, busiest month, busiest weekday
- Month by month and weekday charts
- Time of day you commit most (in your own timezone)
- Top repositories and top languages (counted by commits)
- Most used words in commit messages and your biggest commit
- A persona (Night Owl, Early Bird, Weekend Warrior, Streak Machine and more)
- A downloadable share card (`share.svg`)

Private repository names are hidden by default. Use `--show-private` to show them.

## Try it without a token

```bash
cargo run -- --demo --out dist
```

Then open `dist/index.html`.

## Build your own wrap

1. Create a personal access token at https://github.com/settings/tokens
   (a classic token with the `read:user` and `repo` scopes lets private
   activity count, `read:user` alone gives public activity only).
2. Run it:

```bash
export GITHUB_WRAPPED_TOKEN=ghp_your_token_here
cargo run --release -- --user Sphellep04 --year 2026 --utc-offset 2 --out dist
```

`--utc-offset 2` makes the time of day stats match Windhoek time.

Useful extras:

| Flag | What it does |
|---|---|
| `--save-raw raw.json` | Saves what GitHub returned so you can rebuild later |
| `--from-raw raw.json` | Rebuilds from a saved file with no network calls |
| `--show-private` | Shows private repository names |
| `--demo` | Uses made-up data |

Never commit your token. `raw.json` and `dist/` are ignored by git.

## How it works

```
GitHub GraphQL  ->  github.rs  ->  RawData  ->  stats.rs  ->  Wrap  ->  render.rs  ->  dist/
                    (fetch)        (model.rs)   (numbers)              (HTML + SVG)
```

- `src/github.rs`: GraphQL queries for the year summary and commit times
- `src/stats.rs`: streaks, peaks, languages, words, persona (with unit tests)
- `src/render.rs`: writes `index.html`, `wrap.json` and `share.svg`
- `web/template.html`: the story page (plain HTML, CSS and a little JavaScript)
- `src/demo.rs`: fixed made-up data for design work and tests

## Design

Riso print look: flat spot colours (pink, cobalt, yellow, green, orange, ink),
overprinted shapes, a little paper grain and one dot-based visual language
throughout. Every chart is custom: an area-proportional treemap, a wall calendar
of dots, a bead chain for the streak, a 24-hour radial clock, overlapping bubbles
for weekdays and a word poster. Motion respects `prefers-reduced-motion`.

Fonts are bundled so the site looks the same everywhere and works offline:
Bricolage Grotesque and IBM Plex Mono, both under the SIL Open Font License 1.1.

## Known limits

- Commit times come from the 15 busiest repositories, default branch only.
- Language is the repository's main language, weighted by commit count.
- GitHub only lets one query cover a year, which suits a yearly wrap.

## Ideas for later

- Turn `share.svg` into a PNG so it posts well on social media
- Small web service (axum) so anyone can sign in with GitHub and get a wrap
- Cache results per user to stay inside GitHub rate limits
- More personas and a "compare with last year" slide
