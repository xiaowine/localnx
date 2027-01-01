/// Match a runtime locale against validated catalog tags in declaration order.
pub fn lookup(input: &str, supported: &[&str]) -> Option<usize> {
    let tag = input.trim().split(['.', '@']).next()?;
    if tag.split(['-', '_']).any(|part| {
        part.is_empty() || part.len() > 8 || !part.bytes().all(|b| b.is_ascii_alphanumeric())
    }) {
        return None;
    }

    let find = |tag: &str| supported.iter().position(|candidate| equal(tag, candidate));
    let mut current = tag;
    loop {
        if let Some(index) = find(current) {
            return Some(index);
        }
        let (parent, _) = current.rsplit_once(['-', '_'])?;
        // A script and a region can be different spellings of the same Chinese
        // preference. Resolve them before falling back to the bare language.
        if let Some(preference) = Chinese::parse(current)
            && let Some(index) = preference.lookup(supported)
        {
            return Some(index);
        }
        current = parent;
    }
}

fn equal(input: &str, supported: &str) -> bool {
    input.len() == supported.len()
        && input
            .bytes()
            .zip(supported.bytes())
            .all(|(a, b)| a.eq_ignore_ascii_case(&b) || (a == b'_' && b == b'-'))
}

struct Chinese<'a> {
    script: &'a str,
    region: &'a str,
}

impl<'a> Chinese<'a> {
    fn parse(tag: &'a str) -> Option<Self> {
        let mut parts = tag.split(['-', '_']).peekable();
        if !parts.next()?.eq_ignore_ascii_case("zh") {
            return None;
        }
        let explicit = parts.next_if(|part| part.len() == 4);
        let region = parts.next().unwrap_or_default();
        if parts.next().is_some() {
            return None;
        }
        let script = match explicit {
            Some(script) => script,
            None if ["CN", "SG"].iter().any(|r| region.eq_ignore_ascii_case(r)) => "Hans",
            None if ["TW", "HK", "MO"]
                .iter()
                .any(|r| region.eq_ignore_ascii_case(r)) =>
            {
                "Hant"
            }
            None => return None,
        };
        Some(Self { script, region })
    }

    fn lookup(&self, supported: &[&str]) -> Option<usize> {
        let mut script_only = None;
        let mut regional_default = None;
        for (index, tag) in supported.iter().enumerate() {
            let Some(other) = Chinese::parse(tag) else {
                continue;
            };
            if !self.script.eq_ignore_ascii_case(other.script) {
                continue;
            }
            if self.region.eq_ignore_ascii_case(other.region) {
                return Some(index);
            }
            if other.region.is_empty() {
                script_only = Some(index);
            } else if (equal(other.script, "Hans") && equal(other.region, "CN"))
                || (equal(other.script, "Hant") && equal(other.region, "TW"))
            {
                regional_default.get_or_insert(index);
            }
        }
        script_only.or(regional_default)
    }
}

#[cfg(test)]
mod tests {
    use super::lookup;

    #[test]
    fn exact_match_precedes_language_and_aliases() {
        let supported = &["en", "en-GB", "zh-CN", "zh-Hans-CN"];
        assert_eq!(lookup("EN_gb.UTF-8", supported), Some(1));
        assert_eq!(lookup("en-US", supported), Some(0));
        assert_eq!(lookup("zh_hans_cn", supported), Some(3));
        assert_eq!(lookup("en--GB", supported), None);
    }

    #[test]
    fn script_precedes_conflicting_region() {
        let supported = &["zh-CN", "zh-TW"];
        assert_eq!(lookup("zh-Hant-HK", supported), Some(1));
        assert_eq!(lookup("zh-Hans-TW", supported), Some(0));
        assert_eq!(lookup("zh-Hant-CN", &["zh-CN"]), None);
        assert_eq!(lookup("zh-TW", &["zh-Hans"]), None);
        assert_eq!(lookup("sr-Cyrl-RS", &["sr-Latn"]), None);
    }
}
