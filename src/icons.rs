//! The symbols and brand logos a figure can use by name.
use crate::catalog::fold;
use crate::texts::to_model;
use std::{collections::HashMap, sync::LazyLock};

const LIBRARY: &str = include_str!("../assets/simgeler/simgeler.tsv");
const FOUND: usize = 24;

#[derive(Clone, Copy)]
pub struct Icon {
    logo: bool,
    pub name: &'static str,
    hex: &'static str,
    words: &'static str,
    body: &'static str,
}

static ICONS: LazyLock<Vec<Icon>> = LazyLock::new(|| {
    let read = |line: &'static str| {
        let mut cells = line.split('\t');
        Some(Icon {
            logo: cells.next()? == "logo",
            name: cells.next()?,
            hex: cells.next()?,
            words: cells.next()?,
            body: cells.next()?,
        })
    };
    LIBRARY.lines().filter_map(read).collect()
});

/// Logos also answer to `logo/<name>`, for the names a symbol has too.
static NAMES: LazyLock<HashMap<String, Icon>> = LazyLock::new(|| {
    let mut names = HashMap::new();
    for icon in ICONS.iter() {
        if icon.logo {
            names.insert(format!("logo/{}", icon.name), *icon);
        }
        names.entry(icon.name.to_string()).or_insert(*icon);
    }
    names
});

impl Icon {
    pub fn svg(&self) -> String {
        let look = match self.logo {
            true => "",
            false => {
                r##" fill="none" stroke="#000" stroke-width="2" stroke-linecap="round" stroke-linejoin="round""##
            }
        };
        format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"{look}>{}</svg>"#,
            self.body
        )
    }

    pub fn key(&self) -> String {
        format!("{}/{}", if self.logo { "logo" } else { "simge" }, self.name)
    }

    /// The brand's own color, unless it would vanish on dark paper.
    pub fn color(&self) -> Option<[f32; 4]> {
        let part = |ix: usize| u8::from_str_radix(self.hex.get(ix..ix + 2)?, 16).ok();
        let [r, g, b] = [part(0)?, part(2)?, part(4)?].map(|c| c as f32 / 255.);
        (0.3 * r + 0.59 * g + 0.11 * b > 0.3).then_some([r, g, b, 1.])
    }
}

pub fn find(name: &str) -> Option<Icon> {
    let name = fold(name.trim()).replace([' ', '_'], "-");
    let name = name.strip_prefix("simge/").unwrap_or(&name);
    if name.is_empty() {
        return None;
    }
    let known = |name: &str| NAMES.get(name).copied();
    if let Some(icon) = known(name).or_else(|| known(&name.replace(['-', '.'], ""))) {
        return Some(icon);
    }
    let calls = |icon: &&Icon| icon.words.split(' ').any(|word| word == name);
    ICONS.iter().filter(|icon| !icon.logo).find(calls).copied()
}

/// Names that fit a word, the closest first.
pub fn search(query: &str) -> String {
    let query = fold(query.trim()).replace(' ', "-");
    let mut found: Vec<_> = ICONS
        .iter()
        .filter_map(|icon| {
            let words = icon.words.to_lowercase();
            let rank = match () {
                _ if icon.name == query => 0,
                _ if icon.name.split('-').any(|part| part == query) => 1,
                _ if words.split(' ').any(|word| word == query) => 2,
                _ if icon.name.contains(&query) => 3,
                _ if query.len() > 3 && words.contains(&query) => 4,
                _ => return None,
            };
            Some((rank, icon.name.len(), icon))
        })
        .collect();
    if query.is_empty() || found.is_empty() {
        return to_model::NO_SUCH_ICON.into();
    }
    found.sort_by_key(|(rank, length, _)| (*rank, *length));
    let name = |icon: &Icon| match icon.logo {
        true => format!("logo/{}", icon.name),
        false => icon.name.to_string(),
    };
    let names = found.iter().take(FOUND).map(|(.., icon)| name(icon));
    names.collect::<Vec<_>>().join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_symbols_and_logos() {
        assert_eq!(find("server").unwrap().key(), "simge/server");
        assert_eq!(find("Kubernetes").unwrap().key(), "logo/kubernetes");
        assert_eq!(find("logo/box").map(|i| i.key()), Some("logo/box".into()));
        assert_eq!(find("box").unwrap().key(), "simge/box");
        assert!(find("lorry").is_some() && find("yokboyle").is_none());
        assert!(find("").is_none() && find(" ").is_none());
        assert!(search("truck").starts_with("truck, "));
        assert!(search("postgresql").contains("logo/postgresql"));
        assert_eq!(search("yokboyle"), to_model::NO_SUCH_ICON);
    }

    #[test]
    fn every_icon_can_be_drawn() {
        let renderer = gpui_kit::SvgRenderer::new(std::sync::Arc::new(()));
        assert!(ICONS.len() > 5000);
        for icon in ICONS.iter() {
            assert!(
                renderer.parse_svg(icon.svg().as_bytes()).is_ok(),
                "{}",
                icon.name
            );
        }
    }
}
