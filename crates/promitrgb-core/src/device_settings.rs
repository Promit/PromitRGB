//! A device's own settings (DPI, polling rate and the like), read from the
//! device-specific configuration OpenRGB sends with each controller (protocol 6).
//!
//! The configuration is a JSON string `{"schema": {...}, "configuration": {...}}`.
//! Each schema entry describes one setting: `title`, `type` (`integer`, `string` or
//! `bool`), optional `description`, `enum`, `minimum`, `maximum`, `multipleOf`,
//! `default` and `order`. Nothing here is specific to one device: whatever a driver
//! describes is what gets shown.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// One setting, ready to show.
#[derive(Debug, Clone, PartialEq)]
pub struct Setting {
    /// The key to send back.
    pub key: String,
    pub title: String,
    pub description: String,
    pub kind: SettingKind,
    pub value: SettingValue,
}

#[derive(Debug, Clone, PartialEq)]
pub enum SettingKind {
    /// A whole number in a range; `step` is 1 unless the schema gives `multipleOf`.
    Integer {
        min: i64,
        max: i64,
        step: i64,
    },
    /// One of a list of whole numbers.
    IntegerChoice(Vec<i64>),
    /// One of a list of strings.
    StringChoice(Vec<String>),
    Text,
    Bool,
}

#[derive(schemars::JsonSchema, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum SettingValue {
    Integer(i64),
    Text(String),
    Bool(bool),
}

impl SettingValue {
    pub fn to_json(&self) -> Value {
        match self {
            SettingValue::Integer(n) => Value::from(*n),
            SettingValue::Text(s) => Value::from(s.clone()),
            SettingValue::Bool(b) => Value::from(*b),
        }
    }
}

impl Setting {
    /// The value to show for a step up (`+1`) or down (`-1`) from the current one, or
    /// `None` at the end of the range. For choices, moves through the list.
    pub fn stepped(&self, dir: i64) -> Option<SettingValue> {
        match (&self.kind, &self.value) {
            (SettingKind::Integer { min, max, step }, SettingValue::Integer(v)) => {
                // Land on the grid first, then step.
                let on_grid = min + ((v - min) / step) * step;
                let next = if dir > 0 {
                    if on_grid < *v {
                        on_grid + step
                    } else {
                        v + step
                    }
                } else if on_grid < *v {
                    on_grid
                } else {
                    v - step
                };
                (*min..=*max)
                    .contains(&next)
                    .then_some(SettingValue::Integer(next))
            }
            (SettingKind::IntegerChoice(list), SettingValue::Integer(v)) => {
                let pos = list.iter().position(|x| x == v)?;
                let next = pos as i64 + dir;
                list.get(usize::try_from(next).ok()?)
                    .map(|n| SettingValue::Integer(*n))
            }
            (SettingKind::StringChoice(list), SettingValue::Text(v)) => {
                let pos = list.iter().position(|x| x == v)?;
                let next = pos as i64 + dir;
                list.get(usize::try_from(next).ok()?)
                    .map(|s| SettingValue::Text(s.clone()))
            }
            _ => None,
        }
    }

    /// Clamps and snaps a typed number to what the setting allows.
    pub fn coerce(&self, n: i64) -> SettingValue {
        match &self.kind {
            SettingKind::Integer { min, max, step } => {
                let n = n.clamp(*min, *max);
                let snapped = min + ((n - min) + step / 2) / step * step;
                SettingValue::Integer(snapped.min(*max))
            }
            SettingKind::IntegerChoice(list) => SettingValue::Integer(
                list.iter()
                    .copied()
                    .min_by_key(|x| (x - n).abs())
                    .unwrap_or(n),
            ),
            _ => SettingValue::Integer(n),
        }
    }
}

/// Current values of all recognised settings, by key.
pub fn values(configuration: &str) -> BTreeMap<String, SettingValue> {
    parse(configuration)
        .into_iter()
        .map(|s| (s.key, s.value))
        .collect()
}

