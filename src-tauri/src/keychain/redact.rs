//! Secret masking for text the core stores (audit rows, NFR-SEC-02). A port of the patterns in
//! src/core/secrets/redact.ts; both pass src/core/secrets/redact-vectors.json, so they cannot drift.
//! Each match keeps its context and replaces the secret with `secret_hint` (…last 4).
use super::connection::secret_hint;
use regex::{Captures, Regex};
use std::sync::LazyLock;

const NAMES: &str = r"api[-_]?key|access[-_]?token|refresh[-_]?token|client[-_]?secret|key|token|secret|password|passwd|authorization|cookie|credentials?";

/// `(?P<k>…)` is kept, `(?P<s>…)` is masked, `(?P<t>…)` is kept after it.
static PATTERNS: LazyLock<Vec<Regex>> = LazyLock::new(|| {
    [
        // PEM private key bodies.
        r"(?P<k>-----BEGIN [A-Z ]{0,32}PRIVATE KEY-----)(?P<s>[\s\S]+?)(?P<t>-----END)".to_string(),
        // Credentials in a URL: scheme://user:password@host, or scheme://token@host.
        r"(?P<k>\b[A-Za-z][A-Za-z0-9+.-]{0,31}://[^\s/:@]{1,256}:)(?P<s>[^\s/@]+)(?P<t>@)".to_string(),
        r"(?P<k>\b[A-Za-z][A-Za-z0-9+.-]{0,31}://)(?P<s>[^\s/:@]{16,})(?P<t>@)".to_string(),
        // `name=value`, `name: value`, `"name":"value"`; a Bearer/Basic scheme word stays.
        format!(
            r#"(?i)(?P<k>\b(?:[a-z0-9]{{1,32}}[-_]){{0,4}}(?:{NAMES})["']?\s{{0,16}}[:=]\s{{0,16}}["']?(?:(?:bearer|basic)\s{{1,16}})?)(?P<s>[^\s&"',;]+)"#
        ),
        // `--password value`, `--token "several words"`.
        format!(
            r#"(?i)(?P<k>(?:^|\s)--?(?:[a-z0-9]{{1,32}}[-_]){{0,4}}(?:{NAMES})\s{{1,16}})(?P<s>"[^"]*"|'[^']*'|[^\s"']+)"#
        ),
        // mysql-family `-pPASSWORD`.
        r"(?P<k>\b(?:mysql|mysqldump|mysqladmin|mariadb)\b[^\n]{0,200}?\s-p)(?P<s>[^\s]+)".to_string(),
        r"(?i)(?P<k>\bbearer\s{1,16})(?P<s>[A-Za-z0-9._~+/=-]{8,})".to_string(),
        // Provider key shapes.
        r"(?P<k>)(?P<s>\b(?:sk|xai)-[A-Za-z0-9_-]{10,})".to_string(),
        r"(?P<k>)(?P<s>\bAIza[0-9A-Za-z_-]{35})".to_string(),
        r"(?P<k>)(?P<s>\b(?:sk|rk|pk)_(?:live|test)_[A-Za-z0-9]{10,})".to_string(),
        r"(?P<k>)(?P<s>\b(?:AKIA|ASIA)[0-9A-Z]{16}\b)".to_string(),
        r"(?P<k>)(?P<s>\b(?:gh[pousr]_[A-Za-z0-9]{20,}|github_pat_\w{20,}|glpat-[A-Za-z0-9_-]{20,}|xox[abpr]-[A-Za-z0-9-]{10,})\b)".to_string(),
        // JSON Web Tokens anywhere.
        r"(?P<k>)(?P<s>\beyJ[A-Za-z0-9_-]{5,}\.eyJ[A-Za-z0-9_-]{5,}\.[A-Za-z0-9_-]{5,})".to_string(),
    ]
    .iter()
    .map(|p| Regex::new(p).expect("redaction pattern compiles"))
    .collect()
});

pub fn redact(text: &str) -> String {
    let mut out = text.to_string();
    for re in PATTERNS.iter() {
        out = re
            .replace_all(&out, |c: &Captures| {
                let tail = c.name("t").map_or("", |m| m.as_str());
                format!("{}{}{tail}", &c["k"], secret_hint(&c["s"]))
            })
            .into_owned();
    }
    out
}
