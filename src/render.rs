//! Writes the finished wrap to disk: the story page, the raw stats and a share card.

use std::fs;
use std::path::Path;

use anyhow::{Context, Result};

use crate::stats::Wrap;

const TEMPLATE: &str = include_str!("../web/template.html");
const PLACEHOLDER: &str = "/*__WRAP__*/null";
const META_SLOT: &str = "<!--__META__-->";

/// Fonts shipped with the site (SIL Open Font License), written to `fonts/`.
const FONTS: [(&str, &[u8]); 3] = [
    ("bricolage.woff2", include_bytes!("../web/fonts/bricolage.woff2")),
    ("plexmono-400.woff2", include_bytes!("../web/fonts/plexmono-400.woff2")),
    ("plexmono-500.woff2", include_bytes!("../web/fonts/plexmono-500.woff2")),
];

/// The finished story page. `meta` is extra `<head>` markup (for example the
/// social preview tags the web service adds); pass "" for a plain file.
pub fn render_html(wrap: &Wrap, meta: &str) -> Result<String> {
    let json = serde_json::to_string(wrap)?;
    // Commit messages come from the outside world, so make sure none of them
    // can close the script tag the data is embedded in.
    let safe_json = json.replace("</", "<\\/");
    Ok(TEMPLATE.replacen(PLACEHOLDER, &safe_json, 1).replacen(META_SLOT, meta, 1))
}

/// A bundled font file by name, for the web service.
pub fn font_bytes(name: &str) -> Option<&'static [u8]> {
    FONTS.iter().find(|(n, _)| *n == name).map(|(_, b)| *b)
}

pub fn write_all(wrap: &Wrap, out_dir: &Path) -> Result<()> {
    fs::create_dir_all(out_dir).with_context(|| format!("cannot create {}", out_dir.display()))?;

    fs::write(out_dir.join("wrap.json"), serde_json::to_string_pretty(wrap)?)?;
    fs::write(out_dir.join("index.html"), render_html(wrap, "")?)?;

    let svg = share_card(wrap);
    fs::write(out_dir.join("share.svg"), &svg)?;
    fs::write(out_dir.join("share.png"), crate::png::svg_to_png(&svg)?)?;

    let font_dir = out_dir.join("fonts");
    fs::create_dir_all(&font_dir)?;
    for (name, bytes) in FONTS {
        fs::write(font_dir.join(name), bytes)?;
    }
    Ok(())
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// A 1080 x 1350 summary card, sized for social posts. Matches the story page:
/// flat spot colours, with the big number printed slightly off register.
pub fn share_card(w: &Wrap) -> String {
    let top_lang = w.languages.first().map(|l| l.name.as_str()).unwrap_or("None yet");
    let busiest = w
        .busiest_month
        .as_ref()
        .map(|p| p.label.clone())
        .unwrap_or_else(|| "None".into());

    let rows = [
        ("Commits", w.totals.commits.to_string()),
        ("Pull requests", w.totals.pull_requests.to_string()),
        ("Longest streak", format!("{} days", w.longest_streak.days)),
        ("Top language", top_lang.to_string()),
        ("Busiest month", busiest),
    ];

    let mut row_svg = String::new();
    for (i, (label, value)) in rows.iter().enumerate() {
        let y = 905 + i as i32 * 74;
        let rule = if i + 1 < rows.len() {
            format!(r##"<line x1="110" y1="{ly}" x2="970" y2="{ly}" stroke="#16130f" stroke-width="2" stroke-dasharray="8 8"/>"##, ly = y + 24)
        } else {
            String::new()
        };
        row_svg.push_str(&format!(
            r##"<text x="110" y="{y}" class="mono" font-size="28">{}</text><text x="970" y="{y}" class="head" font-size="40" text-anchor="end">{}</text>{rule}"##,
            esc(&label.to_uppercase()),
            esc(value),
        ));
    }

    // Keep the big number inside the card: fewer digits can be bigger.
    let digits = w.total_contributions.to_string().len();
    let number_size = match digits {
        0..=3 => 330,
        4 => 270,
        5 => 220,
        _ => 180,
    };

    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="1080" height="1350" viewBox="0 0 1080 1350">
<style>
.head {{ font-family: 'Bricolage Grotesque', 'Arial Black', 'Helvetica Neue', Arial, sans-serif; font-weight: 800; fill: #16130f; }}
.mono {{ font-family: 'IBM Plex Mono', 'Courier New', monospace; font-weight: 500; fill: #16130f; letter-spacing: 2px; }}
</style>
<rect width="1080" height="1350" fill="#ff48b0"/>
<circle cx="930" cy="170" r="330" fill="#0078bf"/>
<circle cx="70" cy="1330" r="250" fill="#ffe800"/>
<text x="80" y="130" class="mono" font-size="34">@{login}</text>
<text x="80" y="220" class="head" font-size="76">My {year} on GitHub</text>
<text x="92" y="{ny2}" class="head" font-size="{nsize}" style="fill:#ffe800">{total}</text>
<text x="80" y="{ny}" class="head" font-size="{nsize}">{total}</text>
<text x="80" y="672" class="head" font-size="64">contributions</text>
<text x="80" y="766" class="mono" font-size="28">YOU ARE</text>
<text x="80" y="830" class="head" font-size="70">{persona}</text>
<rect x="80" y="855" width="920" height="400" fill="#f2f3ef"/>
{rows}
<text x="1000" y="1310" class="mono" font-size="26" text-anchor="end">GITHUB WRAPPED</text>
</svg>
"##,
        login = esc(&w.login),
        year = w.year,
        total = w.total_contributions,
        nsize = number_size,
        ny = 580,
        ny2 = 590,
        persona = esc(&w.persona.title),
        rows = row_svg,
    )
}
