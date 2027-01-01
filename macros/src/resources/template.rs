use super::{Params, valid_name};

pub(super) struct Template {
    pub text: String,
    pub params: Params,
    pub references: Vec<std::ops::Range<usize>>,
    pub escaped: bool,
}

impl Template {
    pub fn parse(text: String) -> Result<Self, String> {
        let mut params = Params::new();
        let mut references = Vec::new();
        let mut escaped = false;
        let mut rest = text.as_str();
        // Both delimiters are ASCII, so a match is always a UTF-8 boundary.
        while let Some(index) = rest.bytes().position(|b| matches!(b, b'{' | b'}')) {
            rest = &rest[index..];
            if rest.starts_with("{{") || rest.starts_with("}}") {
                escaped = true;
                rest = &rest[2..];
                continue;
            }
            let Some(field) = rest.strip_prefix('{') else {
                return Err("unmatched `}`; use `}}` for a literal brace".into());
            };
            let Some((field, tail)) = field.split_once('}') else {
                return Err("unclosed `{`; use `{{` for a literal brace".into());
            };
            let start = text.len() - rest.len();
            rest = tail;
            if let Some(target) = field.strip_prefix('@') {
                let key = target.strip_prefix("shared::").unwrap_or(target);
                if !key.split('.').all(valid_name) {
                    return Err(format!(
                        "invalid static reference `{{{field}}}`: expected a dotted key path"
                    ));
                }
                references.push(start..text.len() - tail.len());
                continue;
            }
            let field = field.trim_end();
            let (name, spec) = field.split_once(':').unwrap_or((field, ""));
            if !valid_name(name) {
                return Err(format!(
                    "invalid placeholder `{{{field}}}`: expected a named, non-keyword Rust identifier"
                ));
            }
            let bound = format_trait(spec).map_err(|e| format!("`{{{field}}}`: {e}"))?;
            params.entry(name.to_owned()).or_default().insert(bound);
        }
        Ok(Self {
            text,
            params,
            references,
            escaped,
        })
    }

    // Preserve doubled braces through every substitution, including the shared
    // catalog boundary. Only static output bypasses Rust's format! decoder.
    pub fn finish(&mut self) {
        let text = &mut self.text;
        if self.escaped && self.params.is_empty() {
            let mut second = false;
            text.retain(|ch| {
                let keep = !second;
                second = keep && matches!(ch, '{' | '}');
                keep
            });
        }
    }
}

fn format_trait(mut spec: &str) -> Result<&'static str, &'static str> {
    // Alignment may be preceded by a single Unicode fill character, including `*`.
    let mut chars = spec.chars();
    let first = chars.next();
    if matches!(chars.next(), Some('<' | '^' | '>')) && first != Some('{') {
        spec = chars.as_str();
    } else if let Some(rest) = spec.strip_prefix(['<', '^', '>']) {
        spec = rest;
    }
    if spec.contains(['*', '$']) {
        return Err("dynamic width and precision are unsupported");
    }
    spec = spec.strip_prefix(['+', '-']).unwrap_or(spec);
    spec = spec.strip_prefix('#').unwrap_or(spec);
    // An initial zero is the zero-padding flag and does not change the numeric value.
    if spec.starts_with(|ch: char| ch.is_ascii_digit()) {
        spec = count(spec)?;
    }
    if let Some(rest) = spec.strip_prefix('.') {
        spec = count(rest)?;
    }
    match spec {
        "" => Ok("Display"),
        "?" | "x?" | "X?" => Ok("Debug"),
        "e" => Ok("LowerExp"),
        "E" => Ok("UpperExp"),
        "o" => Ok("Octal"),
        "x" => Ok("LowerHex"),
        "X" => Ok("UpperHex"),
        "b" => Ok("Binary"),
        _ => Err("invalid or unsupported format specifier"),
    }
}

fn count(spec: &str) -> Result<&str, &'static str> {
    let rest = spec.trim_start_matches(|ch: char| ch.is_ascii_digit());
    let digits = &spec[..spec.len() - rest.len()];
    digits
        .parse::<u16>()
        .map_err(|_| "expected a fixed count from 0 to 65535")?;
    Ok(rest)
}
