//! Read-only discovery built from the registered schemas, including their local references.
use crate::manual::{near, terms};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

type Catalog = HashMap<String, Value>;

pub fn unknown<'a>(kind: &str, key: &str, keys: impl Iterator<Item = &'a String>) -> String {
    let mut hints: Vec<_> = keys.filter(|k| near(key, k)).collect();
    hints.sort();
    match hints.first() {
        Some(h) => format!("Unknown {kind} {key}. Did you mean {h}?"),
        None => format!("Unknown {kind} {key}. Use search or fields=*."),
    }
}

fn references(v: &Value, s: &Value, out: &mut Value) {
    match v {
        Value::Array(a) => {
            for item in a {
                references(item, s, out)
            }
        }
        Value::Object(m) => {
            for (k, x) in m {
                if k == "$ref" {
                    if let Some(key) = x.as_str().and_then(|r| r.strip_prefix("#/$defs/"))
                        && out["$defs"].get(key).is_none()
                        && let Some(def) = s["$defs"].get(key)
                    {
                        out["$defs"][key] = def.clone();
                        references(def, s, out);
                    }
                } else {
                    references(x, s, out)
                }
            }
        }
        _ => (),
    }
}

fn resolved(s: &Value, p: &Value) -> Value {
    let Some(def) = p["$ref"]
        .as_str()
        .and_then(|r| r.strip_prefix('#'))
        .and_then(|r| s.pointer(r))
    else {
        return p.clone();
    };
    let mut v = def.clone();
    if let Some(fields) = p.as_object() {
        for (k, val) in fields {
            if k != "$ref" {
                v[k] = val.clone()
            }
        }
    }
    v
}

pub fn select(def: &Value, fields: &str) -> Result<String, String> {
    let s = &def["inputSchema"];
    let props = s["properties"].as_object().ok_or("Missing tool schema")?;
    let mut out = json!({"tool":def["name"]});
    if let Some(r) = s.get("required") {
        out["required"] = r.clone();
    }
    if fields.trim() == "*" {
        out["fields"] = json!(props.keys().collect::<Vec<_>>());
        return Ok(out.to_string());
    }
    if fields.len() > 512 || fields.split(',').count() > 16 {
        return Err("Request 1–16 comma-separated fields, or *".into());
    }
    for item in fields.split(',').map(str::trim) {
        let (key, choice) = match item.split_once('=') {
            Some((k, c)) => (k.trim(), Some(c.trim())),
            None => (item, None),
        };
        if key.is_empty() || out["fields"].get(key).is_some() {
            return Err("Use nonempty, distinct field names".into());
        }
        let p = props
            .get(key)
            .ok_or_else(|| unknown("field", key, props.keys()))?;
        let mut v = resolved(s, p);
        if let Some(c) = choice {
            let choices = v["enum"]
                .as_array()
                .ok_or_else(|| format!("{key} has no listed choices"))?;
            if !choices.iter().any(|x| x == c) {
                return Err(format!("Unknown {key} value. Choices: {}", v["enum"]));
            }
            let help = v["description"].as_str().and_then(|d| {
                d.split(" | ")
                    .find_map(|part| part.strip_prefix(&format!("{c}: ")))
            });
            v = json!({"value":c,"help":help.or_else(||v["description"].as_str()).unwrap_or("Allowed value.")});
        }
        references(&v, s, &mut out);
        out["fields"][key] = v;
    }
    Ok(out.to_string())
}

fn has_word(text: &str, word: &str) -> bool {
    text.split(|c: char| !c.is_alphanumeric()).any(|part| {
        part.eq_ignore_ascii_case(word)
            || (part.len().min(word.len()) >= 4
                && (part
                    .strip_suffix('s')
                    .is_some_and(|p| p.eq_ignore_ascii_case(word))
                    || word
                        .strip_suffix('s')
                        .is_some_and(|w| w.eq_ignore_ascii_case(part))))
    })
}

pub fn search(defs: &Catalog, query: &str) -> Result<String, String> {
    if query.len() > 256 {
        return Err("Search accepts up to 256 bytes".into());
    }
    if crate::tools::retired(&query.trim().to_ascii_lowercase()) {
        return Ok(json!({"matches":0,"hits":[],"unavailable":true}).to_string());
    }
    let words = terms(query);
    if !(1..=12).contains(&words.len()) {
        return Err("Search needs 1–12 keywords".into());
    }
    let mut hits = Vec::new();
    for (name, def) in defs {
        let schema = &def["inputSchema"];
        let mut score = 0;
        let mut matched = HashSet::new();
        let desc = def["description"].as_str().unwrap_or("").to_lowercase();
        for word in &words {
            let mut weight = if name == word {
                100
            } else if has_word(name, word) {
                45
            } else if has_word(&desc, word) {
                6
            } else {
                0
            };
            if let Some(props) = schema["properties"].as_object() {
                for (k, p) in props {
                    let val = resolved(schema, p);
                    let choices = val["enum"].as_array();
                    let n = if k == word {
                        30
                    } else if has_word(k, word) {
                        18
                    } else if choices.is_some_and(|a| a.iter().any(|v| v == word)) {
                        24
                    } else if val["description"]
                        .as_str()
                        .is_some_and(|d| has_word(d, word))
                    {
                        2
                    } else {
                        0
                    };
                    if n >= 18 {
                        matched.insert(k);
                    }
                    weight = weight.max(n);
                }
            }
            if weight == 0 {
                score = 0;
                break;
            }
            score += weight;
        }
        if score > 0 {
            let mut keys = matched.into_iter().collect::<Vec<_>>();
            keys.sort();
            hits.push((-score, name, keys));
        }
    }
    hits.sort();
    let results = hits
        .iter()
        .take(5)
        .map(
            |(_, name, keys)| json!({"tool":name,"fields":keys.iter().take(6).collect::<Vec<_>>()}),
        )
        .collect::<Vec<_>>();
    Ok(json!({"matches":hits.len(),"hits":results}).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn nested_refs_and_choices() {
        let d = json!({"name":"toy","inputSchema":{"required":["id"],"properties":{"id":{"$ref":"#/$defs/Code","default":"x"},"values":{"items":{"$ref":"#/$defs/List"}}},"$defs":{"Code":{"enum":["x","y"],"description":"x: first | y: second"},"List":{"items":{"$ref":"#/$defs/List"}}}}});
        let v: Value = serde_json::from_str(&select(&d, "id=y,values").unwrap()).unwrap();
        assert_eq!(v["fields"]["id"]["help"], "second");
        assert_eq!(v["required"][0], "id");
        assert!(v["$defs"]["List"].is_object());
        assert!(v["$defs"].get("Code").is_none());
        for fields in ["id=z", "id,id", "id,", "values=x", "missing"] {
            assert!(select(&d, fields).is_err());
        }
    }
}
