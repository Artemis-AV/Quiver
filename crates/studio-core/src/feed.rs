//! Scoreboard data feeds (ScoreSight's HTTP feed, or other XML/JSON), as an
//! alternative to the built-in reader.
//!
//! ScoreSight's feed looks like
//!   `<data><result name="Home Score" result="33" result_state="SameNoChange"/></data>`
//! and becomes fields by name. Other XML becomes path-named fields
//! ("scoreboard/home/score", "scoreboard/clock@running"), and any element with
//! a name or id attribute also gets a field under that name.

use serde::Serialize;
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct FeedValue {
    pub value: String,
    pub state: String,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct FeedDoc {
    pub format: &'static str,
    pub fields: BTreeMap<String, FeedValue>,
}

/// ScoreSight marks each reading; skip the ones it couldn't read cleanly.
pub fn usable_state(state: &str) -> bool {
    !state.to_ascii_lowercase().contains("fail")
}

const NAME_ATTRS: [&str; 5] = ["name", "id", "key", "field", "label"];
const VALUE_ATTRS: [&str; 4] = ["result", "value", "text", "val"];

pub fn parse_feed(body: &str) -> Result<FeedDoc, String> {
    let t = body.trim_start_matches('\u{feff}').trim();
    if t.starts_with('{') || t.starts_with('[') {
        let v: serde_json::Value = serde_json::from_str(t).map_err(|e| format!("not valid JSON: {e}"))?;
        return Ok(flatten_json(&v));
    }
    let doc = roxmltree::Document::parse(t).map_err(|e| format!("not valid XML: {e}"))?;
    Ok(flatten_xml(doc.root_element()))
}

fn text_of(n: roxmltree::Node) -> String {
    n.children().filter(|c| c.is_text()).filter_map(|c| c.text()).collect::<String>()
}

fn flatten_xml(root: roxmltree::Node) -> FeedDoc {
    let mut fields = BTreeMap::new();
    let mut set = |fields: &mut BTreeMap<String, FeedValue>, key: &str, value: &str, state: &str| {
        if !key.is_empty() && !fields.contains_key(key) {
            fields.insert(key.to_string(), FeedValue { value: value.to_string(), state: state.to_string() });
        }
    };
    let elements: Vec<_> = root.children().filter(|c| c.is_element()).collect();
    let scoresight = !elements.is_empty()
        && elements
            .iter()
            .all(|c| c.tag_name().name() == "result" && c.has_attribute("name") && c.has_attribute("result"));
    if scoresight {
        for r in elements {
            set(&mut fields, r.attribute("name").unwrap_or(""), r.attribute("result").unwrap_or(""), r.attribute("result_state").unwrap_or(""));
        }
        return FeedDoc { format: "scoresight", fields };
    }
    fn walk(
        el: roxmltree::Node,
        path: String,
        fields: &mut BTreeMap<String, FeedValue>,
        set: &mut dyn FnMut(&mut BTreeMap<String, FeedValue>, &str, &str, &str),
    ) {
        let kids: Vec<_> = el.children().filter(|c| c.is_element()).collect();
        let text = text_of(el).trim().to_string();
        if kids.is_empty() {
            set(fields, &path, &text, "");
        }
        for a in el.attributes() {
            set(fields, &format!("{path}@{}", a.name()), a.value(), "");
        }
        if let Some(name) = NAME_ATTRS.iter().filter_map(|a| el.attribute(*a)).map(str::trim).find(|v| !v.is_empty()) {
            let state = el.attribute("state").or(el.attribute("result_state")).unwrap_or("");
            if let Some(value) = VALUE_ATTRS.iter().find_map(|a| el.attribute(*a)) {
                set(fields, name, value, state);
            } else if kids.is_empty() {
                set(fields, name, &text, state);
            }
        }
        let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
        for c in &kids {
            *counts.entry(c.tag_name().name()).or_default() += 1;
        }
        let mut seen: BTreeMap<&str, usize> = BTreeMap::new();
        for c in kids {
            let name = c.tag_name().name();
            let n = {
                let e = seen.entry(name).or_default();
                *e += 1;
                *e
            };
            let p = if counts[name] > 1 { format!("{path}/{name}[{n}]") } else { format!("{path}/{name}") };
            walk(c, p, fields, set);
        }
    }
    walk(root, root.tag_name().name().to_string(), &mut fields, &mut set);
    FeedDoc { format: "xml", fields }
}

fn scalar(v: &serde_json::Value) -> String {
    match v {
        serde_json::Value::Null => String::new(),
        serde_json::Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

fn flatten_json(data: &serde_json::Value) -> FeedDoc {
    let mut fields = BTreeMap::new();
    // ScoreSight's /json is [{ name, text, state, rect }].
    if let Some(items) = data.as_array() {
        let named = !items.is_empty()
            && items.iter().all(|d| d.get("name").is_some() && (d.get("text").is_some() || d.get("value").is_some()));
        if named {
            for d in items {
                let name = scalar(&d["name"]);
                let value = d.get("text").or(d.get("value")).map(scalar).unwrap_or_default();
                let state = d.get("state").map(scalar).unwrap_or_default();
                fields.entry(name).or_insert(FeedValue { value, state });
            }
            let format = if items.iter().any(|d| d.get("rect").is_some()) { "scoresight" } else { "json" };
            return FeedDoc { format, fields };
        }
    }
    fn walk(v: &serde_json::Value, p: String, fields: &mut BTreeMap<String, FeedValue>) {
        match v {
            serde_json::Value::Array(a) => {
                for (i, x) in a.iter().enumerate() {
                    walk(x, if p.is_empty() { format!("[{}]", i + 1) } else { format!("{p}[{}]", i + 1) }, fields);
                }
            }
            serde_json::Value::Object(o) => {
                for (k, x) in o {
                    walk(x, if p.is_empty() { k.clone() } else { format!("{p}.{k}") }, fields);
                }
            }
            other => {
                fields.entry(p).or_insert(FeedValue { value: scalar(other), state: String::new() });
            }
        }
    }
    walk(data, String::new(), &mut fields);
    FeedDoc { format: "json", fields }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCORESIGHT: &str = r#"<?xml version="1.0"?>
<data><result name="Home Score" result="33" result_state="SameNoChange" x="1"/>
<result name="Away Score" result="59" result_state="Success"/>
<result name="Time" result="5:58" result_state="Success"/>
<result name="Period" result="3" result_state="Success"/></data>"#;

    #[test]
    fn scoresight_xml_fields_by_name() {
        let d = parse_feed(SCORESIGHT).unwrap();
        assert_eq!(d.format, "scoresight");
        assert_eq!(d.fields["Home Score"].value, "33");
        assert_eq!(d.fields["Home Score"].state, "SameNoChange");
        assert_eq!(d.fields["Time"].value, "5:58");
        assert!(usable_state("SameNoChange"));
        assert!(!usable_state("FailedFilter"));
    }

    #[test]
    fn other_xml_becomes_path_fields_plus_named_fields() {
        let d = parse_feed(r#"<sb><home><score>12</score></home><away score="9"/><clock running="1">4:00</clock><field name="Shot Clock">14</field><p>1</p><p>2</p></sb>"#).unwrap();
        assert_eq!(d.format, "xml");
        assert_eq!(d.fields["sb/home/score"].value, "12");
        assert_eq!(d.fields["sb/away@score"].value, "9");
        assert_eq!(d.fields["sb/clock"].value, "4:00");
        assert_eq!(d.fields["sb/clock@running"].value, "1");
        assert_eq!(d.fields["Shot Clock"].value, "14");
        assert_eq!(d.fields["sb/p[2]"].value, "2");
    }

    #[test]
    fn json_feeds() {
        let d = parse_feed(r#"[{"name":"Home Score","text":"40","state":"Success","rect":[1,2,3,4]}]"#).unwrap();
        assert_eq!(d.format, "scoresight");
        assert_eq!(d.fields["Home Score"].value, "40");
        let d = parse_feed(r#"{"home":{"score":12},"clock":"4:00","list":[1,2]}"#).unwrap();
        assert_eq!(d.fields["home.score"].value, "12");
        assert_eq!(d.fields["list[2]"].value, "2");
        assert!(parse_feed("<a><b></a>").is_err());
        assert!(parse_feed("{oops").is_err());
    }
}