/// The settings a controller's configuration describes, in the driver's order. Empty
/// when there are none or the JSON doesn't parse. Entries of a type we don't know are
/// left out.
pub fn parse(configuration: &str) -> Vec<Setting> {
    if configuration.trim().is_empty() {
        return Vec::new();
    }
    let Ok(root) = serde_json::from_str::<Value>(configuration) else {
        return Vec::new();
    };
    let Some(schema) = root.get("schema").and_then(Value::as_object) else {
        return Vec::new();
    };
    let empty = Map::new();
    let values = root
        .get("configuration")
        .and_then(Value::as_object)
        .unwrap_or(&empty);

    let mut out: Vec<(i64, Setting)> = schema
        .iter()
        .filter_map(|(key, entry)| {
            let setting = parse_entry(key, entry, values.get(key))?;
            let order = entry
                .get("order")
                .and_then(Value::as_i64)
                .unwrap_or(i64::MAX);
            Some((order, setting))
        })
        .collect();
    out.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.key.cmp(&b.1.key)));
    out.into_iter().map(|(_, s)| s).collect()
}

fn parse_entry(key: &str, entry: &Value, current: Option<&Value>) -> Option<Setting> {
    let title = entry.get("title")?.as_str()?.to_owned();
    let ty = entry.get("type")?.as_str()?;
    let description = entry
        .get("description")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    let default = entry.get("default");
    let pick =
        |f: fn(&Value) -> Option<SettingValue>| current.and_then(f).or_else(|| default.and_then(f));
    let choices = entry.get("enum").and_then(Value::as_array);

    let (kind, value) = match ty {
        "integer" => {
            let value = pick(|v| v.as_i64().map(SettingValue::Integer))?;
            let kind = match choices {
                Some(list) => {
                    SettingKind::IntegerChoice(list.iter().filter_map(Value::as_i64).collect())
                }
                None => SettingKind::Integer {
                    min: entry
                        .get("minimum")
                        .and_then(Value::as_i64)
                        .unwrap_or(i64::from(i32::MIN)),
                    max: entry
                        .get("maximum")
                        .and_then(Value::as_i64)
                        .unwrap_or(i64::from(i32::MAX)),
                    step: entry
                        .get("multipleOf")
                        .and_then(Value::as_i64)
                        .filter(|s| *s > 0)
                        .unwrap_or(1),
                },
            };
            (kind, value)
        }
        "string" => {
            let value = pick(|v| v.as_str().map(|s| SettingValue::Text(s.to_owned())))?;
            let kind = match choices {
                Some(list) => SettingKind::StringChoice(
                    list.iter()
                        .filter_map(|v| v.as_str().map(str::to_owned))
                        .collect(),
                ),
                None => SettingKind::Text,
            };
            (kind, value)
        }
        "bool" | "boolean" => (
            SettingKind::Bool,
            pick(|v| v.as_bool().map(SettingValue::Bool))?,
        ),
        _ => return None,
    };

    Some(Setting {
        key: key.to_owned(),
        title,
        description,
        kind,
        value,
    })
}

/// The JSON to send for one changed setting: `{"key": value}`.
pub fn change_json(key: &str, value: &SettingValue) -> String {
    change_json_value(key, value.to_json())
}

/// [`change_json`] for a value already in JSON form.
pub fn change_json_value(key: &str, value: Value) -> String {
    let mut m = Map::new();
    m.insert(key.to_owned(), value);
    Value::Object(m).to_string()
}

