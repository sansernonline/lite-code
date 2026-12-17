//! Secret masking for text the core stores (audit rows, NFR-SEC-02). A port of the patterns in
//! src/core/secrets/redact.ts; both pass src/core/secrets/redact-vectors.json, so they cannot drift.
//! Each match keeps its context and replaces the secret with `secret_hint` (…last 4).
//! Word boundaries are ASCII `(?-u:\b)` like JavaScript's, so a name glued to Thai text is still found.
use super::connection::secret_hint;
use regex::{CaptureLocations, Match, Regex};
use std::ops::Range;
use std::sync::LazyLock;

const NAMES: &str = r"api[-_]?key|access[-_]?token|refresh[-_]?token|client[-_]?secret|key|token|secret|password|passwd|pwd|authorization|bearer|cookie|credentials?";

/// Writes the replacement of one match.
type Mask = fn(&Parts, &mut String);

/// `(?P<k>…)` is kept, `(?P<s>…)` is masked, the rest of the match (`(?P<t>…)`) is kept after it.
static PATTERNS: LazyLock<Vec<(Regex, Mask)>> = LazyLock::new(|| {
    let rules: [(String, Mask); 13] = [
        // Credentials in a URL: scheme://user:password@host, or scheme://token@host.
        (r"(?P<k>(?-u:\b)[A-Za-z][A-Za-z0-9+.-]{0,31}://[^\s/:@]{0,256}:)(?P<s>[^\s/@]+)(?P<t>@)".to_string(), mask),
        // user:password@ with no scheme: `//u:p@h`, `u:p@host:repo`, JSON-escaped `https:\/\/u:p@h`.
        (r#"(?P<k>(?:^|[\s/\\"'])[^\s/\\:@"']{1,256}:)(?P<s>[^\s/\\@"'…]+)(?P<t>@)"#.to_string(), mask_user_password),
        (r"(?P<k>//|\\/\\/)(?P<s>[^\s/\\:@]{16,})(?P<t>@)".to_string(), mask),
        // `name=value`, `name: value`, `"name":"value"`, fullwidth `：` `＝`; a Bearer/Basic/Token scheme word stays.
        // Up to 8 words before the name end in - or _ (or two, .NET `Database__Password`); only `pg` may be glued
        // (PGPASSWORD), so `monkey`, `OLDPWD` stay plain.
        (
            format!(
                r#"(?i)(?P<k>(?-u:\b)(?:[a-z0-9]{{1,32}}[-_]{{1,2}}){{0,8}}(?:pg)?(?:{NAMES})["']?\s{{0,16}}[:=：＝]\s{{0,16}}["']?(?:(?:bearer|basic|token)\s{{1,16}})?)(?P<s>[^\s&"',;…][^\s&"',;]*)"#
            ),
            mask_unless_shell_pwd,
        ),
        // `--password value`, `--token "several words"`.
        (
            format!(
                r#"(?i)(?P<k>(?:^|\s)--?(?:[a-z0-9]{{1,32}}[-_]{{1,2}}){{0,8}}(?:pg)?(?:{NAMES})\s{{1,16}})(?P<s>"[^"]*"|'[^']*'|[^\s"']+)"#
            ),
            mask,
        ),
        // The rest of a mysql-family line; every `-pPASSWORD` on it is masked.
        (r"(?i)(?-u:\b)(?:mysql|mysqldump|mysqladmin|mariadb)(?-u:\b)[^\n]*".to_string(), mask_mysql_passwords),
        (r"(?i)(?P<k>(?-u:\b)bearer\s{1,16})(?P<s>[A-Za-z0-9._~+/=-]{8,})".to_string(), mask),
        // Provider key shapes, any case like src/core/secrets/redact.ts.
        (r"(?i)(?P<k>)(?P<s>(?-u:\b)(?:sk|xai)-[A-Za-z0-9_-]{10,})".to_string(), mask),
        (r"(?i)(?P<k>)(?P<s>(?-u:\b)AIza[0-9A-Za-z_-]{35})".to_string(), mask),
        (r"(?P<k>)(?P<s>(?-u:\b)(?:sk|rk|pk)_(?:live|test)_[A-Za-z0-9]{10,})".to_string(), mask),
        (r"(?P<k>)(?P<s>(?-u:\b)(?:AKIA|ASIA)[0-9A-Z]{16}(?-u:\b))".to_string(), mask),
        (r"(?P<k>)(?P<s>(?-u:\b)(?:gh[pousr]_[A-Za-z0-9]{20,}|github_pat_[A-Za-z0-9_]{20,}|glpat-[A-Za-z0-9_-]{20,}|xox[abpr]-[A-Za-z0-9-]{10,})(?-u:\b))".to_string(), mask),
        // JSON Web Tokens not glued to a word or `-` (a run of `eyJab-` then rescans nothing).
        (r"(?P<k>^|[^A-Za-z0-9_-])(?P<s>eyJ[A-Za-z0-9_-]{5,}\.eyJ[A-Za-z0-9_-]{5,}\.[A-Za-z0-9_-]{5,})".to_string(), mask),
    ];
    rules
        .into_iter()
        .map(|(p, m)| (Regex::new(&p).expect("redaction pattern compiles"), m))
        .collect()
});

static PEM_HEADER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)-----BEGIN [A-Z ]{0,32}PRIVATE KEY-----").expect("pattern compiles")
});
static PEM_END: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)-----END").expect("pattern compiles"));

