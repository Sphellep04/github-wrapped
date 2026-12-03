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

/// A 1080 x 1350 summary card, sized for social posts. It is the zine cover:
/// a crooked paper sheet on a coloured table, with printer's marks, the big
/// number printed slightly off register, and a barcode made from the login.
pub fn share_card(w: &Wrap) -> String {
    let top_lang = w.languages.first().map(|l| l.name.as_str()).unwrap_or("None yet");
    let busiest = w.busiest_month.as_ref().map(|p| p.label.clone()).unwrap_or_else(|| "None".into());

    let rows = [
        ("Commits", w.totals.commits.to_string()),
        ("Longest streak", format!("{} days", w.longest_streak.days)),
        ("Top language", top_lang.to_string()),
        ("Busiest month", busiest),
    ];
    let mut row_svg = String::new();
    for (i, (label, value)) in rows.iter().enumerate() {
        let y = 944 + i as i32 * 52;
        if i + 1 < rows.len() {
            row_svg.push_str(&format!(
                r##"<line x1="60" y1="{ly}" x2="840" y2="{ly}" stroke="#16130f" stroke-width="2" stroke-dasharray="8 8"/>"##,
                ly = y + 18
            ));
        }
        row_svg.push_str(&format!(
            r##"<text x="60" y="{y}" class="mono" font-size="26">{}</text><text x="840" y="{y}" class="head" font-size="40" text-anchor="end">{}</text>"##,
            esc(&label.to_uppercase()),
            esc(value),
        ));
    }

    // Barcode from the login and year, so every card is different.
    let seed: Vec<u8> = format!("{}{}", w.login, w.year).into_bytes();
    let mut bars = String::new();
    let (mut x, mut i) = (0u32, 0usize);
    while x < 230 {
        let c = seed[i % seed.len()] as u32 * 7 + i as u32 * 13;
        let width = 1 + c % 4;
        if i % 2 == 0 {
            bars.push_str(&format!(r##"<rect x="{}" y="1128" width="{width}" height="46"/>"##, 60 + x));
        }
        x += width;
        i += 1;
    }

    // Keep the big number inside the card: fewer digits can be bigger.
    let digits = w.total_contributions.to_string().len();
    let number_size = match digits {
        0..=3 => 310,
        4 => 260,
        5 => 210,
        _ => 170,
    };

    let ny = 440 + (number_size as f32 * 0.72) as i32;
    let marks = [(26, 26, 1, 1), (874, 26, -1, 1), (26, 1164, 1, -1), (874, 1164, -1, -1)]
        .iter()
        .map(|(x, y, dx, dy)| {
            format!(
                r##"<path d="M{x} {y2} V{y} H{x2}" fill="none" stroke="#16130f" stroke-width="2" opacity="0.55"/>"##,
                y2 = y + dy * 14,
                x2 = x + dx * 14
            )
        })
        .collect::<String>();

    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="1080" height="1350" viewBox="0 0 1080 1350">
<style>
.head {{ font-family: 'Bricolage Grotesque', 'Arial Black', 'Helvetica Neue', Arial, sans-serif; font-weight: 800; fill: #16130f; }}
.mono {{ font-family: 'IBM Plex Mono', 'Courier New', monospace; font-weight: 500; fill: #16130f; letter-spacing: 2px; }}
</style>
<rect width="1080" height="1350" fill="#ff48b0"/>
<circle cx="980" cy="120" r="300" fill="#0078bf"/>
<circle cx="60" cy="1300" r="230" fill="#ffe800"/>
<g transform="translate(90 80) rotate(-1.6 450 595)">
<rect x="14" y="20" width="900" height="1190" fill="#16130f" opacity="0.28"/>
<rect width="900" height="1190" fill="#ecede7"/>
{marks}
<circle cx="840" cy="62" r="11" fill="none" stroke="#16130f" stroke-width="2" opacity="0.7"/>
<path d="M840 44V80M822 62H858" stroke="#16130f" stroke-width="2" opacity="0.7"/>
<text x="60" y="118" class="mono" font-size="24">ISSUE {year}</text>
<text x="450" y="118" class="mono" font-size="24" text-anchor="middle">RUN OF ONE</text>
<text x="780" y="118" class="mono" font-size="24" text-anchor="end">FREE</text>
<text x="60" y="226" class="head" font-size="78">My {year} on GitHub</text>
<g transform="rotate(-3 200 300)"><rect x="60" y="270" width="{tape_w}" height="52" fill="#ffe800"/><text x="76" y="306" class="mono" font-size="28">@{login}</text></g>
<text x="60" y="414" class="mono" font-size="26">THIS YEAR I MADE</text>
<text x="74" y="{ny2}" class="head" font-size="{nsize}" fill="#ff48b0" style="fill:#ff48b0">{total}</text>
<text x="60" y="{ny}" class="head" font-size="{nsize}" style="fill:#0078bf">{total}</text>
<text x="60" y="{cy}" class="head" font-size="62">contributions</text>
<text x="60" y="{pl}" class="mono" font-size="26">AND THAT MAKES ME</text>
<text x="60" y="{pt}" class="head" font-size="56" style="fill:#0078bf">{persona}</text>
{rows}
<g fill="#16130f">{bars}</g>
<g><rect x="340" y="1144" width="22" height="22" fill="#ffe800"/><rect x="366" y="1144" width="22" height="22" fill="#ff48b0"/><rect x="392" y="1144" width="22" height="22" fill="#0078bf"/><rect x="418" y="1144" width="22" height="22" fill="#16130f"/><rect x="444" y="1144" width="22" height="22" fill="#00a95c"/></g>
<text x="840" y="1166" class="mono" font-size="22" text-anchor="end">GITHUB WRAPPED</text>
</g>
</svg>
"##,
        marks = marks,
        login = esc(&w.login),
        year = w.year,
        total = w.total_contributions,
        nsize = number_size,
        ny = ny,
        ny2 = ny + 10,
        cy = ny + 78,
        pl = ny + 140,
        pt = ny + 194,
        persona = esc(&w.persona.title),
        rows = row_svg,
        bars = bars,
        tape_w = 60 + w.login.len() * 17,
    )
}
