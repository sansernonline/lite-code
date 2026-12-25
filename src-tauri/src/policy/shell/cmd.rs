//! A `cmd` line rewritten so the parser reads it the way `cmd` does: only `"` quotes, `^` escapes
//! the next character, and `'`, `;`, `$`, `#` and backticks are ordinary text. The gate judges
//! this reading beside the plain one and keeps the stricter.

pub fn as_cmd_reads(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut chars = line.chars();
    let mut is_quoted = false;
    while let Some(c) = chars.next() {
        match c {
            '"' => {
                is_quoted = !is_quoted;
                // Keeps an empty argument an argument.
                out.push_str("''");
            }
            '^' if !is_quoted => chars.next().into_iter().for_each(|c| literal(&mut out, c)),
            '\'' | '$' | '`' | '#' | ';' => literal(&mut out, c),
            _ if is_quoted => literal(&mut out, c),
            _ => out.push(c),
        }
    }
    out
}

fn literal(out: &mut String, c: char) {
    let quote = if c == '\'' { '"' } else { '\'' };
    out.extend([quote, c, quote]);
}

/// A line `cmd` runs as one command with nothing expanded or redirected. Only such a line may
/// skip the question by a typed rule: simpler than reading `cmd`'s expansion, on purpose.
pub fn is_plain_cmd_line(line: &str) -> bool {
    const SPECIAL: [char; 11] = ['%', '^', '&', '|', '<', '>', '(', ')', '!', '\r', '\n'];
    !line.contains(SPECIAL) && line.matches('"').count().is_multiple_of(2)
}

/// `%name:~1,2%` or `%name:a=b%`: `cmd` rewrites these before it reads quotes or program names, so
/// `%OS:~0,0%` hides a word and `%OS:"=%` removes a quote.
pub fn has_percent_modifier(line: &str) -> bool {
    line.match_indices('%').any(|(at, _)| {
        let Some((name, rest)) = line[at + 1..].split_once(':') else {
            return false;
        };
        let Some((change, _)) = rest.split_once('%') else {
            return false;
        };
        !name.is_empty() && !name.contains('%') && (change.starts_with('~') || change.contains('='))
    })
}

/// What a `/` right behind a bare program name is read as: `dir/b` passes `/b`, `echo/x` prints `x`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Slash {
    Switch,
    Space,
}

/// The line as `cmd` finds the program of each command: unquoted `,` `;` `=` are spaces, a leading
/// `@` or `(` is dropped and `/` ends a bare program name. For refusals only, never to allow.
pub fn as_cmd_starts(line: &str, slash: Slash) -> String {
    #[derive(PartialEq)]
    enum Word {
        Before,
        Program,
        Args,
    }
    let mut out = String::with_capacity(line.len());
    let mut chars = line.chars().peekable();
    let (mut word, mut is_quoted, mut is_path) = (Word::Before, false, false);
    while let Some(c) = chars.next() {
        if is_quoted {
            is_quoted = c != '"';
            out.push(c);
            continue;
        }
        match c {
            // A caret that only escapes a letter or a separator does not end the name.
            '^' => {
                if let Some(kept) = chars.next_if(|n| "&|<>\"^".contains(*n)) {
                    out.extend(['^', kept]);
                }
                continue;
            }
            '&' | '|' | '\n' => (word, is_path) = (Word::Before, false),
            ',' | ';' | '=' | ' ' | '\t' | ')' => {
                out.push(' ');
                if word == Word::Program {
                    word = Word::Args;
                }
                continue;
            }
            '(' | '@' if word == Word::Before => continue,
            '/' if word == Word::Program && !is_path => {
                out.push(' ');
                if slash == Slash::Switch {
                    out.push('/');
                }
                word = Word::Args;
                continue;
            }
            _ => {
                if word == Word::Before {
                    word = Word::Program;
                }
                is_quoted = c == '"';
                is_path |= word == Word::Program && matches!(c, ':' | '\\' | '/');
            }
        }
        out.push(c);
    }
    out
}

/// Each command of a line without what only decides whether or how often it runs (`if …`,
/// `for … do`, `call`, `cmd /c "…"`), read as `cmd` starts it. For refusals only.
pub fn cmd_commands(line: &str, slash: Slash) -> Vec<String> {
    let mut found = Vec::new();
    collect_commands(line, slash, 0, &mut found);
    found
}

