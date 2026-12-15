//! Writes the finished wrap to disk: the story page, the raw stats and a share card.

use std::fs;
use std::path::Path;

use anyhow::{Context, Result};

use crate::stats::Wrap;

const TEMPLATE: &str = include_str!("../web/template.html");
const PLACEHOLDER: &str = "/*__WRAP__*/null";
const META_SLOT: &str = "<!--__META__-->";

/// Fonts shipped with the site (SIL Open Font License), written to `fonts/`.
const FONTS: [(&str, &[u8]); 2] = [
    ("overpass.woff2", include_bytes!("../web/fonts/overpass.woff2")),
    ("overpass-mono.woff2", include_bytes!("../web/fonts/overpass-mono.woff2")),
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

/// Each digit of the year as a transit line on a 4 x 6 grid, corners cut at
/// 45 degrees. Matches the cover of the story page.
const DIGITS: [&[(f32, f32)]; 10] = [
    &[(1.0, 0.0), (3.0, 0.0), (4.0, 1.0), (4.0, 5.0), (3.0, 6.0), (1.0, 6.0), (0.0, 5.0), (0.0, 1.0), (1.0, 0.0)],
    &[(0.6, 1.4), (2.0, 0.0), (2.0, 6.0)],
    &[(0.0, 1.0), (1.0, 0.0), (3.0, 0.0), (4.0, 1.0), (4.0, 2.0), (0.0, 6.0), (4.0, 6.0)],
    &[(0.0, 1.0), (1.0, 0.0), (3.0, 0.0), (4.0, 1.0), (4.0, 2.0), (3.0, 3.0), (1.5, 3.0), (3.0, 3.0), (4.0, 4.0), (4.0, 5.0), (3.0, 6.0), (1.0, 6.0), (0.0, 5.0)],
    &[(3.0, 6.0), (3.0, 0.0), (0.0, 4.0), (4.0, 4.0)],
    &[(4.0, 0.0), (0.0, 0.0), (0.0, 3.0), (3.0, 3.0), (4.0, 4.0), (4.0, 5.0), (3.0, 6.0), (0.0, 6.0)],
    &[(3.0, 0.0), (1.0, 0.0), (0.0, 1.0), (0.0, 5.0), (1.0, 6.0), (3.0, 6.0), (4.0, 5.0), (4.0, 4.0), (3.0, 3.0), (0.0, 3.0)],
    &[(0.0, 0.0), (4.0, 0.0), (4.0, 1.0), (2.0, 3.0), (2.0, 6.0)],
    &[(1.0, 3.0), (0.0, 2.0), (0.0, 1.0), (1.0, 0.0), (3.0, 0.0), (4.0, 1.0), (4.0, 2.0), (3.0, 3.0), (1.0, 3.0), (0.0, 4.0), (0.0, 5.0), (1.0, 6.0), (3.0, 6.0), (4.0, 5.0), (4.0, 4.0), (3.0, 3.0)],
    &[(4.0, 3.0), (1.0, 3.0), (0.0, 2.0), (0.0, 1.0), (1.0, 0.0), (3.0, 0.0), (4.0, 1.0), (4.0, 5.0), (3.0, 6.0), (1.0, 6.0)],
];
const LINE_COLOURS: [&str; 5] = ["#e8452c", "#1d5bd8", "#0e9e6e", "#f2b705", "#9b3fb0"];
const PAPER: &str = "#f2f3ef";
const INK: &str = "#101317";

/// The year drawn as metro lines with a station at each end, `u` pixels per grid step.
fn year_lines(year: i32, x0: f32, y0: f32, u: f32) -> String {
    let mut lines = String::new();
    let mut stations = String::new();
    for (i, ch) in year.to_string().chars().enumerate() {
        let digit = ch.to_digit(10).unwrap_or(0) as usize;
        let ox = x0 + i as f32 * 5.7 * u;
        let pts: Vec<(f32, f32)> = DIGITS[digit].iter().map(|(x, y)| (ox + x * u, y0 + y * u)).collect();
        let d: String = pts
            .iter()
            .enumerate()
            .map(|(k, (x, y))| format!("{}{x:.1},{y:.1}", if k == 0 { "M" } else { "L" }))
            .collect();
        lines.push_str(&format!(
            r##"<path d="{d}" fill="none" stroke="{c}" stroke-width="{w:.1}" stroke-linecap="round" stroke-linejoin="round"/>"##,
            c = LINE_COLOURS[i % LINE_COLOURS.len()],
            w = u * 0.6
        ));
        let (first, last) = (pts[0], pts[pts.len() - 1]);
        let closed = (first.0 - last.0).abs() < 0.01 && (first.1 - last.1).abs() < 0.01;
        let mut ends = if closed { vec![(ox + 2.0 * u, y0)] } else { vec![first, last] };
        if digit == 8 {
            ends.push((ox + 2.0 * u, y0 + 3.0 * u));
        }
        for (x, y) in ends {
            stations.push_str(&format!(
                r##"<circle cx="{x:.1}" cy="{y:.1}" r="{r:.1}" fill="{PAPER}" stroke="{INK}" stroke-width="{s:.1}"/>"##,
                r = u * 0.36,
                s = u * 0.2
            ));
        }
    }
    lines + &stations
}

/// 1753 -> "1,753".
fn thousands(n: u32) -> String {
    let s = n.to_string();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// A font size that keeps `text` within `width` pixels, never above `max`.
/// Overpass Black averages about 0.6 em per character.
fn fit(text: &str, width: f32, max: u32) -> u32 {
    let n = text.chars().count().max(1) as f32;
    (width / (n * 0.6)).min(max as f32).max(24.0) as u32
}

/// A 1080 x 1350 summary card, sized for social posts: the year as metro lines,
/// then the annual pass from the end of the story, with a barcode made from the login.
pub fn share_card(w: &Wrap) -> String {
    let streak = match w.longest_streak.days {
        0 => "None yet".to_string(),
        1 => "1 day".to_string(),
        n => format!("{n} days"),
    };
    let main_line = w.languages.first().map(|l| l.name.clone()).unwrap_or_else(|| "None yet".into());
    let stats = [
        ("Contributions", thousands(w.total_contributions)),
        ("Days of service", thousands(w.active_days)),
        ("Longest run", streak),
        ("Main line", main_line),
    ];
    let mut stat_svg = String::new();
    for (i, (label, value)) in stats.iter().enumerate() {
        let x = if i % 2 == 0 { 126 } else { 560 };
        let y = 820 + (i / 2) as i32 * 140;
        stat_svg.push_str(&format!(
            r##"<text x="{x}" y="{y}" class="m" font-size="26" fill="#c9d7f7">{label}</text><text x="{x}" y="{vy}" class="h" font-size="{size}" fill="#ffffff">{value}</text>"##,
            label = esc(label),
            vy = y + 66,
            size = fit(value, 400.0, 62),
            value = esc(value),
        ));
    }

    // Barcode from the login and year, so every pass is different.
    let seed: Vec<u8> = format!("{}{}", w.login, w.year).into_bytes();
    let mut bars = String::new();
    let (mut x, mut i) = (0u32, 0usize);
    while x < 250 {
        let c = seed[i % seed.len()] as u32 * 7 + i as u32 * 13;
        let width = 2 + c % 5;
        if i % 2 == 0 {
            bars.push_str(&format!(r##"<rect x="{}" y="1150" width="{width}" height="84"/>"##, 704 + x));
        }
        x += width;
        i += 1;
    }

    let persona = &w.persona.title;
    let who = w.name.as_deref().filter(|n| !n.trim().is_empty()).unwrap_or(&w.login);

    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="1080" height="1350" viewBox="0 0 1080 1350">
<style>
.h {{ font-family: 'Overpass', 'Arial Black', Arial, sans-serif; font-weight: 900; }}
.m {{ font-family: 'Overpass Mono', 'Courier New', monospace; font-weight: 600; }}
</style>
<rect width="1080" height="1350" fill="{PAPER}"/>
{year}
<text x="76" y="440" class="h" font-size="64" fill="{INK}">My year on the network</text>
<g transform="rotate(-2 540 890)">
<rect x="86" y="518" width="928" height="780" rx="36" fill="{INK}" opacity="0.2"/>
<rect x="76" y="500" width="928" height="780" rx="36" fill="#1d5bd8"/>
<circle cx="948" cy="560" r="24" fill="{PAPER}"/>
<text x="126" y="580" class="m" font-size="30" fill="#dbe5fb">Annual pass {y}</text>
<text x="126" y="700" class="h" font-size="{psize}" fill="#ffffff">{persona}</text>
<line x1="126" y1="748" x2="954" y2="748" stroke="#ffffff" stroke-opacity="0.45" stroke-width="3" stroke-dasharray="12 10"/>
{stats}
<path d="M76 1110H1004V1244Q1004 1280 968 1280H112Q76 1280 76 1244Z" fill="{PAPER}"/>
<circle cx="76" cy="1110" r="20" fill="{PAPER}"/>
<circle cx="1004" cy="1110" r="20" fill="{PAPER}"/>
<text x="126" y="1186" class="h" font-size="{wsize}" fill="{INK}">{who}</text>
<text x="126" y="1232" class="m" font-size="28" fill="{INK}">@{login}</text>
<g fill="{INK}">{bars}</g>
</g>
</svg>
"##,
        year = year_lines(w.year, 76.0, 70.0, 44.0),
        y = w.year,
        psize = fit(persona, 828.0, 110),
        persona = esc(persona),
        stats = stat_svg,
        wsize = fit(who, 540.0, 40),
        who = esc(who),
        login = esc(&w.login),
        bars = bars,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thousands_separates_groups() {
        assert_eq!(thousands(7), "7");
        assert_eq!(thousands(1753), "1,753");
        assert_eq!(thousands(1_234_567), "1,234,567");
    }

    #[test]
    fn long_text_gets_a_smaller_size() {
        assert!(fit("The Weekend Warrior", 828.0, 110) < fit("The Architect", 828.0, 110));
        assert_eq!(fit("Go", 400.0, 62), 62);
    }

    #[test]
    fn share_card_escapes_and_keeps_private_names_out() {
        let raw = crate::demo::demo("t<x>", 2026);
        let wrap = crate::stats::compute(&raw, &crate::stats::Options {
            utc_offset_hours: 2,
            show_private: false,
            today: "2026-12-15".parse().unwrap(),
        });
        let svg = share_card(&wrap);
        assert!(svg.contains("@t&lt;x&gt;"));
        assert!(!svg.contains("demo/client-portal") && !svg.contains("demo/data-pipeline"));
        let png = crate::png::svg_to_png(&svg).unwrap();
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
    }
}
