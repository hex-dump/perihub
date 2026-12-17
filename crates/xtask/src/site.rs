//! site/index.html: the counts and model lists of the device catalogue, and the names the search
//! looks for (`data-models` of a row with `data-catalog="SELECTOR"`). Every model name links to its page.

use std::collections::{BTreeMap, HashMap, HashSet};

use crate::catalog::{self, Device, Level};
use crate::select::{self, block, fill};

pub const PATH: &str = "site/index.html";

const AUTO_START: &str = "<!-- auto-group: ";
const AUTO_END: &str = "<!-- end auto-group -->";

fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn unescape(text: &str) -> String {
    text.replace("&quot;", "\"").replace("&gt;", ">").replace("&lt;", "<").replace("&amp;", "&")
}

/// Rewrites `data-models` after every `data-catalog`.
fn search_names(html: &str, devices: &[Device]) -> String {
    const CATALOG: &str = "data-catalog=\"";
    const MODELS: &str = "\" data-models=\"";
    let mut out = String::new();
    let mut rest = html;
    while let Some(i) = rest.find(CATALOG) {
        let start = i + CATALOG.len();
        let selector_end = start
            + rest[start..]
                .find(MODELS)
                .unwrap_or_else(|| panic!("{PATH}: data-catalog must be followed by data-models"));
        let models_start = selector_end + MODELS.len();
        let models_end = models_start + rest[models_start..].find('"').unwrap();
        let selector = &rest[start..selector_end];
        let names: Vec<String> = select::models(devices, selector).into_iter().map(|(_, n)| escape(n)).collect();
        out.push_str(&rest[..models_start]);
        out.push_str(&names.join("|"));
        rest = &rest[models_end..];
    }
    out + rest
}

fn link(brand: &str, name: &str) -> String {
    format!("<a href=\"{}\">{}</a>", catalog::page(brand, name), escape(name))
}

/// Removes any previously generated `<!-- auto-group: ... -->` ... `<!-- end auto-group -->` blocks,
/// including their leading line indentation and trailing newline so re-rendering is byte-identical.
fn strip_auto_groups(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut rest = html;
    while let Some(i) = rest.find(AUTO_START) {
        let line_start = rest[..i].rfind('\n').map_or(0, |n| n + 1);
        let cut_start = if rest[line_start..i].bytes().all(|b| b == b' ' || b == b'\t') { line_start } else { i };
        let close = i + rest[i..].find(AUTO_END).unwrap_or_else(|| panic!("{PATH}: unclosed auto-group marker"));
        let mut cut_end = close + AUTO_END.len();
        if rest[cut_end..].starts_with("\r\n") {
            cut_end += 2;
        } else if rest[cut_end..].starts_with('\n') {
            cut_end += 1;
        }
        out.push_str(&rest[..cut_start]);
        rest = &rest[cut_end..];
    }
    out.push_str(rest);
    out
}

fn is_tag_boundary(bytes: &[u8], pos: usize) -> bool {
    bytes.get(pos).is_some_and(|&b| b == b'>' || b.is_ascii_whitespace())
}

/// Finds `(start, end)` byte ranges of every `<details class="brand-row"...>...</details>` block,
/// correctly tracking nested `<details>` elements (such as `<details class="models-list">`).
fn brand_row_spans(html: &str) -> Vec<(usize, usize)> {
    const OPEN_ROW: &str = "<details class=\"brand-row\"";
    const OPEN_DETAILS: &str = "<details";
    const CLOSE_DETAILS: &str = "</details>";
    let bytes = html.as_bytes();
    let mut spans = Vec::new();
    let mut pos = 0;
    while let Some(rel) = html[pos..].find(OPEN_ROW) {
        let start = pos + rel;
        let after_row = start + OPEN_ROW.len();
        if !is_tag_boundary(bytes, after_row) {
            pos = after_row;
            continue;
        }
        let mut depth = 1usize;
        let mut scan = after_row;
        while depth > 0 && scan < html.len() {
            let next_open = html[scan..].find(OPEN_DETAILS).map(|o| scan + o);
            let next_close = html[scan..].find(CLOSE_DETAILS).map(|c| scan + c);
            match (next_open, next_close) {
                (Some(o), Some(c)) if o < c => {
                    if is_tag_boundary(bytes, o + OPEN_DETAILS.len()) {
                        depth += 1;
                    }
                    scan = o + OPEN_DETAILS.len();
                }
                (_, Some(c)) => {
                    depth -= 1;
                    scan = c + CLOSE_DETAILS.len();
                }
                (_, None) => break,
            }
        }
        spans.push((start, scan));
        pos = scan;
    }
    spans
}

