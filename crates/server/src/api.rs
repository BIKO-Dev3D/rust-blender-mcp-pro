//! Offline API search by declaration. No code from queries or documentation is executed.
use crate::manual::{excerpt, near, read_archive, terms, tokens};
use anyhow::{Context, Result, ensure};
use bmcp_proto::InspectArgs;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

static API: OnceLock<Result<Catalog, String>> = OnceLock::new();
#[derive(Default)]
struct Catalog {
    files: Vec<String>,
    entries: Vec<Entry>,
    names: HashMap<String, Vec<usize>>,
    words: HashMap<String, Vec<usize>>,
}
struct Entry {
    file: usize,
    line: usize,
    kind: String,
    symbol: String,
    signature: String,
    body: String,
}
fn declaration(line: &str) -> Option<(&str, &str)> {
    let (kind, value) = line.trim().strip_prefix(".. ")?.split_once("::")?;
    let kind = kind.strip_prefix("py:").unwrap_or(kind);
    if !matches!(
        kind,
        "module"
            | "currentmodule"
            | "function"
            | "class"
            | "method"
            | "attribute"
            | "data"
            | "classmethod"
            | "staticmethod"
            | "exception"
            | "property"
            | "classattribute"
    ) {
        return None;
    }
    let value = value.trim();
    (!value.is_empty()).then_some((kind, value))
}
fn join(owner: &str, member: &str) -> String {
    if owner.is_empty()
        || member.starts_with("bpy.")
        || owner == member
        || owner.ends_with(&format!(".{member}"))
    {
        return if owner.ends_with(&format!(".{member}")) {
            owner.into()
        } else {
            member.into()
        };
    }
    format!("{owner}.{member}")
}
fn alias(symbol: &str) -> Option<String> {
    if let Some(prop) = symbol.strip_prefix("bpy.types.Context.") {
        return Some(format!("bpy.context.{prop}"));
    }
    if let Some(prop) = symbol.strip_prefix("bpy.types.BlendData.") {
        return Some(format!("bpy.data.{prop}"));
    }
    if let Some(rest) = symbol.strip_prefix("bpy.types.BlendData")
        && let Some((collection, member)) = rest.split_once('.')
        && !collection.is_empty()
    {
        let mut name = String::new();
        for (i, c) in collection.chars().enumerate() {
            if i > 0 && c.is_uppercase() {
                name.push('_');
            }
            name.push(c.to_ascii_lowercase());
        }
        return Some(format!("bpy.data.{name}.{member}"));
    }
    None
}
fn heading(text: &str) -> bool {
    let Some(c) = text.chars().next() else {
        return false;
    };
    text.len() >= 3 && "=-+~^#*".contains(c) && text.chars().all(|d| d == c)
}
fn parts(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars() {
        if c.is_uppercase() {
            out.push(' ');
        }
        out.push(c.to_ascii_lowercase());
    }
    out
}
fn singular(w: &str) -> &str {
    if w.len() > 4 && !w.ends_with("ss") && !w.ends_with("us") {
        w.strip_suffix('s').unwrap_or(w)
    } else {
        w
    }
}
impl Catalog {
    fn load() -> Result<Self> {
        let mut db = Self::default();
        read_archive("blender-api.zip", |path, text| db.add(path, text))?;
        ensure!(!db.entries.is_empty(), "No API declarations found");
        Ok(db)
    }
    fn add(&mut self, path: &str, text: &str) {
        let file = self.files.len();
        self.files.push(path.to_owned());
        let stem = path.trim_end_matches(".rst");
        let mut module = stem.to_owned();
        let mut owner = String::new();
        let lines: Vec<_> = text.lines().collect();
        let mut i = 0;
        while i < lines.len() {
            let start = i;
            let line = lines[i];
            i += 1;
            let (kind, symbol, signature) = if let Some((kind, decl)) = declaration(line) {
                let raw = decl.split(['(', ' ', '[']).next().unwrap_or("");
                if kind == "module" || kind == "currentmodule" {
                    module = raw.into();
                    owner.clear();
                }
                let sym = if matches!(kind, "module" | "currentmodule") {
                    module.clone()
                } else {
                    let parent = if !owner.is_empty()
                        && line.starts_with(char::is_whitespace)
                        && !matches!(kind, "class" | "exception")
                    {
                        &owner
                    } else {
                        &module
                    };
                    join(parent, raw)
                };
                if matches!(kind, "class" | "exception") {
                    owner = sym.clone();
                }
                let signature = format!("{}{}", sym, &decl[raw.len()..]);
                (kind, sym, signature)
            } else if !line.trim().is_empty()
                && !heading(line.trim())
                && lines.get(i).is_some_and(|s| heading(s.trim()))
            {
                i += 1;
                ("guide", stem.to_owned(), line.trim().to_owned())
            } else if start == 0 {
                ("guide", stem.to_owned(), stem.to_owned())
            } else {
                continue;
            };
            while i < lines.len() && declaration(lines[i]).is_none() {
                if !lines[i].trim().is_empty()
                    && !heading(lines[i].trim())
                    && lines.get(i + 1).is_some_and(|s| heading(s.trim()))
                {
                    break;
                }
                i += 1;
            }
            let body = lines[start + 1..i].join("\n").trim().to_owned();
            if kind == "currentmodule" || kind == "guide" && body.is_empty() {
                continue;
            }
            let id = self.entries.len();
            let alt = alias(&symbol);
            if kind != "guide" {
                let canonical = symbol.to_lowercase();
                if self.names.get(&canonical).is_some_and(|ids| {
                    ids.iter().any(|&i| {
                        let old = &self.entries[i];
                        old.signature == signature && old.kind == kind && old.body == body
                    })
                }) {
                    continue;
                }
                let mut keys = vec![canonical.clone()];
                if let Some(v) = &alt {
                    keys.push(v.to_lowercase());
                }
                for (pos, _) in canonical.match_indices('.') {
                    keys.push(canonical[pos + 1..].into());
                }
                keys.sort_unstable();
                keys.dedup();
                for k in keys {
                    self.names.entry(k).or_default().push(id);
                }
            }
            let split = parts(&symbol);
            let words = tokens(&signature)
                .chain(tokens(&split))
                .chain(tokens(&symbol))
                .chain(tokens(&body))
                .chain(tokens(alt.as_deref().unwrap_or("")))
                .map(|w| singular(&w).to_owned())
                .collect::<HashSet<_>>();
            for word in words {
                self.words.entry(word).or_default().push(id);
            }
            self.entries.push(Entry {
                file,
                line: start + 1,
                kind: kind.into(),
                symbol,
                signature,
                body,
            });
        }
    }
    fn rank(&self, input: &str) -> (Vec<usize>, Vec<String>, &'static str) {
        let original = input.trim().trim_matches('`').trim_end_matches("()").trim();
        let q = original.to_lowercase();
        let mut notes = Vec::new();
        if let Some(ids) = self.names.get(&q) {
            let mut hits = ids.clone();
            let mut signatures = HashSet::new();
            hits.retain(|&id| signatures.insert(&self.entries[id].signature));
            hits.sort_by_key(|&id| {
                let name = &self.entries[id].symbol;
                (!name.eq_ignore_ascii_case(&q), !name.ends_with(original))
            });
            return (hits, notes, "symbol");
        }
        // Only correct the final member inside a known namespace. Never silently
        // substitute a different owner for a qualified Blender identifier.
        if q.contains('.')
            && q.chars()
                .all(|c| c.is_alphanumeric() || matches!(c, '.' | '_'))
        {
            let (prefix, last) = q.rsplit_once('.').unwrap();
            let mut candidates = self
                .names
                .keys()
                .filter(|k| {
                    k.rsplit_once('.')
                        .is_some_and(|(p, n)| p == prefix && near(last, n))
                })
                .collect::<Vec<_>>();
            candidates.sort_unstable();
            if !candidates.is_empty() {
                let mut ids = Vec::new();
                for k in candidates.into_iter().take(6) {
                    notes.push(k.clone());
                    ids.extend_from_slice(&self.names[k]);
                }
                return (ids, notes, "suggestion");
            }
            return (vec![], notes, "symbol");
        }
        let mut query = terms(&q);
        if query.is_empty() {
            query = tokens(&q).collect();
        }
        if query.len() > 1 && query.first().is_some_and(|w| w == "get") {
            query.remove(0);
        }
        let literal = query.join("_");
        for w in &mut query {
            *w = singular(w).to_owned();
        }
        let mut lists = vec![];
        for w in &mut query {
            if !self.words.contains_key(w) {
                if let Some(k) = self
                    .words
                    .keys()
                    .filter(|k| near(w, k))
                    .max_by_key(|k| (self.words[*k].len(), std::cmp::Reverse(*k)))
                {
                    notes.push(format!("{w} → {k}"));
                    *w = k.clone();
                } else {
                    return (vec![], notes, "keywords");
                }
            }
            lists.push(&self.words[w.as_str()]);
        }
        lists.sort_by_key(|v| v.len());
        let Some((first, rest)) = lists.split_first() else {
            return (vec![], notes, "keywords");
        };
        let phrase = query.join("_");
        let mut scored = vec![];
        for &id in first.iter() {
            if !rest.iter().all(|v| v.binary_search(&id).is_ok()) {
                continue;
            }
            let e = &self.entries[id];
            let name = e.symbol.to_lowercase();
            let member = name.rsplit('.').next().unwrap_or("");
            let sig = e.signature.to_lowercase();
            let mut score = if member == literal {
                155
            } else if member == phrase {
                120
            } else if member.contains(&phrase) {
                65
            } else {
                0
            };
            for w in &query {
                score += if member == w {
                    45
                } else if member.contains(w) {
                    25
                } else if name.contains(w) {
                    16
                } else if sig.contains(w) {
                    8
                } else {
                    0
                };
            }
            let owner = name.rsplit('.').nth(1).unwrap_or("");
            // Prefer a complete type + member phrase over a partial property name.
            let qualified = parts(e.symbol.rsplit('.').nth(1).unwrap_or(""));
            if tokens(&qualified)
                .chain(tokens(member))
                .map(|w| singular(&w).to_owned())
                .eq(query.iter().cloned())
            {
                score += 200;
            }
            let member_words = tokens(member)
                .map(|w| singular(&w).to_string())
                .collect::<HashSet<_>>();
            let owner_words = tokens(&qualified).collect::<HashSet<_>>();
            for w in &query {
                if owner == w {
                    score += 65;
                }
                if member_words.contains(w) {
                    score += 12;
                }
            }
            if query
                .iter()
                .all(|w| member_words.contains(w) || owner_words.contains(w))
            {
                score += 35;
                score -=
                    4 * (member_words.len() + owner_words.len()).saturating_sub(query.len()) as i32;
            }
            if e.kind == "guide" {
                score -= 8;
            }
            if e.body
                .lines()
                .next()
                .unwrap_or("")
                .to_lowercase()
                .contains(&query.join(" "))
            {
                score += 38;
            }
            scored.push((-score, id));
        }
        scored.sort_unstable();
        (
            scored.into_iter().map(|(_, i)| i).collect(),
            notes,
            "keywords",
        )
    }
    fn query(&self, a: &InspectArgs) -> Result<Value> {
        let q = a.query.trim();
        let limit = a.limit.unwrap_or(4);
        let context = a.context.unwrap_or(0);
        ensure!(
            q.len() <= 512 && tokens(q).next().is_some() && tokens(q).count() <= 32,
            "API search needs 1..32 words up to 512 bytes"
        );
        ensure!(
            (1..=20).contains(&limit) && context <= 3,
            "limit 1..20 and context 0..3"
        );
        let (ids, notes, mode) = self.rank(q);
        let mut result = json!({"source":"Blender Authors · local API snapshot · https://docs.blender.org/api/current/","files":self.files.len(),"matches":ids.len(),"mode":mode});
        if !notes.is_empty() {
            result["suggestions"] = json!(notes);
        }
        if mode == "symbol" && ids.len() > 1 {
            result["ambiguous"] = json!(true);
        }
        if ids.is_empty() {
            result["hint"] =
                json!("Try keywords without dots, or action=docs for the live Blender API.");
        }
        let item = |e: &Entry, i: usize| json!({"index":i,"symbol":e.symbol,"kind":e.kind,"path":self.files[e.file],"line":e.line});
        if let Some(i) = a.index {
            let e = &self.entries[*ids.get(i).context("API hit index out of range")?];
            let text = format!("{}\n{}", e.signature, e.body);
            ensure!(a.start < text.chars().count(), "offset outside declaration");
            let mut chars = text.chars().skip(a.start);
            let mut hit = item(e, i);
            hit["text"] = json!(chars.by_ref().take(3500).collect::<String>());
            if chars.next().is_some() {
                result["next_start"] = json!(a.start + 3500);
            }
            result["hit"] = hit;
            return Ok(result);
        }
        let mut hits = vec![];
        for (i, &id) in ids.iter().enumerate().skip(a.start).take(limit) {
            let e = &self.entries[id];
            let mut hit = item(e, i);
            if e.signature != e.symbol {
                hit["signature"] = json!(excerpt(&e.signature, 340));
                if e.signature.chars().count() > 340 {
                    hit["truncated"] = json!(true);
                }
            }
            let lines = e
                .body
                .lines()
                .map(str::trim)
                .filter(|s| !s.is_empty() && !s.starts_with(".."))
                .take(1 + context)
                .collect::<Vec<_>>()
                .join(" ");
            hit["text"] = json!(excerpt(&lines, 170 + context * 110));
            hits.push(hit);
        }
        if a.start.saturating_add(hits.len()) < ids.len() {
            result["next_start"] = json!(a.start + hits.len());
        }
        result["hits"] = json!(hits);
        Ok(result)
    }
}
pub fn search(a: &InspectArgs) -> Result<Value> {
    let db = API
        .get_or_init(|| Catalog::load().map_err(|e| format!("{e:#}")))
        .as_ref()
        .map_err(|e| anyhow::anyhow!("{e}"))?;
    db.query(a)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn owner_and_arguments() {
        let mut db = Catalog::default();
        for ty in ["Scene", "Object"] {
            db.add(&format!("bpy.types.{ty}.rst"),&format!(".. currentmodule:: bpy.types\n.. class:: {ty}(ID)\n   .. method:: ray_cast(origin)\n      Cast a ray\n      :param origin: Start\n   .. method:: other()\n      Separate method"));
        }
        assert_eq!(db.rank("ray_cast").0.len(), 2);
        let args = InspectArgs {
            query: "Object.ray_cast()".into(),
            index: Some(0),
            ..Default::default()
        };
        let r = db.query(&args).unwrap();
        let text = r["hit"]["text"].as_str().unwrap();
        assert!(text.contains(":param origin:") && !text.contains("other"));
        assert_eq!(db.rank("Object.ray_cats").2, "suggestion");
        assert!(db.rank("Unknown.ray_cast").0.is_empty());
    }
    #[test]
    fn paths() {
        assert_eq!(
            alias("bpy.types.BlendDataObjects.new").as_deref(),
            Some("bpy.data.objects.new")
        );
        assert_eq!(
            alias("bpy.types.Context.scene").as_deref(),
            Some("bpy.context.scene")
        );
    }
}
