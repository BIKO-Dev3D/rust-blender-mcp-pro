//! Offline search. The server reads a local RST archive once on demand.
//! No files are extracted and no Blender process is started.
use anyhow::{Context, Result, ensure};
use bmcp_proto::InspectArgs;
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet},
    fs::File,
    io::Read,
    sync::OnceLock,
};
use zip::ZipArchive;
const CREDIT: &str = "Blender Documentation Team · https://docs.blender.org/manual/en/dev/ · CC BY-SA 4.0 except as noted in copyright.rst · excerpts reformatted";
static LIBRARY: OnceLock<Result<Library, String>> = OnceLock::new();
struct Paragraph {
    section: usize,
    line: usize,
    text: String,
}
struct Section {
    file: usize,
    title: String,
    first: usize,
}
#[derive(Default)]
struct Library {
    files: Vec<String>,
    sections: Vec<Section>,
    rows: Vec<Paragraph>,
    postings: HashMap<String, Vec<u32>>,
}
pub(super) fn tokens(text: &str) -> impl Iterator<Item = String> + '_ {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
}
pub(super) fn terms(text: &str) -> Vec<String> {
    tokens(text)
        .filter(|w| {
            !matches!(
                w.as_str(),
                "the"
                    | "a"
                    | "an"
                    | "how"
                    | "to"
                    | "for"
                    | "of"
                    | "is"
                    | "do"
                    | "i"
                    | "in"
                    | "on"
                    | "with"
                    | "and"
                    | "can"
                    | "what"
                    | "blender"
                    | "where"
            )
        })
        .collect()
}
fn rule(s: &str) -> Option<char> {
    let first = s.chars().next()?;
    (s.len() >= 3 && "=-~^#*+\"'.".contains(first) && s.chars().all(|c| c == first))
        .then_some(first)
}
fn clean(s: &str) -> String {
    s.replace(['*', '`'], "")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}