fn extract_brand_name(block: &str) -> Option<String> {
    const OPEN: &str = "<span class=\"brand-name\">";
    const CLOSE: &str = "</span>";
    let start = block.find(OPEN)? + OPEN.len();
    let end = start + block[start..].find(CLOSE)?;
    Some(unescape(&block[start..end]))
}

/// Collects every `(brand, name)` pair currently covered by `data-models="..."` inside a
/// `<details class="brand-row">` block.
fn covered_models(html: &str) -> HashSet<(String, String)> {
    const MODELS: &str = "data-models=\"";
    let mut covered = HashSet::new();
    for (start, end) in brand_row_spans(html) {
        let block = &html[start..end];
        let Some(brand) = extract_brand_name(block) else {
            continue;
        };
        let mut rest = block;
        while let Some(i) = rest.find(MODELS) {
            let val_start = i + MODELS.len();
            let Some(val_len) = rest[val_start..].find('"') else {
                break;
            };
            let val = &rest[val_start..val_start + val_len];
            for name in val.split('|').filter(|n| !n.is_empty()) {
                covered.insert((brand.clone(), unescape(name)));
            }
            rest = &rest[val_start + val_len + 1..];
        }
    }
    covered
}

fn level_rank(level: Level) -> u8 {
    match level {
        Level::Supported => 5,
        Level::ByMemoryFormat => 4,
        Level::Experimental => 3,
        Level::ReadOnly => 2,
        Level::Recognized => 1,
    }
}

fn level_meta(level: Level) -> (&'static str, &'static str, &'static str, &'static str) {
    match level {
        Level::Supported => ("ok", "supported", "supported", "Tested on real hardware."),
        Level::Experimental => {
            ("test", "experimental", "experimental", "Changes are experimental until tested on real hardware.")
        }
        Level::ByMemoryFormat => (
            "dep",
            "by-memory-format",
            "depends on the mouse",
            "Supported, experimental or read-only, by the memory format.",
        ),
        Level::ReadOnly => ("ro", "read-only", "read-only", "Reads its settings."),
        Level::Recognized => ("ro", "recognized", "read-only", "Recognized, but PeriHub sends nothing to it yet."),
    }
}

/// Finds the byte range `(inner_start, close_div_start)` of `<div class="brand-rows">...</div>`
/// inside `<div class="level-group" data-group="{group}">`.
fn brand_rows_container(html: &str, group: &str) -> Option<(usize, usize)> {
    let needle = format!("<div class=\"level-group\" data-group=\"{group}\"");
    let group_start = html.find(&needle)?;
    const BRAND_ROWS: &str = "<div class=\"brand-rows\">";
    let rows_open = group_start + html[group_start..].find(BRAND_ROWS)?;
    let inner_start = rows_open + BRAND_ROWS.len();

    let bytes = html.as_bytes();
    let mut depth = 1usize;
    let mut scan = inner_start;
    while depth > 0 && scan < html.len() {
        let next_open = html[scan..].find("<div").map(|o| scan + o);
        let next_close = html[scan..].find("</div>").map(|c| scan + c);
        match (next_open, next_close) {
            (Some(o), Some(c)) if o < c => {
                if is_tag_boundary(bytes, o + 4) {
                    depth += 1;
                }
                scan = o + 4;
            }
            (_, Some(c)) => {
                depth -= 1;
                if depth == 0 {
                    return Some((inner_start, c));
                }
                scan = c + 6;
            }
            (_, None) => break,
        }
    }
    None
}

