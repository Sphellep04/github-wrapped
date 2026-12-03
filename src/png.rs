//! Turns the SVG share card into a PNG, so it posts well on social media.
//! Fonts are bundled, so the result looks the same on every machine.

use std::sync::Arc;

use anyhow::{Context, Result};
use resvg::{tiny_skia, usvg};

const BRICOLAGE: &[u8] = include_bytes!("../web/fonts/ttf/Bricolage-ExtraBold.ttf");
const PLEX_MONO: &[u8] = include_bytes!("../web/fonts/ttf/PlexMono-Medium.ttf");

pub fn svg_to_png(svg: &str) -> Result<Vec<u8>> {
    let mut db = usvg::fontdb::Database::new();
    db.load_font_data(BRICOLAGE.to_vec());
    db.load_font_data(PLEX_MONO.to_vec());

    let options = usvg::Options { fontdb: Arc::new(db), ..usvg::Options::default() };
    let tree = usvg::Tree::from_str(svg, &options).context("the share card SVG could not be read")?;

    let size = tree.size().to_int_size();
    let mut pixmap = tiny_skia::Pixmap::new(size.width(), size.height()).context("empty image size")?;
    resvg::render(&tree, tiny_skia::Transform::identity(), &mut pixmap.as_mut());
    pixmap.encode_png().context("could not encode the PNG")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_a_png() {
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="200" height="100"><rect width="200" height="100" fill="#ff48b0"/><text x="10" y="60" font-family="Bricolage Grotesque" font-weight="800" font-size="40">750</text></svg>"##;
        let png = svg_to_png(svg).unwrap();
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
    }
}