pub(super) fn excerpt(s: &str, cap: usize) -> String {
    let mut chars = s.chars();
    let mut out: String = chars.by_ref().take(cap).collect();
    if chars.next().is_some() {
        out.push('…');
    }
    out
}
// Restrict corrections to one insertion, deletion, substitution or adjacent
// transposition. Short identifiers such as UV and IK must remain exact.
pub(super) fn near(a: &str, b: &str) -> bool {
    if !(5..=32).contains(&a.len())
        || !a.is_ascii()
        || !b.is_ascii()
        || a.len().abs_diff(b.len()) > 1
    {
        return false;
    }
    let (a, b) = if a.len() <= b.len() {
        (a.as_bytes(), b.as_bytes())
    } else {
        (b.as_bytes(), a.as_bytes())
    };
    let i = a.iter().zip(b).take_while(|(x, y)| x == y).count();
    if i == a.len() {
        return true;
    }
    if a.len() != b.len() {
        return a[i..] == b[i + 1..];
    }
    a[i + 1..] == b[i + 1..]
        || (i + 1 < a.len() && a[i] == b[i + 1] && a[i + 1] == b[i] && a[i + 2..] == b[i + 2..])
}
fn forms(word: &str) -> Vec<String> {
    let mut out = vec![word.to_owned()];
    let group: &[&str] = match word {
        "bake" | "baked" | "baking" => &["bake", "baked", "baking"],
        "paint" | "painting" => &["paint", "painting"],
        "denoise" | "denoising" => &["denoise", "denoising"],
        "unwrap" | "unwrapping" | "unwrapped" => &["unwrap", "unwrapping", "unwrapped"],
        "stretch" | "stretched" | "stretching" => &["stretch", "stretched", "stretching"],
        "body" | "bodies" => &["body", "bodies"],
        "uv" | "uvs" => &["uv", "uvs"],
        _ => &[],
    };
    out.extend(group.iter().map(|s| s.to_string()));
    if word.len() > 3 && !word.ends_with("ss") {
        if let Some(base) = word.strip_suffix('s') {
            out.push(base.to_owned());
        } else {
            out.push(format!("{word}s"));
        }
    }
    out.sort();
    out.dedup();
    out
}
fn snippet(text: &str, cap: usize, words: &[String]) -> String {
    if text.len() <= cap {
        return text.to_owned();
    }
    let lower = text.to_lowercase();
    let mut matches: Vec<_> = words
        .iter()
        .flat_map(|w| forms(w))
        .filter_map(|w| lower.find(&w).map(|p| lower[..p].chars().count()))
        .collect();
    matches.sort_unstable();
    let start = match matches.as_slice() {
        [] => 0,
        [first, ..] if matches.last().unwrap() - first < cap - 30 => first.saturating_sub(15),
        _ => matches.last().unwrap().saturating_sub(cap / 2),
    };
    let start = start.min(text.chars().count().saturating_sub(cap));
    let start = text
        .chars()
        .take(start)
        .enumerate()
        .filter(|(_, c)| c.is_whitespace())
        .last()
        .map_or(0, |(i, _)| i + 1);
    if start < 25 {
        return excerpt(text, cap);
    }
    format!(
        "…{}",
        excerpt(
            &text.chars().skip(start).take(cap + 1).collect::<String>(),
            cap
        )
    )
}
pub(super) fn read_archive(file: &str, mut add: impl FnMut(&str, &str)) -> Result<()> {
    let path = std::env::current_exe()?.with_file_name(file);
    let mut archive = ZipArchive::new(
        File::open(&path)
            .with_context(|| format!("Place {file} beside the MCP server and restart it"))?,
    )?;
    let mut total = 0usize;
    ensure!(
        archive.len() <= 25000,
        "documentation archive exceeds file budget"
    );
    for j in 0..archive.len() {
        let f = archive.by_index(j)?;
        if !f.name().ends_with(".rst") {
            continue;
        }
        let name = f.name().to_owned();
        ensure!(
            f.enclosed_name().is_some() && f.size() <= 2_000_000,
            "invalid documentation entry"
        );
        let mut text = String::new();
        f.take(2_000_001)
            .read_to_string(&mut text)
            .with_context(|| format!("reading {name}"))?;
        total += text.len();
        ensure!(
            text.len() <= 2_000_000 && total <= 64_000_000,
            "documentation exceeds size budget"
        );
        add(&name, &text);
    }
    Ok(())
}
impl Library {
    fn load() -> Result<Self> {
        let mut db = Self::default();
        read_archive("blender-manual.zip", |name, text| db.add(name, text))?;
        ensure!(!db.rows.is_empty(), "no manual text found");
        Ok(db)
    }
    fn add(&mut self, path: &str, text: &str) {
        let file = self.files.len();
        self.files.push(path.to_owned());
        let lines: Vec<_> = text.lines().map(str::trim).collect();
        let mut marks = Vec::new();
        let mut titles = Vec::new();
        let mut i = 0;
        let mut section = None;
        while i < lines.len() {
            let s = lines[i];
            if s.is_empty() || rule(s).is_some() || s.starts_with(".. _") || s == ":orphan:" {
                i += 1;
                continue;
            }
            if let Some(mark) = lines.get(i + 1).and_then(|v| rule(v)) {
                if !marks.contains(&mark) {
                    marks.push(mark);
                }
                let level = marks.iter().position(|m| *m == mark).unwrap();
                titles.truncate(level);
                titles.push(clean(s));
                section = None;
                i += 2;
                continue;
            }
            let start = i;
            while i < lines.len()
                && !lines[i].is_empty()
                && rule(lines[i]).is_none()
                && (i == start || lines.get(i + 1).and_then(|s| rule(s)).is_none())
            {
                i += 1;
            }
            let body = clean(&lines[start..i].join(" "));
            if body.is_empty() {
                continue;
            }
            let id = *section.get_or_insert_with(|| {
                let id = self.sections.len();
                self.sections.push(Section {
                    file,
                    title: titles.join(" > "),
                    first: self.rows.len(),
                });
                id
            });
            let row = self.rows.len() as u32;
            let keys = tokens(path.trim_end_matches(".rst"))
                .chain(tokens(&self.sections[id].title))
                .chain(tokens(&body))
                .collect::<HashSet<_>>();
            for word in keys {
                self.postings.entry(word).or_default().push(row);
            }
            self.rows.push(Paragraph {
                section: id,
                line: start + 1,
                text: body,
            });
        }
    }
    fn rank(&self, query: &str) -> (Vec<(u32, i32)>, Vec<String>, Vec<String>) {
        let mut words = terms(query);
        if words.is_empty() {
            words = tokens(query).collect();
        }
        let mut changes = Vec::new();
        for i in 0..words.len() {
            let w = &words[i];
            if forms(w).iter().any(|f| self.postings.contains_key(f)) {
                continue;
            }
            let context = words
                .iter()
                .filter_map(|s| self.postings.get(s))
                .min_by_key(|v| v.len());
            let candidate =
                self.postings
                    .iter()
                    .filter(|(k, _)| near(w, k))
                    .max_by_key(|(k, ids)| {
                        let common = context.map_or(0, |c| {
                            ids.iter().filter(|id| c.binary_search(id).is_ok()).count()
                        });
                        (common, ids.len(), std::cmp::Reverse(*k))
                    });
            if let Some((corrected, _)) = candidate {
                changes.push(format!("{w} → {corrected}"));
                words[i] = corrected.clone();
            }
        }
        let mut hits = self.find(&words);
        if hits.is_empty() && words.len() >= 3 {
            let reduced = words
                .iter()
                .filter(|s| {
                    !matches!(
                        s.as_str(),
                        "fix" | "use" | "using" | "make" | "create" | "set"
                    )
                })
                .cloned()
                .collect::<Vec<_>>();
            if reduced.len() >= 2 && reduced.len() < words.len() {
                let fallback = self.find(&reduced);
                if !fallback.is_empty() {
                    changes.push(format!("broadened to {}", reduced.join(" ")));
                    words = reduced;
                    hits = fallback;
                }
            }
        }
        (hits, changes, words)
    }
    fn find(&self, words: &[String]) -> Vec<(u32, i32)> {
        let phrase = words.join(" ");
        let mut lists = Vec::new();
        for word in words {
            let mut ids = Vec::new();
            for form in forms(word) {
                if let Some(v) = self.postings.get(&form) {
                    ids.extend_from_slice(v);
                }
            }
            if ids.is_empty() {
                return vec![];
            }
            ids.sort_unstable();
            ids.dedup();
            lists.push(ids);
        }
        lists.sort_by_key(Vec::len);
        let mut hits = Vec::new();
        let Some((short, rest)) = lists.split_first() else {
            return hits;
        };
        for &id in short {
            if !rest.iter().all(|ids| ids.binary_search(&id).is_ok()) {
                continue;
            }
            let p = &self.rows[id as usize];
            let sec = &self.sections[p.section];
            let title = sec.title.to_lowercase();
            let body = p.text.to_lowercase();
            let path = self.files[sec.file]
                .trim_end_matches(".rst")
                .replace(['_', '/', '-'], " ");
            let leaf = title.rsplit(" > ").next().unwrap_or("");
            let mut score = if leaf == phrase {
                78
            } else if leaf.contains(&phrase) {
                40
            } else if title.contains(&phrase) {
                22
            } else {
                0
            };
            if body.contains(&phrase) {
                score += 32;
            }
            if path.ends_with(&phrase) {
                score += 32;
            }
            if path.contains(&phrase) && path.ends_with(" introduction") {
                score += 45;
            }
            if path.ends_with(" introduction") {
                score += 10;
            }
            if path.ends_with(" history") && !words.iter().any(|s| s == "history") {
                score -= 65;
            }
            for w in words {
                if leaf.contains(w) {
                    score += 12;
                }
                if path.contains(w) {
                    score += 14;
                }
                if body.contains(w) {
                    score += 14;
                }
            }
            if body.starts_with("..") || body.starts_with(':') {
                score -= 75;
            }
            if body.len() < 55 {
                score -= 32;
            }
            if body.contains("images/") || body.ends_with(" panel.") {
                score -= 28;
            }
            if body.contains(":kbd:") || body.contains(":menuselection:") {
                score += 6;
            }
            if body.len() > 80 && body.len() < 650 {
                score += 8;
            }
            if body.len() > 1200 {
                score -= 15;
            }
            // Prefer actionable prose over asset lists and links to examples.
            if body.matches(".rst").count() > 1
                || body.contains("blend-file:")
                || body.contains("archive.blender.org/")
            {
                score -= 80;
            }
            if [
                "click ", "enable ", "press ", "select ", "choose ", "adjust ", "disable ",
            ]
            .iter()
            .any(|term| body.contains(term))
            {
                score += 22;
            }
            if body.contains(" button") || body.contains(":kbd:") {
                score += 10;
            }
            // Specialized workflows can share terminology with ordinary mesh tools.
            // Keep them available and boost them only on an explicit match.
            for (topic, keys, penalty) in [
                ("geometry nodes", ["node", "nodes"], 38),
                ("grease pencil", ["grease", "pencil"], 20),
            ] {
                if path.contains(topic)
                    && !words.iter().any(|w| {
                        keys.contains(&w.as_str()) || topic.contains(w.as_str()) && w.len() > 4
                    })
                {
                    score -= penalty;
                }
            }
            hits.push((id, score));
        }
        hits.sort_unstable_by_key(|(id, score)| (-*score, *id));
        // Reduce redundant excerpts while retaining all hits and stable paging.
        let mut sections = HashMap::<usize, i32>::new();
        for (id, score) in &mut hits {
            let n = sections.entry(self.rows[*id as usize].section).or_default();
            *score -= (*n).min(4) * 26;
            *n += 1;
        }
        hits.sort_unstable_by_key(|(id, score)| (-*score, *id));
        hits
    }
    fn query(&self, a: &InspectArgs) -> Result<Value> {
        let q = a.query.trim();
        let limit = a.limit.unwrap_or(4);
        let context = a.context.unwrap_or(0);
        ensure!(
            q.len() <= 512 && tokens(q).next().is_some() && tokens(q).count() <= 32,
            "manual query requires 1..32 words, up to 512 bytes"
        );
        ensure!(
            (1..=20).contains(&limit) && context <= 3,
            "limit 1..20 and context 0..3"
        );
        let (hits, changes, words) = self.rank(q);
        let mut result = json!({"source":CREDIT,"files":self.files.len(),"matches":hits.len()});
        let bounds = |s: usize| {
            self.sections[s].first
                ..self
                    .sections
                    .get(s + 1)
                    .map_or(self.rows.len(), |v| v.first)
        };
        if !changes.is_empty() {
            result["corrections"] = json!(changes);
        }
        if let Some(index) = a.index {
            let &(id, _) = hits.get(index).context("manual hit index out of range")?;
            let p = &self.rows[id as usize];
            let sec = &self.sections[p.section];
            let body = self.rows[bounds(p.section)]
                .iter()
                .map(|r| r.text.as_str())
                .collect::<Vec<_>>()
                .join("\n\n");
            ensure!(
                a.start < body.chars().count(),
                "section offset outside text"
            );
            let mut chars = body.chars().skip(a.start);
            let page: String = chars.by_ref().take(3500).collect();
            result["hit"] = json!({"index":index,"path":self.files[sec.file],"section":sec.title,"line":p.line,"text":page});
            if chars.next().is_some() {
                result["next_start"] = json!(a.start + 3500);
            }
            return Ok(result);
        }
        let mut rows = Vec::new();
        for (index, &(id, score)) in hits.iter().enumerate().skip(a.start).take(limit) {
            let pos = id as usize;
            let p = &self.rows[pos];
            let sec = &self.sections[p.section];
            let range = bounds(p.section);
            let lo = range.start.max(pos.saturating_sub(context));
            let hi = range.end.min(pos + context + 1);
            let snippet = self.rows[lo..hi]
                .iter()
                .map(|r| snippet(&r.text, if context == 0 { 230 } else { 320 }, &words))
                .collect::<Vec<_>>()
                .join("\n");
            rows.push(json!({"index":index,"path":self.files[sec.file],"line":p.line,"section":sec.title,"text":snippet,"score":score}));
        }
        if a.start.saturating_add(rows.len()) < hits.len() {
            result["next_start"] = json!(a.start + rows.len());
        }
        result["hits"] = json!(rows);
        Ok(result)
    }
}
pub fn search(a: &InspectArgs) -> Result<Value> {
    let db = LIBRARY
        .get_or_init(|| Library::load().map_err(|e| format!("{e:#}")))
        .as_ref()
        .map_err(|e| anyhow::anyhow!("{e}"))?;
    db.query(a)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn section_range_and_context() {
        let mut db = Library::default();
        db.add("physics/cloth.rst","Cloth\n=====\n\nFirst line\n\nBake Cache\n----------\n\nOne paragraph.\n\nBake cache for cloth here.\n\nAnother paragraph.\n\nOther\n-----\n\nNo mixing");
        let mut a = InspectArgs {
            query: "how to BAKE cloth".into(),
            context: Some(1),
            ..Default::default()
        };
        let r = db.query(&a).unwrap();
        assert_eq!(r["hits"][0]["section"], "Cloth > Bake Cache");
        assert!(
            r["hits"][0]["text"]
                .as_str()
                .unwrap()
                .contains("One paragraph")
        );
        a.index = Some(0);
        let detail = db.query(&a).unwrap();
        assert!(
            !detail["hit"]["text"]
                .as_str()
                .unwrap()
                .contains("No mixing")
        );
        a.index = Some(999);
        assert!(db.query(&a).is_err());
    }
    #[test]
    fn spelling_and_inflection() {
        let mut db = Library::default();
        db.add(
            "physics/cloth/cache.rst",
            "Bake cloth here. Collision settings.",
        );
        assert_eq!(db.rank("cloth collison").1.len(), 1);
        assert!(!db.rank("baking cloth").0.is_empty());
        assert!(near("kinematcis", "kinematics"));
        assert!(!near("uv", "ui"));
        assert!(db.rank("unknownzz").0.is_empty());
    }
    #[test]
    fn no_cross_document_matches() {
        let mut db = Library::default();
        db.add("uv.rst", "Unwrap mesh");
        db.add("camera.rst", "Focus lens");
        for s in ["mesh lens", "unknownword"] {
            assert!(db.rank(s).0.is_empty());
        }
        assert!(db.query(&InspectArgs::default()).is_err());
        assert_eq!(excerpt("é漢字", 2), "é漢…");
    }
}
