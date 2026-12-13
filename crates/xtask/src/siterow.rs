//! The row of a confirmed device in the Supported group of site/index.html (site/build.py fails without it).
//!
//! `cargo xtask confirm` adds it: into the brand's block when the group has one, in a new block (in the
//! alphabetical place of the others) when it does not, and the brand's peek line names the model. Adding the
//! same model twice changes nothing. The text says only what is known: the kind of device and, when the
//! report says it, the operating system of the test.

use crate::catalog::Kind;
use crate::site::PATH;

const GROUP: &str = "<div class=\"level-group\" data-group=\"ok\">";
const GROUP_START: &str = "<div class=\"level-group\"";
const BLOCK: &str = "<details class=\"brand-row\">";
const BLOCK_END: &str = "</details>";
const NAME: &str = "<span class=\"brand-name\">";
const PEEK: &str = "<span class=\"brand-peek\">";

fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// The operating system the report says it was made on: the answer "Operating system" of the issue form.
pub fn os_of_report(body: &str) -> Option<&'static str> {
    let body = body.replace("\r\n", "\n");
    let start = body.lines().position(|l| l.trim_end() == "### Operating system")? + 1;
    let answer = body.lines().skip(start).take_while(|l| !l.starts_with("### ")).collect::<Vec<_>>().join(" ");
    let answer = answer.to_lowercase();
    if answer.contains("windows") {
        Some("Windows")
    } else if answer.contains("macos") || answer.contains("mac os") {
        Some("macOS")
    } else if answer.contains("linux") {
        Some("Linux")
    } else {
        None
    }
}

fn kind_word(kind: Kind) -> &'static str {
    match kind {
        Kind::Mouse => "mouse",
        Kind::Keyboard => "keyboard",
        Kind::Receiver => "receiver",
    }
}

fn row(brand: &str, name: &str, kind: Kind, os: Option<&str>, indent: &str) -> String {
    let word = kind_word(kind);
    let mut sub = word.to_string();
    sub[..1].make_ascii_uppercase();
    let on = os.map(|os| format!(", on {os}")).unwrap_or_default();
    let keys = format!("{} {word} {}", name.to_lowercase(), brand.to_lowercase());
    let page = crate::catalog::page(brand, name);
    let name = escape(name);
    [
        format!("<tr class=\"dev\" data-models=\"{name}\" data-keys=\"{}\">", escape(&keys)),
        format!(
            "  <th scope=\"row\"><span class=\"dev-name\"><!-- generated: link {name} --><a href=\"{page}\">{name}</a><!-- end generated --></span><span class=\"dev-sub\">{sub}</span></th>"
        ),
        format!(
            "  <td><span class=\"dev-does\">Tested on a real {word}{on}.</span><span class=\"dev-match\" hidden></span></td>"
        ),
        "</tr>".to_string(),
    ]
    .iter()
    .map(|l| format!("{indent}{l}\n"))
    .collect()
}

fn block(brand: &str, rows: &str) -> String {
    let brand = escape(brand);
    format!(
        "              {BLOCK}\n                <summary>{NAME}{brand}</span>{PEEK}</span></summary>\n                <div class=\"brand-body\">\n                  <table class=\"dev-table\">\n                    <caption class=\"visually-hidden\">{brand}, supported</caption>\n                    <tbody>\n{rows}                    </tbody>\n                  </table>\n                </div>\n              {BLOCK_END}\n"
    )
}

/// `html` with the model in the Supported group, or the same text when the group has it already.
pub fn add_row(html: &str, brand: &str, name: &str, kind: Kind, os: Option<&str>) -> Result<String, String> {
    let group_start = html.find(GROUP).ok_or_else(|| format!("{PATH}: no Supported group"))?;
    let group_end =
        html[group_start + GROUP.len()..].find(GROUP_START).map_or(html.len(), |i| group_start + GROUP.len() + i);
    let group = &html[group_start..group_end];
    let has = |text: &str| {
        text.match_indices("data-models=\"").any(|(i, _)| {
            let rest = &text[i + 13..];
            rest[..rest.find('"').unwrap_or(0)].split('|').any(|n| n == escape(name))
        })
    };
    if has(group) {
        return Ok(html.to_string());
    }
    let new_row = row(brand, name, kind, os, "                      ");

    // The brand's block, with the brand-rows of the group in order.
    let mut at = 0;
    let mut first_after = None; // where a block of a brand that sorts later begins
    let mut last_end = None;
    while let Some(i) = group[at..].find(BLOCK).map(|i| i + at) {
        let end = group[i..].find(BLOCK_END).ok_or_else(|| format!("{PATH}: a brand block is not closed"))?
            + i
            + BLOCK_END.len();
        let text = &group[i..end];
        let n = text.find(NAME).ok_or_else(|| format!("{PATH}: a brand block has no brand-name"))? + NAME.len();
        let found = &text[n..n + text[n..].find("</span>").ok_or("brand-name is not closed")?];
        if found.eq_ignore_ascii_case(&escape(brand)) {
            let tbody_end = text.find("</tbody>").ok_or_else(|| format!("{PATH}: the {brand} block has no table"))?;
            // The line the table closes on starts after its indentation: put the row before that line.
            let line = text[..tbody_end].rfind('\n').ok_or("malformed table")? + 1;
            let mut block = format!("{}{new_row}{}", &text[..line], &text[line..]);
            // The peek line names the model.
            let p =
                block.find(PEEK).ok_or_else(|| format!("{PATH}: the {brand} block has no brand-peek"))? + PEEK.len();
            let p_end = p + block[p..].find("</span>").ok_or("brand-peek is not closed")?;
            let peek = if block[p..p_end].is_empty() {
                escape(name)
            } else {
                format!("{}, {}", &block[p..p_end], escape(name))
            };
            block.replace_range(p..p_end, &peek);
            let start = group_start + i;
            return Ok(format!("{}{block}{}", &html[..start], &html[group_start + end..]));
        }
        if first_after.is_none() && found.to_lowercase() > escape(brand).to_lowercase() {
            first_after = Some(i);
        }
        last_end = Some(end);
        at = end;
    }
    // A new brand: its own block, where the alphabet puts it.
    let mut new_block = block(brand, &new_row);
    let peek_at = new_block.find(PEEK).unwrap() + PEEK.len();
    new_block.insert_str(peek_at, &escape(name));
    let line_start = |pos: usize| html[..pos].rfind('\n').map_or(0, |n| n + 1);
    let insert_at = match (first_after, last_end) {
        (Some(i), _) => line_start(group_start + i),
        (None, Some(end)) => group_start + end + 1, // after the newline that follows the last </details>
        (None, None) => return Err(format!("{PATH}: the Supported group has no brand block")),
    };
    Ok(format!("{}{new_block}{}", &html[..insert_at], &html[insert_at..]))
}

