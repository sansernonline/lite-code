//! Small helpers over expanded argv.
use super::expand::Field;

/// Arguments that are not options (everything after `--` counts).
pub fn positionals(args: &[Field]) -> Vec<&Field> {
    let mut out = Vec::new();
    let mut options_done = false;
    for a in args {
        if !options_done && a.text == "--" {
            options_done = true;
        } else if options_done || !a.text.starts_with('-') || a.text == "-" {
            out.push(a);
        }
    }
    out
}

pub fn has(args: &[Field], flags: &[&str]) -> bool {
    args.iter().any(|a| flags.contains(&a.text.as_str()))
}

/// Case-insensitive, for Windows tools and service names.
pub fn has_ci(args: &[Field], words: &[&str]) -> bool {
    args.iter()
        .any(|a| words.iter().any(|w| a.text.eq_ignore_ascii_case(w)))
}

/// The value of `-o FILE`, `--output=FILE` or `-oFILE`.
pub fn value_of(args: &[Field], names: &[&str]) -> Option<Field> {
    for (i, a) in args.iter().enumerate() {
        for name in names {
            if a.text == *name {
                return args.get(i + 1).cloned();
            }
            let attached = if name.starts_with("--") {
                format!("{name}=")
            } else {
                name.to_string()
            };
            if name.len() >= 2 && a.text.len() > attached.len() && a.text.starts_with(&attached) {
                return Some(Field {
                    text: a.text[attached.len()..].to_string(),
                    ..a.clone()
                });
            }
        }
    }
    None
}

/// Drop leading options (and the values of `with_value` options); the rest is the wrapped command.
pub fn skip_options<'a>(args: &'a [Field], with_value: &[&str]) -> &'a [Field] {
    let mut i = 0;
    while let Some(a) = args.get(i) {
        if a.text == "--" {
            return &args[i + 1..];
        }
        if !a.text.starts_with('-') || a.text.len() == 1 {
            return &args[i..];
        }
        i += if with_value.contains(&a.text.as_str()) {
            2
        } else {
            1
        };
    }
    &[]
}

/// Like `skip_options`, then also drop `n` leading operands (e.g. the duration of `timeout 5 cmd`).
pub fn skip_operands<'a>(args: &'a [Field], with_value: &[&str], n: usize) -> &'a [Field] {
    let rest = skip_options(args, with_value);
    &rest[n.min(rest.len())..]
}

/// Single-dash flag cluster containing `c`, e.g. `-rf` for `r`.
pub fn cluster_has(arg: &str, c: char) -> bool {
    arg.len() > 1 && arg.starts_with('-') && !arg.starts_with("--") && arg[1..].contains(c)
}

pub fn joined(args: &[Field]) -> String {
    args.iter()
        .map(|f| f.text.as_str())
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn has_url(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    lower.contains("http://")
        || lower.contains("https://")
        || lower.contains("ftp://")
        || lower.starts_with("\\\\")
}