fn format_auto_group(brand: &str, level: Level, models: &[String], indent: &str) -> String {
    let (_, selector_level, caption_level, does_text) = level_meta(level);
    let selector = format!("{brand}:{selector_level}");
    let data_models = models.iter().map(|n| escape(n)).collect::<Vec<_>>().join("|");
    let escaped_brand = escape(brand);
    let escaped_selector = escape(&selector);
    let mut out = String::new();
    out.push_str(&format!("{indent}{AUTO_START}{selector} -->\n"));
    out.push_str(&format!("{indent}<details class=\"brand-row\">\n"));
    if models.len() == 1 {
        let name = &models[0];
        let escaped_name = escape(name);
        out.push_str(&format!(
            "{indent}  <summary><span class=\"brand-name\">{escaped_brand}</span><span class=\"brand-peek\">{escaped_name}</span></summary>\n"
        ));
        out.push_str(&format!("{indent}  <div class=\"brand-body\">\n"));
        out.push_str(&format!("{indent}    <table class=\"dev-table\">\n"));
        out.push_str(&format!(
            "{indent}      <caption class=\"visually-hidden\">{escaped_brand}, {caption_level}</caption>\n"
        ));
        out.push_str(&format!("{indent}      <tbody>\n"));
        out.push_str(&format!(
            "{indent}        <tr class=\"dev\" data-catalog=\"{escaped_selector}\" data-models=\"{data_models}\" data-keys=\"\">\n"
        ));
        out.push_str(&format!(
            "{indent}          <th scope=\"row\"><span class=\"dev-name\">{}</span></th>\n",
            link(brand, name)
        ));
        out.push_str(&format!(
            "{indent}          <td><span class=\"dev-does\">{does_text}</span><span class=\"dev-match\" hidden></span></td>\n"
        ));
        out.push_str(&format!("{indent}        </tr>\n"));
        out.push_str(&format!("{indent}      </tbody>\n"));
        out.push_str(&format!("{indent}    </table>\n"));
        out.push_str(&format!("{indent}  </div>\n"));
    } else {
        let count = models.len();
        out.push_str(&format!(
            "{indent}  <summary><span class=\"brand-name\">{escaped_brand}</span><span class=\"brand-peek\">{count} models</span></summary>\n"
        ));
        out.push_str(&format!("{indent}  <div class=\"brand-body\">\n"));
        out.push_str(&format!("{indent}    <table class=\"dev-table\">\n"));
        out.push_str(&format!(
            "{indent}      <caption class=\"visually-hidden\">{escaped_brand}, {caption_level}</caption>\n"
        ));
        out.push_str(&format!("{indent}      <tbody>\n"));
        out.push_str(&format!(
            "{indent}        <tr class=\"dev\" data-catalog=\"{escaped_selector}\" data-models=\"{data_models}\" data-keys=\"\">\n"
        ));
        out.push_str(&format!(
            "{indent}          <th scope=\"row\"><span class=\"dev-name\">{count} models</span></th>\n"
        ));
        out.push_str(&format!(
            "{indent}          <td><span class=\"dev-does\">{does_text}</span><span class=\"dev-match\" hidden></span>\n"
        ));
        out.push_str(&format!("{indent}            <details class=\"models-list\">\n"));
        out.push_str(&format!("{indent}              <summary>The {count} models</summary>\n"));
        out.push_str(&format!("{indent}              <ul class=\"models\">\n"));
        for name in models {
            out.push_str(&format!("{indent}                <li>{}</li>\n", link(brand, name)));
        }
        out.push_str(&format!("{indent}              </ul>\n"));
        out.push_str(&format!("{indent}            </details>\n"));
        out.push_str(&format!("{indent}          </td>\n"));
        out.push_str(&format!("{indent}        </tr>\n"));
        out.push_str(&format!("{indent}      </tbody>\n"));
        out.push_str(&format!("{indent}    </table>\n"));
        out.push_str(&format!("{indent}  </div>\n"));
    }
    out.push_str(&format!("{indent}</details>\n"));
    out.push_str(&format!("{indent}{AUTO_END}\n"));
    out
}

fn line_start_and_indent(html: &str, pos: usize) -> (usize, &str) {
    let start = html[..pos].rfind('\n').map_or(0, |n| n + 1);
    let indent_len = html[start..pos].bytes().take_while(|&b| b == b' ' || b == b'\t').count();
    (start, &html[start..start + indent_len])
}

