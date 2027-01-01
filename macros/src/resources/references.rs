//! Validate the graph and size each result before allocating any expanded string.
use super::{Entries, Shared, error};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use syn::Result;

const MAX_DEPTH: usize = 64;
const MAX_MESSAGE: usize = 1024 * 1024;
const MAX_TOTAL: usize = 16 * MAX_MESSAGE;

#[derive(Clone, Copy)]
struct Size<'a> {
    bytes: usize,
    depth: usize,
    longest: Option<&'a str>,
}

struct Plan<'a> {
    entries: &'a Entries,
    nodes: &'a BTreeSet<String>,
    shared: Option<Shared<'a>>,
    stack: Vec<&'a str>,
    sizes: BTreeMap<&'a str, Size<'a>>,
    order: Vec<(String, usize)>,
    remaining: usize,
}

impl<'a> Plan<'a> {
    fn diagnostic(&self, reason: &str, target: &str) -> String {
        format!("{reason}: {} -> {target}", self.stack.join(" -> "))
    }

    fn visit(&mut self, key: &'a str) -> std::result::Result<Size<'a>, String> {
        if let Some(&size) = self.sizes.get(key) {
            return Ok(size);
        }
        if self.stack.contains(&key) {
            let reason = if self.stack.last() == Some(&key) {
                "self reference"
            } else {
                "circular translation reference"
            };
            return Err(self.diagnostic(reason, key));
        }
        if self.stack.len() == MAX_DEPTH {
            return Err(self.diagnostic("reference depth exceeds 64", key));
        }
        let template = &self.entries[key];
        self.stack.push(key);
        let mut size = Size {
            bytes: template.text.len(),
            depth: 1,
            longest: None,
        };
        for range in &template.references {
            size.bytes -= range.len();
        }
        for range in &template.references {
            let target = &template.text[range.start + 2..range.end - 1];
            let child = if let Some(term) = target.strip_prefix("shared::") {
                let terms = self
                    .shared
                    .ok_or_else(|| self.diagnostic("no shared catalog declared", target))?;
                let value = terms.get(term).ok_or_else(|| {
                    self.diagnostic(
                        if terms.is_group(term) {
                            "shared reference targets a table"
                        } else {
                            "missing shared term"
                        },
                        target,
                    )
                })?;
                Size {
                    bytes: value.len(),
                    depth: 1,
                    longest: None,
                }
            } else {
                let Some(entry) = self.entries.get(target) else {
                    let reason = if self.nodes.contains(target) {
                        "reference targets a non-string node"
                    } else {
                        "missing translation reference"
                    };
                    return Err(self.diagnostic(reason, target));
                };
                if !entry.params.is_empty() {
                    return Err(self
                        .diagnostic("cannot reference a message with dynamic parameters", target));
                }
                if entry.references.is_empty() {
                    Size {
                        bytes: entry.text.len(),
                        depth: 1,
                        longest: None,
                    }
                } else {
                    self.visit(target)?
                }
            };
            if child.depth >= size.depth {
                size.depth = child.depth + 1;
                size.longest = Some(target);
            }
            // Check cached subtrees as well as the active DFS stack.
            if self.stack.len() + child.depth > MAX_DEPTH {
                let mut chain = self.diagnostic("reference depth exceeds 64", target);
                let mut next = child.longest;
                while let Some(key) = next {
                    chain.push_str(" -> ");
                    chain.push_str(key);
                    next = self.sizes.get(key).and_then(|s| s.longest);
                }
                return Err(chain);
            }
            size.bytes = size.bytes.saturating_add(child.bytes);
            if size.bytes > MAX_MESSAGE {
                return Err(self.diagnostic("expanded message exceeds 1 MiB", target));
            }
        }
        self.remaining = self.remaining.checked_sub(size.bytes).ok_or_else(|| {
            format!(
                "expanded messages exceed 16 MiB per locale: {}",
                self.stack.join(" -> ")
            )
        })?;
        self.order.push((key.to_owned(), size.bytes));
        self.stack.pop();
        self.sizes.insert(key, size);
        Ok(size)
    }
}

pub(super) fn expand(
    path: &Path,
    entries: &mut Entries,
    nodes: &BTreeSet<String>,
    shared: Option<Shared<'_>>,
) -> Result<()> {
    if entries.values().all(|t| t.references.is_empty()) {
        return Ok(());
    }
    let mut plan = Plan {
        entries,
        nodes,
        shared,
        stack: Vec::new(),
        sizes: BTreeMap::new(),
        order: Vec::new(),
        remaining: MAX_TOTAL,
    };
    // Start with outer messages so diagnostics name the caller, even when the
    // broken term sorts before it. A second pass also covers rootless cycles.
    let referenced: BTreeSet<_> = entries
        .values()
        .flat_map(|t| t.references.iter().map(|r| &t.text[r.start + 2..r.end - 1]))
        .collect();
    let sources = entries
        .iter()
        .filter_map(|(k, t)| (!t.references.is_empty()).then_some(k.as_str()));
    let roots = sources.clone().filter(|k| !referenced.contains(k));
    for key in roots.chain(sources) {
        plan.visit(key).map_err(|e| error(path, e))?;
    }
    // Dependency order makes the entries themselves the expansion cache. Only
    // original spans are substituted; bytes from another term are never parsed.
    for (key, bytes) in plan.order {
        let template = &entries[&key];
        let mut text = String::with_capacity(bytes);
        let mut escaped = template.escaped;
        let mut cursor = 0;
        for range in &template.references {
            text.push_str(&template.text[cursor..range.start]);
            let target = &template.text[range.start + 2..range.end - 1];
            if let Some(term) = target.strip_prefix("shared::") {
                let value = shared
                    .and_then(|s| s.get(term))
                    .expect("validated shared reference");
                escaped = escaped || value.bytes().any(|b| matches!(b, b'{' | b'}'));
                text.push_str(value);
            } else {
                let dependency = &entries[target];
                escaped |= dependency.escaped;
                text.push_str(&dependency.text);
            }
            cursor = range.end;
        }
        text.push_str(&template.text[cursor..]);
        debug_assert_eq!(bytes, text.len());
        let template = entries.get_mut(&key).unwrap();
        template.text = text;
        template.escaped = escaped;
        template.references.clear();
    }
    Ok(())
}
