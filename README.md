# GitHub Wrapped

A "Spotify Wrapped" style story for your GitHub year, written in Rust.

The program reads your activity from the GitHub GraphQL API, works out the
statistics, and writes a static website you can open in a browser or host
anywhere (Vercel, GitHub Pages and so on).

## What it shows

- Total contributions and the mix (commits, pull requests, issues, reviews)
- A year-on-year comparison (this year against the last)
- A contribution graph that fills up square by square, with a running counter
- A heatmap of the whole year
- Longest streak, busiest day, busiest month, busiest weekday
- Month by month and weekday charts
- Time of day you commit most (in your own timezone)
- Top repositories and top languages (counted by commits)
- Most used words in commit messages and your biggest commit
- A persona out of 16 (Night Owl, Early Bird, Comeback Kid, Marathoner, Sprinter, Architect and more)
- A downloadable share card as `share.png` (and `share.svg`)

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
- `src/render.rs`: writes `index.html`, `wrap.json`, `share.svg` and `share.png`
- `src/png.rs`: turns the share card into a PNG (resvg, bundled fonts)
- `src/server.rs`: the axum web service, OAuth and cache
- `web/template.html`: the story page (plain HTML, CSS and a little JavaScript)
- `src/demo.rs`: fixed made-up data for design work and tests

## Design

The wrap is a printed zine. Each "page" is a spread on a coloured print-shop table:
two paper sheets with crop marks, registration targets, a colour bar, folio numbers
and staples through the spine. Two centrefolds (your year filling up, and your
persona) run across both sheets, there is a cover with a barcode made from your
login, a receipt taped into the page, and a back cover with a tear-off stub.

Signature motion is the press pass: each spread lands on the table, an ink roller
passes over it, the colour plates drop in slightly out of register and settle, the
colour bar fills one ink at a time, the page gives a small thump, and hand-drawn
marker loops draw themselves around key numbers. Everything respects
`prefers-reduced-motion`.

Flat spot colours (pink, cobalt, yellow, green, orange, ink) overprint with
multiply. Every chart is custom: an area-proportional treemap, a wall calendar of
dots, a contribution graph that fills square by square, a bead chain for the streak,
a 24-hour radial clock, overlapping bubbles for weekdays and a word poster. The
share card and the landing page are built in the same zine style.

Fonts are bundled so the site looks the same everywhere and works offline:
Bricolage Grotesque and IBM Plex Mono, both under the SIL Open Font License 1.1.

## Web service

Anyone can sign in with GitHub and get their own wrap.

```bash
cargo run --release -- serve
```

| Variable | Meaning | Default |
| --- | --- | --- |
| `GITHUB_CLIENT_ID`, `GITHUB_CLIENT_SECRET` | From a GitHub OAuth app (Settings, Developer settings). Callback URL: `BASE_URL/callback` | none (sign-in switched off, demo still works) |
| `BASE_URL` | Public address, used for the OAuth callback and share previews | `http://localhost:PORT` |
| `PORT` | Port to listen on | `8080` |
| `CACHE_DIR` | Where fetched activity is kept | `cache` |
| `CACHE_TTL_HOURS` | How long before a repeat sign-in fetches again | `6` |

Pages: `/` (landing), `/demo/`, `/login` and `/login?private=1`, `/callback`,
`/u/{login}/{year}/` with `share.png` and `share.svg` beside it.

What it does with your data:

- The GitHub token is used for one fetch and is never stored or logged.
- Only fetched activity (counts, dates, commit messages) is cached, on disk, so repeat
  visits stay inside GitHub's rate limits. Wraps only exist for people who signed in.
- Private repository names, commit messages and words are always hidden on the page,
  even if you signed in with the private scope.
- A wrap lives at a public link; anyone with it can open it.
- The sign-in state is checked against a cookie (CSRF), and at most four wraps are
  built at once.

Deploy with the included `Dockerfile` (Fly.io, Railway, Render). Mount a volume at
`/data` to keep the cache across restarts. Vercel cannot run a long-lived Rust server.

### Testing without GitHub

`dev/mock_github.py` pretends to be GitHub (GraphQL and OAuth), so the whole flow can
be tried with no account:

```bash
python3 dev/mock_github.py &
GITHUB_GRAPHQL_URL=http://127.0.0.1:9100/graphql GITHUB_OAUTH_URL=http://127.0.0.1:9100 \
GITHUB_CLIENT_ID=mock-id GITHUB_CLIENT_SECRET=shh cargo run -- serve
```

Add `&login_as=alice` to the authorize URL to sign in as someone else.

## Known limits

- Commit times come from the 15 busiest repositories, default branch only.
- Language is the repository's main language, weighted by commit count.
- GitHub only lets one query cover a year, which suits a yearly wrap.

## Ideas for later

- Month-by-month playback of the graph with a scrubber
- Team wraps for an organisation
- Optional database cache (Postgres) when running more than one instance