/// A `pwd` set to a path (`PWD=/home/u`, `OLD_PWD=~/x`, `"pwd": "C:\x"`) is a working directory, and `bash: pwd: …`
/// is a shell error; any other `pwd` value is a password (`Server=db;PWD=…;`).
static PWD_NAME: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?i)pwd["']?\s{0,16}[:=：＝]\s{0,16}["']?$"#).expect("pattern compiles")
});
static SHELL_ERROR: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i):\s{1,16}pwd:\s{0,16}$").expect("pattern compiles"));
static PATH: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(?:[/~]|[A-Za-z]:\\)").expect("pattern compiles"));

/// How far back to look: longer than a PEM header, and than a `pwd` name with quotes, spaces and a `bash: ` prefix.
const LOOKBACK: usize = 64;

/// The parts of one match: `key` is kept, `secret` is masked, the rest of `whole` is kept after it.
struct Parts<'t> {
    text: &'t str,
    whole: Range<usize>,
    key: Range<usize>,
    secret: Range<usize>,
}

impl Parts<'_> {
    fn whole(&self) -> &str {
        &self.text[self.whole.clone()]
    }
    fn key(&self) -> &str {
        &self.text[self.key.clone()]
    }
    fn secret(&self) -> &str {
        &self.text[self.secret.clone()]
    }
    fn tail(&self) -> &str {
        &self.text[self.secret.end..self.whole.end]
    }
}

/// Longer than any kept key part (name words, quotes, spaces, scheme word).
const HEAD: usize = 1024;

/// Finds the groups of each match, reusing one set of capture slots (a new `Captures` per match is slow).
struct Splitter<'r> {
    re: &'r Regex,
    locs: CaptureLocations,
    key: Option<usize>,
    secret: Option<usize>,
}

impl<'r> Splitter<'r> {
    fn new(re: &'r Regex) -> Self {
        let index = |name| re.capture_names().position(|n| n == Some(name));
        Self {
            re,
            locs: re.capture_locations(),
            key: index("k"),
            secret: index("s"),
        }
    }