fn collect_commands(line: &str, slash: Slash, depth: usize, found: &mut Vec<String>) {
    /// `cmd /c` inside `cmd /c`; deeper is not worth reading for a refusal.
    const MAX_DEPTH: usize = 3;
    for words in split_commands(line) {
        let words = what_runs(&words);
        let command = as_cmd_starts(&words.join(" "), slash);
        let command = echo_dot(command.trim());
        if depth < MAX_DEPTH {
            if let Some(inner) = quoted_for_cmd(&command) {
                collect_commands(inner, slash, depth + 1, found);
            }
        }
        if !command.is_empty() {
            found.push(command);
        }
    }
}

/// The words of each command: split at unquoted `&` and `|`, and at the `else` of an `if`. Spaces,
/// `,` and `;` part the words.
fn split_commands(line: &str) -> Vec<Vec<String>> {
    let mut commands = vec![Vec::new()];
    let mut word = String::new();
    let mut is_quoted = false;
    for c in line.chars().chain(['&']) {
        is_quoted ^= c == '"';
        if is_quoted || !(c.is_whitespace() || ",;&|".contains(c)) {
            word.push(c);
            continue;
        }
        let command: &mut Vec<String> = commands.last_mut().expect("starts with one");
        let is_else = word.eq_ignore_ascii_case("else")
            && command.first().is_some_and(|w| head_of(w) == "if");
        match std::mem::take(&mut word) {
            w if is_else || w.is_empty() => {}
            w => command.push(w),
        }
        if is_else || matches!(c, '&' | '|' | '\n') {
            commands.push(Vec::new());
        }
    }
    commands
}

/// `@(IF` is `if`.
fn head_of(word: &str) -> String {
    let word = word.trim_start_matches(['@', '(', '=']);
    let end = word.find(['(', '=', '/']).unwrap_or(word.len());
    word[..end].to_ascii_lowercase()
}

fn what_runs(mut words: &[String]) -> Vec<String> {
    loop {
        let Some(first) = words.first() else {
            return Vec::new();
        };
        words = match head_of(first).as_str() {
            "" | "call" => &words[1..],
            "if" => after_condition(&words[1..]),
            "for" => {
                let end = words.iter().position(|w| w.eq_ignore_ascii_case("do"));
                &words[end.map_or(words.len(), |at| at + 1)..]
            }
            _ => return words.to_vec(),
        };
    }
}

/// `[/i] [not]` then `exist x`, `errorlevel n`, `a==b` or `a EQU b`.
fn after_condition(mut words: &[String]) -> &[String] {
    let is_switch = |w: &String| w.eq_ignore_ascii_case("/i") || w.eq_ignore_ascii_case("not");
    while words.first().is_some_and(is_switch) {
        words = &words[1..];
    }
    let first = words
        .first()
        .map(|w| w.to_ascii_lowercase())
        .unwrap_or_default();
    let next = words.get(1).map(String::as_str).unwrap_or_default();
    let length = match first.as_str() {
        "errorlevel" | "exist" | "defined" | "cmdextversion" => 2,
        w if w.ends_with("==") => 2,
        w if w.contains("==") => 1,
        _ if next == "==" => 3,
        _ if next.starts_with("==") => 2,
        _ => 3,
    };
    &words[length.min(words.len())..]
}

/// `echo.x` and `echo(x` print `x`.
fn echo_dot(command: &str) -> String {
    let is_echo = command
        .get(..4)
        .is_some_and(|p| p.eq_ignore_ascii_case("echo"));
    match command
        .get(4..)
        .and_then(|rest| rest.strip_prefix(['.', '(']))
    {
        Some(rest) if is_echo => format!("echo {rest}"),
        _ => command.to_string(),
    }
}

/// The text between the quotes of `cmd /c "…"`.
fn quoted_for_cmd(command: &str) -> Option<&str> {
    let (program, rest) = command.split_once(' ')?;
    let name = program.rsplit('\\').next()?.to_ascii_lowercase();
    if name != "cmd" && name != "cmd.exe" {
        return None;
    }
    let lower = rest.to_ascii_lowercase();
    let flag = lower.find("/c").or_else(|| lower.find("/k"))?;
    let text = rest[flag + 2..].trim().strip_prefix('"')?;
    Some(text.strip_suffix('"').unwrap_or(text))
}
