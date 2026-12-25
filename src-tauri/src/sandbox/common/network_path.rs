//! Spotting a `\\host\share` in text that is about to run. Windows reaches it over SMB or WebDAV
//! as soon as anything opens it, so it is refused from the text, before any disk access.

/// `\\host…` or `//host…` anywhere in `word` where a path can start: not `https://host`, a local
/// device, a doubled separator inside a path (`C:\\work\\x`, as JSON and source code write it), or
/// `//` before a space (a comment, a division). Also NT's own `\??\UNC\host…`.
pub(crate) fn names_network_path(word: &str, text: Text) -> bool {
    let word = word.replace('/', "\\");
    let mut from = 0;
    while let Some(at) = word[from..].find("\\\\").map(|i| from + i) {
        let rest = word[at..].trim_start_matches('\\');
        let front = word.len() - at - rest.len();
        if !continues_a_path(&word[..at]) && names_remote(rest, front, text) {
            return true;
        }
        from = word.len() - rest.len();
    }
    word.match_indices("\\??\\").any(|(at, _)| {
        let before = &word[..at];
        let in_a_path = continues_a_path(before) || before.ends_with(['*', '?']);
        !in_a_path && !is_local(&word[at + 4..])
    })
}

/// Commands cmd accepts with the path right behind them (`dir\\host\share`).
const CMD_BUILTINS: [&str; 18] = [
    "call", "cd", "chdir", "copy", "del", "dir", "echo", "erase", "md", "mkdir", "mklink", "move",
    "pushd", "rd", "ren", "rmdir", "start", "type",
];

/// `before` ends in a URL scheme (not `file:`), a drive, or a name in a path. An option's value
/// may start right after it (`/G:\\host\share`, `-I\\host\share`), so that counts as a start.
fn continues_a_path(before: &str) -> bool {
    let ends_token = |c: char| c.is_whitespace() || "\"'`=,;([]{}<>|&^%@".contains(c);
    if before.ends_with('}') {
        let variable = before.rsplit(char::is_whitespace).next();
        return variable.is_some_and(|v| v.contains("${"));
    }
    let token = before.rsplit(ends_token).next().unwrap_or_default();
    if token.starts_with(['-', '\\']) || is_builtin_with_switches(token) {
        return false;
    }
    match token.strip_suffix(':') {
        // `FileSystem::\\host\share` is PowerShell's provider path.
        Some(scheme) => {
            !scheme.is_empty() && !scheme.ends_with(':') && !scheme.eq_ignore_ascii_case("file")
        }
        None => token.ends_with(|c: char| c.is_alphanumeric() || "_.-$~)".contains(c)),
    }
}

/// `dir` or `dir/b/s`, with `/` read as `\`.
fn is_builtin_with_switches(token: &str) -> bool {
    let mut parts = token.split('\\');
    let name = parts.next().unwrap_or_default();
    CMD_BUILTINS.iter().any(|b| name.eq_ignore_ascii_case(b)) && parts.all(|p| p.len() == 1)
}

/// What follows `\\` is a host (a name, or a variable that may hold one) or a device path that is
/// not local.
fn names_remote(rest: &str, front: usize, text: Text) -> bool {
    // cmd drops the quotes of `\\"host"\share`.
    let rest = rest.trim_start_matches(['"', '\'']);
    let device = [".\\", "?\\", "??\\"]
        .iter()
        .find_map(|m| rest.strip_prefix(m));
    match device {
        Some(path) => !is_local(path),
        None if !rest.starts_with(|c: char| c.is_alphanumeric() || "_%$!^".contains(c)) => false,
        None => match text {
            Text::Shell => !is_a_pattern(rest),
            Text::Code => names_a_share(rest, front),
        },
    }
}

/// `\\d+` or `\\w*`, as a regex typed on a command line has it. A host alone (`net view \\host`)
/// already connects, so a shell needs no share name.
fn is_a_pattern(rest: &str) -> bool {
    let after = rest.trim_start_matches(|c: char| c.is_alphanumeric() || "_-.".contains(c));
    after.len() < rest.len() && after.starts_with(['+', '*', '{'])
}

/// A host, a separator and a share name, the least a program can open. `\'\\\\w\\\\d\'` is a regex: one
/// of its class letters with a doubled backslash on each side. Code that means to hide a path can
/// build it from pieces anyway; `fs` refuses to open a network path whatever the text says.
fn names_a_share(rest: &str, front: usize) -> bool {
    let in_a_host = |c: char| c.is_alphanumeric() || "_-.@%$!^{}~:".contains(c);
    let (host, tail) = rest.split_at(rest.find(|c| !in_a_host(c)).unwrap_or(rest.len()));
    let share = tail.trim_start_matches('\\');
    let separators = tail.len() - share.len();
    let is_regex_class = matches!(host, "d" | "w" | "s" | "b" | "D" | "W" | "S" | "B")
        && front == 2
        && separators == 2;
    let has_name = share.starts_with(|c: char| !c.is_whitespace() && c != '"' && c != '\'');
    separators > 0 && has_name && !is_regex_class
}

/// The kind of text: a command line a shell reads, or a program's source.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Text {
    Shell,
    Code,
}

/// What `argv[at]` is. A program's source is where the code tool puts it: `python -I -c CODE` or
/// `node -e CODE`. Everything else is judged the stricter way, as shell text.
pub(crate) fn text_of(argv: &[String], at: usize) -> Text {
    let program = argv.first().map(std::path::Path::new);
    let program = program
        .and_then(|p| p.file_stem()?.to_str())
        .unwrap_or_default();
    let flags: &[&str] = match program.to_ascii_lowercase().as_str() {
        "python" | "python3" => &["-I", "-c"],
        "node" => &["-e"],
        _ => return Text::Shell,
    };
    let is_source = at == flags.len() + 1
        && argv.len() == at + 1
        && argv[1..at].iter().zip(flags).all(|(a, f)| a == f);
    match is_source {
        true => Text::Code,
        false => Text::Shell,
    }
}

/// A drive, volume, pipe or `NUL` after `\\?\` or `\\.\`. Everything else is refused, not only
/// `UNC`: `GLOBALROOT\Device\Mup` and `Global\UNC` lead to the network too, and `..` can.
fn is_local(path: &str) -> bool {
    let path = path.trim_start_matches('\\').to_ascii_lowercase();
    let drive = path.starts_with(|c: char| c.is_ascii_alphabetic()) && path[1..].starts_with(':');
    let known = ["volume{", "pipe\\", "nul"]
        .iter()
        .any(|k| path.starts_with(k));
    (drive || known) && !path.contains("\\..")
}
