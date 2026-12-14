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

## Getting started (your checklist)

This is the path for building your own wrap. Everything about sharing it with other people is in "Later" at the end of this section, and you can ignore it for now.

### 1. Once only: install the tools

- Rust (https://rustup.rs). Check with `rustc --version`.
- Git, and a clone of this repository:

```bash
git clone https://github.com/Sphellep04/github-wrapped.git
cd github-wrapped
```

Check the design first, no account needed: `cargo run --release -- --demo --out dist`, then open `dist/index.html`.

### 2. Make a GitHub token

1. Go to https://github.com/settings/tokens and choose **Generate new token (classic)**.
2. Name it `github-wrapped`, set a short expiry (30 days is plenty).
3. Tick `read:user`. Also tick `repo` if you want private repositories to count. Leave everything else off.
4. Copy the token (it starts with `ghp_`). GitHub shows it only once.

For private work to appear in the contribution graph, also turn on **Include private contributions on my profile** in your GitHub profile settings.

### 3. Build your wrap

macOS or Linux:

```bash
export GITHUB_WRAPPED_TOKEN=ghp_your_token_here
cargo run --release -- --user Sphellep04 --year 2026 --utc-offset 2 --out dist
```

Windows PowerShell:

```powershell
$env:GITHUB_WRAPPED_TOKEN = "ghp_your_token_here"
cargo run --release -- --user Sphellep04 --year 2026 --utc-offset 2 --out dist
```

- `--utc-offset 2` makes the time of day charts match Windhoek time. Use your own offset for anyone else (for example `-5` for New York, `0` for London).
- It takes a minute or two, because it reads commit times from your 15 busiest repositories.
- Open `dist/index.html`. The folder also contains `share.png` (for social posts), `share.svg`, `wrap.json` and the `fonts` folder. Keep the folder together.

Useful extras:

| Flag | What it does |
|---|---|
| `--save-raw raw.json` | Saves what GitHub returned so you can rebuild later |
| `--from-raw raw.json` | Rebuilds from a saved file with no network calls |
| `--show-private` | Shows private repository names (they are hidden by default) |
| `--no-compare` | Skips the comparison with last year (saves a few API calls) |
| `--year 2025` | Builds another year |
| `--demo` | Uses made-up data |

Never commit your token. `raw.json`, `dist/` and `.env` are ignored by git. Delete the token on GitHub when you are done.

### 4. Keep it private, or put it online (optional)

For now you can simply open `dist/index.html` on your own computer and nothing leaves it. If you want a link, `dist` is a plain static site, so any static host works.

- **Vercel:** `npx vercel dist --prod`, or drag the `dist` folder into the Vercel dashboard.
- **GitHub Pages:** copy the contents of `dist` into a repository (or a `docs` folder), then turn on Pages in the repository settings. Or let GitHub build it for you, see below.

#### Build in the cloud with GitHub Actions (no Rust on your computer)

Useful when you cannot install Rust, or when your computer blocks newly built programs (for example a company laptop with Microsoft Defender attack surface reduction rules). The workflow in `.github/workflows/wrap.yml` builds the wrap on GitHub's servers and publishes it to GitHub Pages.

1. Make a token as in step 2.
2. In your fork of this repository, go to **Settings**, **Secrets and variables**, **Actions**, **New repository secret**. Name it `GH_WRAPPED_TOKEN` and paste the token as the value.
3. Go to **Settings**, **Pages**, and under **Source** choose **GitHub Actions**.
4. Go to the **Actions** tab, choose **Build and publish wrap**, then **Run workflow**. Leave the year empty for the current year, and set the UTC offset (2 for Windhoek).
5. After a few minutes the wrap is live at `https://<your-username>.github.io/github-wrapped/`.

The wrap is built for the owner of the repository. It only runs when you start it, so the token is not used on every push.

A GitHub Pages site is public. That is why this workflow never uses `--show-private`: private repositories count towards every total and chart, but their names, commit messages and words are always masked. Delete the token on GitHub (and the secret) when you no longer need it.

Anyone with the link can open it. Before sharing, check the busiest-commit receipt and the word poster, because they quote your commit messages. Private repository names and commit messages are masked unless you used `--show-private`.

### Later: sharing it with other people (not needed for now)

There are two ways, and the second is the one to use for more than a couple of friends.

**A. Friends run it themselves (no hosting).** Send them the repository link and these steps: install Rust, clone, make their own token (step 2), then run the command in step 3 with their own `--user` and `--utc-offset`. Their token never leaves their machine. Never ask anyone to send you their token.

**B. Host the web service (everyone signs in with GitHub).**

1. Create an OAuth app at https://github.com/settings/developers, **New OAuth App**:
   - Homepage URL: your public address, for example `https://wrapped.example.com`
   - Authorization callback URL: that address plus `/callback`, for example `https://wrapped.example.com/callback`
   - Copy the **Client ID**, then **Generate a new client secret** and copy it.
   - GitHub allows one callback URL per app, so make a second app for local testing with `http://localhost:8080/callback`.
2. Deploy the included `Dockerfile` to a host that runs containers and keeps a disk (Fly.io, Railway or Render). Vercel cannot run it. Example for Fly.io:

```bash
fly launch --no-deploy                 # say yes to using the Dockerfile
fly volumes create data --size 1       # the cache lives here
# in fly.toml add:  [mounts]  source = "data"  destination = "/data"
fly secrets set GITHUB_CLIENT_ID=xxxx GITHUB_CLIENT_SECRET=xxxx BASE_URL=https://your-app.fly.dev
fly deploy
```

3. Open your address, click **Sign in with GitHub**, and check you land on your own wrap. Then share the home page link; each person gets their own page at `/u/their-login/2026/`.
4. To run it on your own machine first:

```bash
export GITHUB_CLIENT_ID=xxxx GITHUB_CLIENT_SECRET=xxxx BASE_URL=http://localhost:8080
cargo run --release -- serve
```

Keep `GITHUB_CLIENT_SECRET` out of git. Every variable is listed in the Web service section below.

### Troubleshooting

| What you see | What to do |
|---|---|
| `no token given` | Set `GITHUB_WRAPPED_TOKEN` in the same terminal you run the command in |
| `GitHub answered 401` | The token is wrong, expired or was deleted. Make a new one |
| `GitHub answered 403` or rate limit | Wait an hour and retry. A saved `--save-raw` file avoids refetching |
| Private repos missing | The token needs the `repo` scope, and use `--show-private` to show their names |
| Time of day looks wrong | Check `--utc-offset` |
| Sign-in page says "off" | `GITHUB_CLIENT_ID` and `GITHUB_CLIENT_SECRET` are not set on the server |
| `redirect_uri` error from GitHub | `BASE_URL` plus `/callback` must match the OAuth app's callback URL exactly |
| Wrap is gone after a restart | Mount a persistent volume at `/data` (or set `CACHE_DIR`) |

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