fn insert_auto_groups(html: &str, devices: &[Device]) -> String {
    let covered = covered_models(html);

    // Deduplicate devices by (brand, name), keeping the highest level when a model has multiple entries.
    let mut best_level: HashMap<(&str, &str), Level> = HashMap::new();
    let mut order: Vec<(&str, &str)> = Vec::new();
    for d in devices {
        let key = (d.brand, d.name.as_str());
        if let Some(existing) = best_level.get_mut(&key) {
            if level_rank(d.level) > level_rank(*existing) {
                *existing = d.level;
            }
        } else {
            best_level.insert(key, d.level);
            order.push(key);
        }
    }

    // Group uncovered (brand, name) pairs by (brand_sort_key, brand, level_rank_inv, level_selector).
    type GroupKey = (String, String, u8, &'static str);
    let mut groups: BTreeMap<GroupKey, (Level, Vec<String>)> = BTreeMap::new();
    for (brand, name) in order {
        if covered.contains(&(brand.to_owned(), name.to_owned())) {
            continue;
        }
        let level = best_level[&(brand, name)];
        let (_, selector_level, _, _) = level_meta(level);
        let key = (brand.to_ascii_lowercase(), brand.to_owned(), 10 - level_rank(level), selector_level);
        groups.entry(key).or_insert_with(|| (level, Vec::new())).1.push(name.to_owned());
    }

    if groups.is_empty() {
        return html.to_owned();
    }

    let mut out = html.to_owned();
    for ((_, brand, _, _), (level, models)) in groups {
        let (preferred_group, _, _, _) = level_meta(level);
        let container = brand_rows_container(&out, preferred_group)
            .or_else(|| (preferred_group == "dep").then(|| brand_rows_container(&out, "test")).flatten());
        let Some((inner_start, close_div)) = container else {
            continue;
        };

        let inner = &out[inner_start..close_div];
        let existing_spans = brand_row_spans(inner);
        let brand_lower = brand.to_ascii_lowercase();

        let mut insert_pos = None;
        let mut row_indent: Option<String> = None;
        for (s, e) in &existing_spans {
            let abs_start = inner_start + *s;
            let (line_start, indent) = line_start_and_indent(&out, abs_start);
            if row_indent.is_none() {
                row_indent = Some(indent.to_owned());
            }
            if let Some(existing_brand) = extract_brand_name(&inner[*s..*e])
                && (existing_brand == "Any brand" || existing_brand.to_ascii_lowercase() > brand_lower)
            {
                insert_pos = Some((line_start, indent.to_owned()));
                break;
            }
        }

        let (at, indent) = insert_pos.unwrap_or_else(|| {
            let (close_line_start, close_indent) = line_start_and_indent(&out, close_div);
            let indent = row_indent.unwrap_or_else(|| format!("{close_indent}  "));
            (close_line_start, indent)
        });

        let block = format_auto_group(&brand, level, &models, &indent);
        out.insert_str(at, &block);
    }
    out
}

pub fn render(old: &str, devices: &[Device]) -> String {
    let stripped = strip_auto_groups(old);
    let filled = fill(&stripped, PATH, |kind, selector, indent| match kind {
        "count" => select::models(devices, selector).len().to_string(),
        "brands" => select::brands(devices, selector).to_string(),
        "list" => block(
            select::models(devices, selector)
                .into_iter()
                .map(|(brand, name)| format!("<li>{}</li>", link(brand, name))),
            indent,
        ),
        // One model, picked by its name: the name of a row that has only one.
        "link" => {
            let models = select::models(devices, selector);
            assert_eq!(models.len(), 1, "{PATH}: link {selector:?} must take exactly one model");
            link(models[0].0, models[0].1)
        }
        _ => panic!("{PATH}: unknown generated block {kind:?}"),
    });
    let html = search_names(&filled, devices);
    insert_auto_groups(&html, devices)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::{Access, Kind, Source};

    fn dummy_device(family: &'static str, brand: &'static str, name: &str, level: Level) -> Device {
        Device {
            family,
            brand,
            name: name.to_owned(),
            kind: Kind::Keyboard,
            vendor_id: 0x2E3C,
            product_ids: vec![0xFFFE],
            wireless_id: None,
            bluetooth_id: None,
            level,
            access: Access::Closed,
            model: Source::Apex,
        }
    }

    const MINIMAL_INDEX: &str = r#"<!DOCTYPE html>
<html>
<body>
  <div class="catalogue">
    <div class="level-group" data-group="ok">
      <div class="brand-rows">
        <details class="brand-row">
          <summary><span class="brand-name">Artery</span><span class="brand-peek">W669</span></summary>
          <div class="brand-body">
            <table class="dev-table">
              <tbody>
                <tr class="dev" data-models="W669" data-keys="">
                  <th scope="row"><span class="dev-name"><!-- generated: link Artery:W669 --><a href="devices/artery-w669.html">W669</a><!-- end generated --></span></th>
                  <td><span class="dev-does">Tested.</span></td>
                </tr>
              </tbody>
            </table>
          </div>
        </details>
      </div>
    </div>
    <div class="level-group" data-group="test">
      <div class="brand-rows">
      </div>
    </div>
    <div class="level-group" data-group="ro">
      <div class="brand-rows">
        <details class="brand-row">
          <summary><span class="brand-name">EVGA</span><span class="brand-peek">X20</span></summary>
          <div class="brand-body">
            <table class="dev-table">
              <tbody>
                <tr class="dev" data-catalog="EVGA:read-only" data-models="X20" data-keys="">
                  <th scope="row"><span class="dev-name"><!-- generated: link EVGA:X20 --><a href="devices/evga-x20.html">X20</a><!-- end generated --></span></th>
                  <td><span class="dev-does">Its lighting.</span></td>
                </tr>
              </tbody>
            </table>
          </div>
        </details>
      </div>
    </div>
  </div>
</body>
</html>
"#;

    #[test]
    fn uncovered_brand_level_generates_auto_group_and_is_idempotent() {
        let devices = vec![
            dummy_device("wraith", "Artery", "W669", Level::Supported),
            dummy_device("evga", "EVGA", "X20", Level::ReadOnly),
            dummy_device("wraith", "Artery", "SyntheticBoard", Level::ReadOnly),
        ];

        let once = render(MINIMAL_INDEX, &devices);
        assert!(once.contains("<!-- auto-group: Artery:read-only -->"));
        assert!(once.contains("<!-- end auto-group -->"));
        assert!(once.contains("data-catalog=\"Artery:read-only\" data-models=\"SyntheticBoard\""));
        assert!(once.contains("<a href=\"devices/artery-syntheticboard.html\">SyntheticBoard</a>"));
        // Inserted alphabetically before EVGA in data-group="ro".
        assert!(
            once.find("<!-- auto-group: Artery:read-only -->").unwrap()
                < once.find("<span class=\"brand-name\">EVGA</span>").unwrap()
        );

        // Idempotency: a second render produces byte-identical output.
        let twice = render(&once, &devices);
        assert_eq!(once, twice);
    }

    #[test]
    fn removing_or_promoting_last_device_cleans_up_auto_group() {
        let with_ro = vec![
            dummy_device("wraith", "Artery", "W669", Level::Supported),
            dummy_device("evga", "EVGA", "X20", Level::ReadOnly),
            dummy_device("wraith", "Artery", "SyntheticBoard", Level::ReadOnly),
        ];
        let rendered_with_ro = render(MINIMAL_INDEX, &with_ro);
        assert!(rendered_with_ro.contains("<!-- auto-group: Artery:read-only -->"));

        // When the uncovered device is removed (or promoted into a covered row), the auto-group disappears cleanly.
        let without_ro = vec![
            dummy_device("wraith", "Artery", "W669", Level::Supported),
            dummy_device("evga", "EVGA", "X20", Level::ReadOnly),
        ];
        let cleaned = render(&rendered_with_ro, &without_ro);
        assert!(!cleaned.contains("<!-- auto-group:"));
        assert_eq!(cleaned, MINIMAL_INDEX);
    }

    #[test]
    fn duplicate_model_names_across_brands_get_distinct_rows_and_links() {
        let devices = vec![
            dummy_device("wraith", "Artery", "W669", Level::Supported),
            dummy_device("evga", "EVGA", "X20", Level::ReadOnly),
            // Same model name "X20" under a different brand "Artery".
            dummy_device("wraith", "Artery", "X20", Level::ReadOnly),
        ];

        let out = render(MINIMAL_INDEX, &devices);
        // EVGA's X20 link must still point to evga-x20.html, while Artery's X20 gets its own row & artery-x20.html link.
        assert!(out.contains("<a href=\"devices/evga-x20.html\">X20</a>"));
        assert!(out.contains("<!-- auto-group: Artery:read-only -->"));
        assert!(out.contains("data-catalog=\"Artery:read-only\" data-models=\"X20\""));
        assert!(out.contains("<a href=\"devices/artery-x20.html\">X20</a>"));
    }

    #[test]
    fn current_main_index_html_has_zero_diff() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().parent().unwrap();
        let old = std::fs::read_to_string(root.join(PATH)).unwrap();
        let devices = catalog::devices();
        let rendered = render(&old, &devices);
        assert_eq!(rendered, old, "site/index.html must produce zero diff on current main");
    }
}