    /// The capture engine is slow on a 1 MB match, so a long match is first captured on a short copy: the char
    /// before it, its first and last `HEAD` bytes. The key sits in the head, so its groups are the same whenever
    /// the copy matches whole; otherwise (a JWT with three long parts) the full match is captured.
    fn split<'t>(&mut self, text: &'t str, m: Match) -> Parts<'t> {
        let (whole, shift) = match self.capture_ends(text, m) {
            Some(found) => found,
            None => {
                // Cut at the match end so the capture engine only walks the match.
                let whole = self
                    .re
                    .captures_read_at(&mut self.locs, &text[..m.end()], m.start());
                (whole.expect("a found match captures").end(), 0)
            }
        };
        let key = self
            .key
            .and_then(|i| self.locs.get(i))
            .map_or(m.start()..m.start(), |(start, end)| {
                start + shift..end + shift
            });
        let tail = self
            .secret
            .and_then(|i| self.locs.get(i))
            .map_or(0, |(_, end)| whole - end);
        Parts {
            text,
            whole: m.range(),
            key: key.clone(),
            secret: key.end..m.end() - tail,
        }
    }

    /// Captures the short copy of a match longer than `2 * HEAD`. Returns the copy's match end (the tail after the
    /// secret is measured from it) and the shift from copy to `text` offsets for the key, or `None` when the match is
    /// short or the copy does not match whole.
    fn capture_ends(&mut self, text: &str, m: Match) -> Option<(usize, usize)> {
        if m.len() <= 2 * HEAD {
            return None;
        }
        let before = m.start()
            - text[..m.start()]
                .chars()
                .next_back()
                .map_or(0, char::len_utf8);
        let head_end = floor_char(text, m.start() + HEAD);
        let tail_start = floor_char(text, m.end() - HEAD);
        let short = [&text[before..head_end], &text[tail_start..m.end()]].concat();
        let from = m.start() - before;
        let whole = self.re.captures_read_at(&mut self.locs, &short, from)?;
        let is_whole = whole.start() == from && whole.end() == short.len();
        is_whole.then_some((whole.end(), before))
    }
}

fn mask(p: &Parts, out: &mut String) {
    out.push_str(p.key());
    out.push_str(&secret_hint(p.secret()));
    out.push_str(p.tail());
}

/// Not credentials: `mailto:a@b`, `npm:react@18`, `10:30@`, `--format=%h@`, and an image digest `node:20@sha256:…`.
fn mask_user_password(p: &Parts, out: &mut String) {
    let user = p
        .key()
        .trim_end_matches(':')
        .trim_start_matches(|ch: char| ch.is_whitespace() || "/\\\"'".contains(ch));
    let after = &p.text[p.whole.end..];
    let is_digest = after
        .get(..7)
        .is_some_and(|s| s.eq_ignore_ascii_case("sha256:"));
    let is_not_user = ["mailto", "npm"]
        .iter()
        .any(|u| user.eq_ignore_ascii_case(u))
        || user.bytes().all(|b| b.is_ascii_digit())
        || user.starts_with('-');
    if is_digest || is_not_user {
        return out.push_str(p.whole());
    }
    mask(p, out);
}

fn mask_unless_shell_pwd(p: &Parts, out: &mut String) {
    let is_pwd = p
        .key()
        .as_bytes()
        .windows(3)
        .any(|w| w.eq_ignore_ascii_case(b"pwd"));
    let before = &p.text[back_off(p.text, p.secret.start)..p.secret.start];
    if is_pwd
        && PWD_NAME.is_match(before)
        && (PATH.is_match(p.secret()) || SHELL_ERROR.is_match(before))
    {
        return out.push_str(p.whole());
    }
    mask(p, out);
}

/// One pass over the line: each `-p` after whitespace, up to the next whitespace, is a password.
/// `-p` is case-sensitive: `-P3306` is the port.
fn mask_mysql_passwords(p: &Parts, out: &mut String) {
    let line = p.whole();
    let mut done = 0;
    for (at, _) in line.match_indices("-p") {
        if at < done
            || !line[..at]
                .chars()
                .next_back()
                .is_some_and(char::is_whitespace)
        {
            continue;
        }
        let value = at + 2;
        let end = line[value..]
            .find(char::is_whitespace)
            .map_or(line.len(), |len| value + len);
        if end > value {
            out.push_str(&line[done..value]);
            out.push_str(&secret_hint(&line[value..end]));
            done = end;
        }
    }
    out.push_str(&line[done..]);
}