#[cfg(test)]
mod tests {
    use super::*;

    const HTML: &str = include_str!("../../../site/index.html");

    fn group(html: &str) -> &str {
        let start = html.find(GROUP).unwrap();
        let end = start + GROUP.len() + html[start + GROUP.len()..].find(GROUP_START).unwrap();
        &html[start..end]
    }

    #[test]
    fn a_brand_with_a_block_gets_the_row_and_the_peek() {
        let out = add_row(HTML, "Razer", "Viper Test", Kind::Mouse, Some("Linux")).unwrap();
        let g = group(&out);
        assert!(g.contains("Naga Trinity, DeathAdder Chroma, Viper Test</span>"), "{g}");
        assert!(g.contains("data-models=\"Viper Test\" data-keys=\"viper test mouse razer\""));
        assert!(g.contains("Tested on a real mouse, on Linux.</span>"));
        assert!(g.contains("href=\"devices/razer-viper-test.html\">Viper Test</a>"));
        // It is in the Razer block, after the last row, and nothing else moved.
        let razer = g.find("<caption class=\"visually-hidden\">Razer, supported").unwrap();
        let mine = g.find("data-models=\"Viper Test\"").unwrap();
        let next = g.find("<caption class=\"visually-hidden\">SteelSeries, supported").unwrap();
        assert!(razer < mine && mine < next);
    }

    #[test]
    fn a_new_brand_gets_a_block_in_alphabetical_order() {
        let out = add_row(HTML, "Glorious", "Model O", Kind::Mouse, None).unwrap();
        let g = group(&out);
        let at = |s: &str| g.find(s).unwrap();
        assert!(
            at("<caption class=\"visually-hidden\">EVision, supported")
                < at("<caption class=\"visually-hidden\">Glorious, supported")
        );
        assert!(
            at("<caption class=\"visually-hidden\">Glorious, supported")
                < at("<caption class=\"visually-hidden\">Logitech, supported")
        );
        assert!(g.contains("<span class=\"brand-name\">Glorious</span><span class=\"brand-peek\">Model O</span>"));
        assert!(g.contains("Tested on a real mouse.</span>"));
        // After the last brand, and before the first.
        let last = group(&add_row(HTML, "Zowie", "FK1", Kind::Mouse, None).unwrap()).to_string();
        assert!(last.find("SteelSeries, supported").unwrap() < last.find("Zowie, supported").unwrap());
        let first = add_row(HTML, "Asus", "Keris", Kind::Mouse, None).unwrap();
        let g = group(&first);
        assert!(g.find("Asus, supported").unwrap() < g.find("Corsair, supported").unwrap());
        assert_eq!(
            first.matches("<details class=\"brand-row\">").count(),
            HTML.matches("<details class=\"brand-row\">").count() + 1
        );
    }

    #[test]
    fn adding_twice_changes_nothing() {
        for (brand, name) in [("Razer", "Viper Test"), ("Glorious", "Model O"), ("Razer", "DeathAdder Chroma")] {
            let once = add_row(HTML, brand, name, Kind::Mouse, Some("Windows")).unwrap();
            let twice = add_row(&once, brand, name, Kind::Mouse, Some("Windows")).unwrap();
            assert_eq!(once, twice, "{name}");
            assert_eq!(once.matches(&format!("data-models=\"{name}\"")).count(), 1);
        }
        // A model that is in the group already is left alone.
        assert_eq!(add_row(HTML, "Razer", "DeathAdder Chroma", Kind::Mouse, None).unwrap(), HTML);
    }

    #[test]
    fn names_are_escaped_and_the_system_comes_from_the_report() {
        let out = add_row(HTML, "Razer", "A <b> & \"c\"", Kind::Keyboard, None).unwrap();
        assert!(out.contains("data-models=\"A &lt;b&gt; &amp; &quot;c&quot;\""));
        assert_eq!(os_of_report("### Operating system\n\nWindows 11 (x86_64)\n\n### Test report\nx"), Some("Windows"));
        assert_eq!(os_of_report("### Operating system\r\n\r\nArch Linux\r\n"), Some("Linux"));
        assert_eq!(os_of_report("### Operating system\n\nmacOS 15\n"), Some("macOS"));
        assert_eq!(os_of_report("### Operating system\n\n_No response_\n"), None);
        assert_eq!(os_of_report("nothing"), None);
    }
}
