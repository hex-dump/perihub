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

/// `html` with the model in the Supported group, or the same text when the group has it already, and with the
/// model taken out of the rows of the other levels (site/build.py fails while one of them still names it).
pub fn add_row(html: &str, brand: &str, name: &str, kind: Kind, os: Option<&str>) -> Result<String, String> {
    Ok(remove_old_rows(&add_supported_row(html, brand, name, kind, os)?, name))
}

fn line_start(html: &str, pos: usize) -> usize {
    html[..pos].rfind('\n').map_or(0, |n| n + 1)
}

/// The end of the line `pos` is on, newline included.
fn line_end(html: &str, pos: usize) -> usize {
    html[pos..].find('\n').map_or(html.len(), |n| pos + n + 1)
}

/// Takes the model out of every row that names it and is not a supported one (a `data-catalog` without
/// `supported`): out of its `data-models`, out of the brand's peek line, and the row goes when it names nothing
/// else, and the brand's block with it when it has no row left. The same text when no such row names it.
fn remove_old_rows(html: &str, name: &str) -> String {
    const ROW: &str = "<tr class=\"dev\"";
    const MODELS: &str = "data-models=\"";
    let wanted = escape(name);
    let mut html = html.to_string();
    let mut from = 0;
    while let Some(i) = html[from..].find(ROW).map(|i| i + from) {
        from = i + ROW.len();
        let Some(tag_end) = html[i..].find('>').map(|n| n + i) else { break };
        let tag = html[i..tag_end].to_string();
        let supported = tag
            .split_once("data-catalog=\"")
            .and_then(|(_, rest)| rest.split_once('"'))
            .map(|(catalog, _)| catalog.split(':').any(|part| part == "supported"));
        if supported != Some(false) {
            continue;
        }
        let Some((before, rest)) = tag.split_once(MODELS) else { continue };
        let Some((models, after)) = rest.split_once('"') else { continue };
        let names: Vec<&str> = models.split('|').collect();
        if !names.contains(&wanted.as_str()) {
            continue;
        }
        let kept: Vec<&str> = names.iter().copied().filter(|n| *n != wanted && !n.is_empty()).collect();
        // The brand's block this row is in.
        let block_start = html[..i].rfind(BLOCK);
        if kept.is_empty() {
            let row_end = html[i..].find("</tr>").map_or(tag_end, |n| n + i + "</tr>".len());
            html.replace_range(line_start(&html, i)..line_end(&html, row_end), "");
        } else {
            let new_tag = format!("{before}{MODELS}{}\"{after}", kept.join("|"));
            html.replace_range(i..tag_end, &new_tag);
        }
        if let Some(b) = block_start {
            let end = html[b..].find(BLOCK_END).map_or(html.len(), |n| n + b + BLOCK_END.len());
            if !html[b..end].contains(ROW) {
                html.replace_range(line_start(&html, b)..line_end(&html, end), "");
            } else if let Some(p) = html[b..end].find(PEEK).map(|n| n + b + PEEK.len()) {
                // The peek line no longer names the model (when it is one of the names of the list).
                let p_end = p + html[p..].find("</span>").unwrap_or(0);
                let items: Vec<&str> = html[p..p_end].split(", ").collect();
                if items.contains(&wanted.as_str()) && items.len() > 1 {
                    let peek = items.into_iter().filter(|n| *n != wanted).collect::<Vec<_>>().join(", ");
                    html.replace_range(p..p_end, &peek);
                }
            }
        }
        from = 0;
    }
    html
}

fn add_supported_row(html: &str, brand: &str, name: &str, kind: Kind, os: Option<&str>) -> Result<String, String> {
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

    // A frozen copy of the Supported group (and the first line of the next one), not the live page: a
    // confirmation changes the live page (a brand's peek line, a new row), and the tests must not follow it.
    const HTML: &str = include_str!("siterow_fixture.html");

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

    // Rows of other levels, as the page has them: a brand block of its own (a hand-written peek line) and a
    // shared row that names several models.
    fn with_old_rows() -> String {
        let old = "          <div class=\"level-group\" data-group=\"test\">
            <div class=\"brand-rows\">
              <details class=\"brand-row\">
                <summary><span class=\"brand-name\">Artery</span><span class=\"brand-peek\">W669 keyboard (WIN60 HE)</span></summary>
                <div class=\"brand-body\">
                  <table class=\"dev-table\">
                    <tbody>
                      <tr class=\"dev\" data-catalog=\"Artery\" data-models=\"W669 keyboard\" data-keys=\"w669\">
                        <th scope=\"row\">x</th>
                      </tr>
                    </tbody>
                  </table>
                </div>
              </details>
              <details class=\"brand-row\">
                <summary><span class=\"brand-name\">Razer</span><span class=\"brand-peek\">Viper Test, Other</span></summary>
                <div class=\"brand-body\">
                  <table class=\"dev-table\">
                    <tbody>
                      <tr class=\"dev\" data-catalog=\"razer:experimental\" data-models=\"Other|Viper Test|Third\" data-keys=\"\">
                        <th scope=\"row\">y</th>
                      </tr>
                    </tbody>
                  </table>
                </div>
              </details>
            </div>
          </div>
";
        format!("{HTML}{old}")
    }

    #[test]
    fn a_confirmed_model_leaves_the_rows_of_the_other_levels() {
        let html = with_old_rows();
        // Alone in its row and its block: both go.
        let out = add_row(&html, "Artery", "W669 keyboard", Kind::Keyboard, Some("Windows")).unwrap();
        let (supported, rest) = out.split_once("data-group=\"test\"").unwrap();
        assert!(supported.contains("data-models=\"W669 keyboard\""));
        assert!(!rest.contains("W669") && !rest.contains("Artery"), "{rest}");
        assert!(rest.contains("data-models=\"Other|Viper Test|Third\""));
        // One of several names: only that name goes, from the row and from the peek line.
        let out = add_row(&html, "Razer", "Viper Test", Kind::Mouse, None).unwrap();
        let rest = out.split_once("data-group=\"test\"").unwrap().1;
        assert!(rest.contains("data-models=\"Other|Third\""), "{rest}");
        assert!(rest.contains("brand-peek\">Other</span>"), "{rest}");
        assert!(rest.contains("W669 keyboard"));
        // Running it again changes nothing.
        let again = add_row(&out, "Razer", "Viper Test", Kind::Mouse, None).unwrap();
        assert_eq!(out, again);
        // A page the first step already did (the row is in the group, the old row is still there) is mended.
        let half = add_supported_row(&html, "Artery", "W669 keyboard", Kind::Keyboard, None).unwrap();
        assert_eq!(
            add_row(&half, "Artery", "W669 keyboard", Kind::Keyboard, None).unwrap().matches("W669 keyboard\"").count(),
            1
        );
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