/// Masks each private key body up to `-----END` or the end of the text. A header may end inside the
/// previous body's `-----END` (`KEY-----END`), as the TS look-behind allows, so the search backs up a little.
fn mask_pem_bodies(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let (mut done, mut from) = (0, 0);
    while let Some(header) = PEM_HEADER.find_at(text, from) {
        if header.end() < done {
            from = next_char(text, header.start());
            continue;
        }
        let body = header.end();
        let Some(first) = text[body..].chars().next() else {
            break;
        };
        let end = PEM_END
            .find_at(text, body + first.len_utf8())
            .map_or(text.len(), |m| m.start());
        out.push_str(&text[done..body]);
        out.push_str(&secret_hint(&text[body..end]));
        done = end;
        from = back_off(text, end);
    }
    out.push_str(&text[done..]);
    out
}

/// The char boundary about `LOOKBACK` bytes before `at`.
fn back_off(text: &str, at: usize) -> usize {
    floor_char(text, at.saturating_sub(LOOKBACK))
}

/// The first char boundary at or after `at`.
fn floor_char(text: &str, mut at: usize) -> usize {
    while !text.is_char_boundary(at) {
        at += 1;
    }
    at
}

fn next_char(text: &str, at: usize) -> usize {
    at + text[at..].chars().next().map_or(1, char::len_utf8)
}

pub fn redact(text: &str) -> String {
    let mut out = mask_pem_bodies(text);
    for (re, mask) in PATTERNS.iter() {
        out = replace_all(re, *mask, &out);
    }
    out
}

fn replace_all(re: &Regex, mask: Mask, text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut done = 0;
    let mut splitter = Splitter::new(re);
    for m in re.find_iter(text) {
        out.push_str(&text[done..m.start()]);
        mask(&splitter.split(text, m), &mut out);
        done = m.end();
    }
    out.push_str(&text[done..]);
    out
}

#[cfg(test)]
mod tests {
    /// Shared with src/core/secrets/redact.test.ts; runs under `cargo test keychain` too.
    const VECTORS: &str = include_str!("../../../src/core/secrets/redact-vectors.json");

    #[test]
    fn nfr_sec_02_tc_nfr_007_redact_passes_the_shared_vectors() {
        let vectors: Vec<serde_json::Value> = serde_json::from_str(VECTORS).unwrap();
        let failures: Vec<String> = vectors
            .iter()
            .filter_map(|v| {
                let input = v["input"].as_str().unwrap();
                let out = super::redact(input);
                let leaks = v["secrets"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|s| out.contains(s.as_str().unwrap()));
                let lost = v["keeps"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|k| !out.contains(k.as_str().unwrap()));
                (leaks || lost).then(|| format!("{input} -> {out}"))
            })
            .collect();

        assert!(failures.is_empty(), "{failures:#?}");
    }

    /// Built at run time: a literal key shape would trip the TC-NFR-006 repo scan.
    #[test]
    fn nfr_sec_02_tc_nfr_007_redact_masks_an_uppercase_sk_key_like_the_ts_masker() {
        let key = format!("SK-{}", "ABCDEFGHIJKLMNOPQRST");

        assert_eq!(super::redact(&key), "…QRST");
    }

    /// Thai letters are not word characters in the TS masker, so a key glued to Thai text is still masked.
    #[test]
    fn nfr_sec_02_tc_nfr_007_redact_masks_keys_glued_to_thai_text_like_the_ts_masker() {
        let texts = [
            format!("คีย์คือsk-{}Hunter2", "abcdefghijklmnop"),
            format!("โทเคนBearer {}Hunter2xyz9", "Hunter2"),
        ];

        let leaked: Vec<String> = texts
            .iter()
            .map(|t| super::redact(t))
            .filter(|out| out.contains("Hunter2Hunter2"))
            .collect();

        assert!(leaked.is_empty(), "{leaked:#?}");
    }
}
