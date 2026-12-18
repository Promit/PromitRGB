//! Grouping OpenRGB's drivers (detectors) by brand, for listing them.
//!
//! Detectors carry only a name, which nearly always starts with the brand ("ASUS Aura
//! USB", "Razer Basilisk V3"). Drivers are grouped by that first word, ignoring case. A
//! one-word name that runs on from another brand ("AcerNitroHidKeyboardController") joins
//! that brand. A brand is named by its first word, plus a second word all its drivers
//! share when no other brand uses it ("Cooler Master", but not "Palit GeForce").

use std::collections::BTreeMap;

use crate::backend::Driver;

/// One brand: its name and its drivers, as indexes into the list it was made from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Brand {
    pub name: String,
    pub drivers: Vec<usize>,
}

/// A one-word name joins a brand it starts with only if the brand is at least this long
/// (so "LED" doesn't swallow "LEDGER", but "Acer" takes "AcerNitro...") and the name's
/// own group is no bigger than [`MAX_RUN_ON_GROUP`].
const MIN_PREFIX_LEN: usize = 4;
const MAX_RUN_ON_GROUP: usize = 2;

fn words(name: &str) -> impl Iterator<Item = &str> {
    name.split(|c: char| c.is_whitespace() || c == '_')
        .filter(|w| !w.is_empty())
}

/// The drivers in `list` grouped by brand, brands sorted by name (ignoring case), each
/// brand's drivers in list order.
pub fn by_brand(list: &[Driver]) -> Vec<Brand> {
    let mut groups: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for (i, d) in list.iter().enumerate() {
        let key = words(&d.name).next().unwrap_or("").to_lowercase();
        groups.entry(key).or_default().push(i);
    }
    // Run-on names join the brand they start with: "AcerNitro..." or "MSI-RGB".
    let keys: Vec<String> = groups.keys().cloned().collect();
    for k in &keys {
        if groups.get(k).is_none_or(|g| g.len() > MAX_RUN_ON_GROUP) {
            continue;
        }
        let into = keys
            .iter()
            .filter(|b| {
                let Some(rest) = k.strip_prefix(b.as_str()) else {
                    return false;
                };
                *b != k
                    && (b.len() >= MIN_PREFIX_LEN
                        || rest.starts_with(|c: char| !c.is_alphanumeric()))
            })
            .max_by_key(|b| b.len());
        if let Some(b) = into
            && groups.contains_key(b)
            && let Some(mut moved) = groups.remove(k)
        {
            let target = groups.get_mut(b).expect("checked");
            target.append(&mut moved);
            target.sort_unstable();
        }
    }
    // Words that follow the brand in more than one brand's names are product words
    // ("GeForce", "Keyboard"), not part of a brand ("Cooler Master").
    let mut second_words: BTreeMap<String, usize> = BTreeMap::new();
    for drivers in groups.values() {
        let mut seen: Vec<String> = drivers
            .iter()
            .filter_map(|&i| words(&list[i].name).nth(1).map(str::to_lowercase))
            .collect();
        seen.sort();
        seen.dedup();
        for w in seen {
            *second_words.entry(w).or_default() += 1;
        }
    }
    let mut brands: Vec<Brand> = groups
        .into_iter()
        .map(|(key, drivers)| Brand {
            name: brand_name(list, &key, &drivers, &second_words),
            drivers,
        })
        .collect();
    brands.sort_by_key(|b| b.name.to_lowercase());
    brands
}

/// The brand's first word, spelled the way most of its drivers spell `key`, then the
/// second word if every driver has it, it isn't the whole name of one, and no other
/// brand uses it.
fn brand_name(
    list: &[Driver],
    key: &str,
    drivers: &[usize],
    second_words: &BTreeMap<String, usize>,
) -> String {
    let names: Vec<Vec<&str>> = drivers
        .iter()
        .map(|&i| words(&list[i].name).collect())
        .collect();
    let mut spellings: BTreeMap<&str, usize> = BTreeMap::new();
    for n in &names {
        if let Some(w) = n.first().filter(|w| w.to_lowercase() == key) {
            *spellings.entry(w).or_default() += 1;
        }
    }
    let first = spellings
        .iter()
        .max_by_key(|(_, count)| **count)
        .map(|(w, _)| *w)
        .unwrap_or(key);
    let second = names.first().and_then(|n| n.get(1)).filter(|w| {
        names.len() > 1
            && names
                .iter()
                .all(|n| n.len() > 2 && n[1].eq_ignore_ascii_case(w))
            && second_words.get(&w.to_lowercase()).copied() == Some(1)
    });
    match second {
        Some(w) => format!("{first} {w}"),
        None => first.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list(names: &[&str]) -> Vec<Driver> {
        names
            .iter()
            .map(|n| Driver {
                name: n.to_string(),
                enabled: false,
            })
            .collect()
    }

    fn named(brands: &[Brand], l: &[Driver]) -> Vec<(String, Vec<String>)> {
        brands
            .iter()
            .map(|b| {
                (
                    b.name.clone(),
                    b.drivers.iter().map(|&i| l[i].name.clone()).collect(),
                )
            })
            .collect()
    }

    #[test]
    fn groups_by_first_word_ignoring_case() {
        let l = list(&[
            "ASUS Aura USB",
            "Asus ROG Strix",
            "ASUS TUF",
            "Razer Basilisk",
        ]);
        let b = by_brand(&l);
        assert_eq!(
            named(&b, &l),
            [
                (
                    "ASUS".to_string(),
                    vec![
                        "ASUS Aura USB".into(),
                        "Asus ROG Strix".into(),
                        "ASUS TUF".into()
                    ]
                ),
                ("Razer".to_string(), vec!["Razer Basilisk".into()]),
            ]
        );
    }

    #[test]
    fn shared_words_name_the_brand() {
        let l = list(&[
            "Cooler Master MP750",
            "Cooler Master ARGB",
            "Cooler Master SK630",
        ]);
        assert_eq!(by_brand(&l)[0].name, "Cooler Master");
        // A driver named just the brand doesn't make the brand longer than its name.
        let l = list(&["Corsair K70", "Corsair K95"]);
        assert_eq!(by_brand(&l)[0].name, "Corsair");
        // One driver: its first word.
        let l = list(&["Valve Steam Machine"]);
        assert_eq!(by_brand(&l)[0].name, "Valve");
    }

    #[test]
    fn run_on_names_join_their_brand() {
        let l = list(&[
            "Acer Predator",
            "AcerNitroHidKeyboardController",
            "LED Strip",
            "LEDGER Light",
            "MSI Mystic Light",
            "MSI-RGB",
        ]);
        let b = by_brand(&l);
        let names: Vec<(&str, usize)> = b
            .iter()
            .map(|b| (b.name.as_str(), b.drivers.len()))
            .collect();
        // Acer keeps its own spelling; "LED" is too short to take "LEDGER", but a
        // hyphen joins "MSI-RGB" to MSI.
        assert_eq!(names, [("Acer", 2), ("LED", 1), ("LEDGER", 1), ("MSI", 2)]);
    }
}

#[cfg(test)]
mod real_list {
    /// Prints the brands of a real OpenRGB config (run with `--ignored --nocapture`).
    #[test]
    #[ignore]
    fn print_brands() {
        let path = std::env::var("OPENRGB_JSON").expect("OPENRGB_JSON");
        let v: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        let list = crate::backend::drivers_from_settings(&v["Detectors"]);
        let brands = super::by_brand(&list);
        println!("{} drivers, {} brands", list.len(), brands.len());
        for b in &brands {
            println!("{} ({})", b.name, b.drivers.len());
        }
    }
}