/// `configuration` with `key` set to `value`, for backends that apply changes
/// themselves (the mock). Unchanged when the JSON doesn't parse or the key isn't in
/// the schema.
pub fn with_value(configuration: &str, key: &str, value: &Value) -> String {
    let Ok(mut root) = serde_json::from_str::<Value>(configuration) else {
        return configuration.to_owned();
    };
    if root.get("schema").and_then(|s| s.get(key)).is_none() {
        return configuration.to_owned();
    }
    if let Some(obj) = root.as_object_mut() {
        let config = obj
            .entry("configuration")
            .or_insert_with(|| Value::Object(Map::new()));
        if let Some(c) = config.as_object_mut() {
            c.insert(key.to_owned(), value.clone());
        }
    }
    root.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What the MX518 sends (OpenRGB fork, HID++ pointer settings).
    const MX518: &str = r#"{
        "schema": {
            "control": {"title": "Settings Source", "type": "string",
                        "enum": ["Onboard profile", "Software"], "default": "Onboard profile", "order": 0},
            "dpi": {"title": "DPI", "type": "integer", "minimum": 100, "maximum": 16000,
                    "multipleOf": 50, "default": 800, "order": 1},
            "report_rate": {"title": "Polling Rate (Hz)", "type": "integer",
                            "enum": [1000, 500, 250, 125], "default": 1000, "order": 2}
        },
        "configuration": {"control": "Onboard profile", "dpi": 1600, "report_rate": 1000}
    }"#;

    #[test]
    fn parses_in_order_with_current_values() {
        let s = parse(MX518);
        let keys: Vec<_> = s.iter().map(|s| s.key.as_str()).collect();
        assert_eq!(keys, ["control", "dpi", "report_rate"]);
        assert_eq!(
            s[1].kind,
            SettingKind::Integer {
                min: 100,
                max: 16000,
                step: 50
            }
        );
        assert_eq!(s[1].value, SettingValue::Integer(1600));
        assert_eq!(
            s[2].kind,
            SettingKind::IntegerChoice(vec![1000, 500, 250, 125])
        );
        assert_eq!(s[0].value, SettingValue::Text("Onboard profile".into()));
    }

    #[test]
    fn empty_or_bad_json_gives_nothing() {
        assert!(parse("").is_empty());
        assert!(parse("not json").is_empty());
        assert!(parse(r#"{"configuration": {}}"#).is_empty());
    }

    #[test]
    fn falls_back_to_default_and_skips_unknown_types() {
        let s = parse(
            r#"{"schema": {"a": {"title": "A", "type": "bool", "default": true},
                           "b": {"title": "B", "type": "object"}}}"#,
        );
        assert_eq!(s.len(), 1);
        assert_eq!(s[0].value, SettingValue::Bool(true));
    }

    #[test]
    fn steps_and_snaps() {
        let s = parse(MX518);
        let dpi = &s[1];
        assert_eq!(dpi.stepped(1), Some(SettingValue::Integer(1650)));
        assert_eq!(dpi.stepped(-1), Some(SettingValue::Integer(1550)));
        assert_eq!(dpi.coerce(1234), SettingValue::Integer(1250));
        assert_eq!(dpi.coerce(99_999), SettingValue::Integer(16000));
        assert_eq!(dpi.coerce(0), SettingValue::Integer(100));

        let rate = &s[2];
        assert_eq!(rate.stepped(1), Some(SettingValue::Integer(500)));
        assert_eq!(rate.stepped(-1), None);
        assert_eq!(rate.coerce(300), SettingValue::Integer(250));
    }

    #[test]
    fn steps_off_grid_values_onto_the_grid() {
        let mut dpi = parse(MX518).remove(1);
        dpi.value = SettingValue::Integer(1234);
        assert_eq!(dpi.stepped(1), Some(SettingValue::Integer(1250)));
        assert_eq!(dpi.stepped(-1), Some(SettingValue::Integer(1200)));
    }

    #[test]
    fn change_and_with_value() {
        assert_eq!(
            change_json("dpi", &SettingValue::Integer(800)),
            r#"{"dpi":800}"#
        );
        let updated = with_value(MX518, "dpi", &Value::from(3200));
        assert_eq!(parse(&updated)[1].value, SettingValue::Integer(3200));
        assert_eq!(with_value(MX518, "nope", &Value::from(1)), MX518);
    }
}
