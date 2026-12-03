//! Writes the finished wrap to disk: the story page, the raw stats and a share card.

use std::fs;
use std::path::Path;

use anyhow::{Context, Result};

use crate::stats::Wrap;

const TEMPLATE: &str = include_str!("../web/template.html");
const PLACEHOLDER: &str = "/*__WRAP__*/null";

pub fn write_all(wrap: &Wrap, out_dir: &Path) -> Result<()> {
    fs::create_dir_all(out_dir).with_context(|| format!("cannot create {}", out_dir.display()))?;

    let json = serde_json::to_string(wrap)?;
    fs::write(out_dir.join("wrap.json"), serde_json::to_string_pretty(wrap)?)?;

    // Commit messages come from the outside world, so make sure none of them
    // can close the script tag the data is embedded in.
    let safe_json = json.replace("</", "<\\/");
    let html = TEMPLATE.replacen(PLACEHOLDER, &safe_json, 1);
    fs::write(out_dir.join("index.html"), html)?;

    fs::write(out_dir.join("share.svg"), share_card(wrap))?;
    Ok(())
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// A 1080 x 1350 summary card, sized for social posts.
pub fn share_card(w: &Wrap) -> String {
    let top_lang = w.languages.first().map(|l| l.name.as_str()).unwrap_or("None yet");
    let streak = format!("{} days", w.longest_streak.days);
    let busiest = w
        .busiest_month
        .as_ref()
        .map(|p| p.label.clone())
        .unwrap_or_else(|| "None".into());

    let rows = [
        ("Commits", w.totals.commits.to_string()),
        ("Pull requests", w.totals.pull_requests.to_string()),
        ("Longest streak", streak),
        ("Top language", top_lang.to_string()),
        ("Busiest month", busiest),
    ];

    let mut row_svg = String::new();
    for (i, (label, value)) in rows.iter().enumerate() {
        let y = 760 + i as i32 * 96;
        row_svg.push_str(&format!(
            r##"<text x="90" y="{y}" class="label">{}</text><text x="990" y="{y}" class="value" text-anchor="end">{}</text><line x1="90" y1="{ly}" x2="990" y2="{ly}" stroke="#ffffff" stroke-opacity="0.12"/>"##,
            esc(label),
            esc(value),
            ly = y + 28,
        ));
    }

    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="1080" height="1350" viewBox="0 0 1080 1350">
<defs>
<linearGradient id="bg" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#0d1117"/><stop offset="0.55" stop-color="#1b1140"/><stop offset="1" stop-color="#0b3b2e"/></linearGradient>
<linearGradient id="big" x1="0" y1="0" x2="1" y2="0"><stop offset="0" stop-color="#7ee787"/><stop offset="1" stop-color="#58a6ff"/></linearGradient>
<style>
text {{ font-family: -apple-system, 'Segoe UI', Helvetica, Arial, sans-serif; }}
.label {{ font-size: 38px; fill: #9da7b3; }}
.value {{ font-size: 44px; font-weight: 700; }}
</style>
</defs>
<rect width="1080" height="1350" fill="url(#bg)"/>
<g fill="#f0f6fc">
<text x="90" y="150" font-size="40" fill="#9da7b3">@{login}</text>
<text x="90" y="230" font-size="64" font-weight="700">My {year} on GitHub</text>
<text x="90" y="520" font-size="210" font-weight="800" fill="url(#big)">{total}</text>
<text x="90" y="590" font-size="44" fill="#9da7b3">contributions this year</text>
<text x="90" y="680" font-size="52" font-weight="700">{persona}</text>
{rows}
<text x="90" y="1290" font-size="30" fill="#6e7681">GitHub Wrapped</text>
</g>
</svg>
"##,
        login = esc(&w.login),
        year = w.year,
        total = w.total_contributions,
        persona = esc(&w.persona.title),
        rows = row_svg,
    )
}
