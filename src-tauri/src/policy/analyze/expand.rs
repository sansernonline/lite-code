//! Word expansion for analysis: variables assigned earlier in the same line, `$(echo …)`-style
//! substitutions and decoders (`base64 -d`, `xxd -r -p`, `rev`) are evaluated statically so a
//! command spelled indirectly is seen as itself. Anything not statically known is `dynamic`.
use crate::policy::shell::{escape, Part, Script, Stage, Word};
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VarVal {
    Known(String),
    /// Many values, e.g. a `for` or `read` loop variable.
    Many,
    Unknown,
}

pub type Env = BTreeMap<String, VarVal>;

pub fn default_env() -> Env {
    let mut env = Env::new();
    for home in ["HOME", "USERPROFILE", "env:home", "env:userprofile"] {
        env.insert(home.into(), VarVal::Known("~".into()));
    }
    for roaming in ["APPDATA", "env:appdata"] {
        env.insert(roaming.into(), VarVal::Known("~/appdata/roaming".into()));
    }
    for local in ["LOCALAPPDATA", "env:localappdata"] {
        env.insert(local.into(), VarVal::Known("~/appdata/local".into()));
    }
    env.insert("IFS".into(), VarVal::Known(" ".into()));
    env.insert("PWD".into(), VarVal::Known(".".into()));
    env
}

/// One argument after expansion.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Field {
    /// Statically known text; unknown pieces contribute nothing.
    pub text: String,
    pub dynamic: bool,
    pub glob: bool,
    pub many: bool,
    /// Built from the output of a download (`$(curl …)`, `<(wget …)`).
    pub net: bool,
    /// Longer than [`MAX_EXPANDED`]; nothing of it was kept.
    pub too_long: bool,
}

impl Field {
    pub fn lit(text: &str) -> Self {
        Self {
            text: text.into(),
            ..Self::default()
        }
    }

    fn merge_flags(&mut self, other: &Field) {
        self.dynamic |= other.dynamic;
        self.glob |= other.glob;
        self.many |= other.many;
        self.net |= other.net;
    }
}

pub struct SubstInfo {
    pub output: Option<String>,
    pub network: bool,
}

const MAX_ALTERNATIVES: usize = 64;
/// Text one word may become: `a=$a$a` doubles it at every repeat.
const MAX_EXPANDED: usize = super::MAX_READ;

pub fn expand(
    word: &Word,
    env: &Env,
    on_subst: &mut dyn FnMut(&Script) -> SubstInfo,
) -> Vec<Field> {
    expand_within(word, env, on_subst, &mut { MAX_EXPANDED }).unwrap_or_else(|| {
        vec![Field {
            dynamic: true,
            too_long: true,
            ..Field::default()
        }]
    })
}

/// `None` when the word needs more than `room` bytes.
fn expand_within(
    word: &Word,
    env: &Env,
    on_subst: &mut dyn FnMut(&Script) -> SubstInfo,
    room: &mut usize,
) -> Option<Vec<Field>> {
    let mut alts = vec![Field::default()];
    let mut split = false;
    for part in &word.parts {
        let piece = match part {
            Part::Lit { text, .. } => Field::lit(text),
            Part::Tilde => Field::lit("~"),
            Part::Glob(c) => Field {
                text: c.to_string(),
                glob: true,
                ..Field::default()
            },
            Part::Arith(_) => Field {
                dynamic: true,
                ..Field::default()
            },
            Part::Var {
                name,
                quoted,
                modified,
                nested,
            } => {
                let mut net = false;
                for script in nested {
                    net |= on_subst(script).network;
                }
                let mut f = variable(name, *modified, env);
                f.net = net;
                split |= !quoted && f.text.contains(char::is_whitespace);
                f
            }
            Part::Subst { script, quoted } => {
                let info = on_subst(script);
                let text = info.output.clone().unwrap_or_default();
                split |= !quoted && text.contains(char::is_whitespace);
                Field {
                    text,
                    dynamic: info.output.is_none(),
                    net: info.network,
                    ..Field::default()
                }
            }
            Part::ProcSubst(script) => {
                let info = on_subst(script);
                Field {
                    text: "/dev/fd/63".into(),
                    net: info.network,
                    ..Field::default()
                }
            }
            Part::Brace(words) => {
                let mut options = Vec::new();
                for w in words {
                    options.extend(expand_within(w, env, on_subst, room)?);
                }
                alts = cross(&alts, &options, room)?;
                continue;
            }
        };
        *room = room.checked_sub(piece.text.len() * alts.len())?;
        for alt in &mut alts {
            alt.text.push_str(&piece.text);
            alt.merge_flags(&piece);
        }
    }
    if !split {
        return Some(alts);
    }
    let mut fields = Vec::new();
    for mut alt in alts {
        let text = std::mem::take(&mut alt.text);
        fields.extend(text.split_whitespace().map(|t| Field {
            text: t.into(),
            ..alt.clone()
        }));
    }
    Some(fields)
}

fn variable(name: &str, modified: bool, env: &Env) -> Field {
    let value = if modified { None } else { env.get(name) };
    match value {
        Some(VarVal::Known(v)) => Field::lit(v),
        Some(VarVal::Many) => Field {
            dynamic: true,
            many: true,
            ..Field::default()
        },
        _ => Field {
            dynamic: true,
            ..Field::default()
        },
    }
}

fn cross(alts: &[Field], options: &[Field], room: &mut usize) -> Option<Vec<Field>> {
    let mut out = Vec::new();
    for alt in alts {
        for opt in options {
            if out.len() == MAX_ALTERNATIVES {
                return Some(out);
            }
            *room = room.checked_sub(alt.text.len() + opt.text.len())?;
            let mut f = alt.clone();
            f.text.push_str(&opt.text);
            f.merge_flags(opt);
            out.push(f);
        }
    }
    Some(out)
}

/// Expansion with no substitution evaluation, for static output only.
fn expand_plain(word: &Word, env: &Env) -> Vec<Field> {
    expand(word, env, &mut |_| SubstInfo {
        output: None,
        network: false,
    })
}

/// Output of `$(...)` when every stage is statically known.
pub fn static_output(script: &Script, env: &Env) -> Option<String> {
    let [pipeline] = script.pipelines.as_slice() else {
        return None;
    };
    let mut text: Option<String> = None;
    for stage in &pipeline.stages {
        let Stage::Simple(sc) = stage else {
            return None;
        };
        let mut room = MAX_EXPANDED;
        let mut argv = Vec::new();
        for field in sc.words.iter().flat_map(|w| expand_plain(w, env)) {
            if field.dynamic {
                return None;
            }
            room = room.checked_sub(field.text.len())?;
            argv.push(field);
        }
        let input = here_input(sc, env).or(text);
        text = Some(stage_output(&argv, input.as_deref())?);
    }
    text.map(|t| t.trim_end_matches('\n').to_string())
}

pub fn here_input(sc: &crate::policy::shell::Simple, env: &Env) -> Option<String> {
    use crate::policy::shell::RedirOp;
    sc.redirects.iter().rev().find_map(|r| match r.op {
        RedirOp::HereDoc => r.body.as_ref().and_then(|b| joined(b, env)),
        RedirOp::HereString => joined(&r.target, env).map(|t| t + "\n"),
        _ => None,
    })
}

fn joined(word: &Word, env: &Env) -> Option<String> {
    let fields = expand_plain(word, env);
    if fields.iter().any(|f| f.dynamic) {
        return None;
    }
    Some(
        fields
            .into_iter()
            .map(|f| f.text)
            .collect::<Vec<_>>()
            .join(" "),
    )
}

/// What one pipeline stage prints, when it is a literal producer or a known decoder.
pub fn stage_output(argv: &[Field], input: Option<&str>) -> Option<String> {
    let name = argv.first()?.text.rsplit('/').next()?.to_ascii_lowercase();
    let args: Vec<&str> = argv[1..].iter().map(|f| f.text.as_str()).collect();
    match name.as_str() {
        "echo" => Some(echo(&args)),
        "printf" => printf(&args),
        "cat" if args.is_empty() => input.map(str::to_string),
        "base64" | "base32"
            if args
                .iter()
                .any(|a| matches!(*a, "-d" | "--decode" | "-D" | "-di")) =>
        {
            decode_base64(input?).map(|b| String::from_utf8_lossy(&b).into_owned())
        }
        "openssl" if args.contains(&"-d") && args.iter().any(|a| a.contains("base64")) => {
            decode_base64(input?).map(|b| String::from_utf8_lossy(&b).into_owned())
        }
        "xxd" if args.contains(&"-r") && args.contains(&"-p") => decode_hex(input?),
        "rev" => Some(
            input?
                .lines()
                .map(|l| l.chars().rev().collect::<String>() + "\n")
                .collect(),
        ),
        _ => None,
    }
}

fn echo(args: &[&str]) -> String {
    let mut newline = true;
    let mut escapes = false;
    let mut rest = args;
    while let Some(flag) = rest
        .first()
        .filter(|a| a.len() > 1 && a.starts_with('-') && a[1..].chars().all(|c| "neE".contains(c)))
    {
        newline &= !flag.contains('n');
        escapes = flag.contains('e') || (escapes && !flag.contains('E'));
        rest = &rest[1..];
    }
    let text = rest.join(" ");
    let text = if escapes { escape::decode(&text) } else { text };
    if newline {
        text + "\n"
    } else {
        text
    }
}

fn printf(args: &[&str]) -> Option<String> {
    let (format, values) = args.split_first()?;
    let mut values = values.iter();
    let mut out = String::new();
    let mut rest = *format;
    while let Some(pos) = rest.find('%') {
        out.push_str(&escape::decode(&rest[..pos]));
        let spec = rest[pos + 1..].chars().next()?;
        match spec {
            's' => out.push_str(values.next().unwrap_or(&"")),
            'b' => out.push_str(&escape::decode(values.next().unwrap_or(&""))),
            '%' => out.push('%'),
            _ => return None,
        }
        rest = &rest[pos + 2..];
    }
    out.push_str(&escape::decode(rest));
    Some(out)
}

pub fn decode_base64(text: &str) -> Option<Vec<u8>> {
    let mut bits = 0u32;
    let mut count = 0;
    let mut out = Vec::new();
    for c in text.chars().filter(|c| !c.is_whitespace() && *c != '=') {
        let v = match c {
            'A'..='Z' => c as u32 - 'A' as u32,
            'a'..='z' => c as u32 - 'a' as u32 + 26,
            '0'..='9' => c as u32 - '0' as u32 + 52,
            '+' | '-' => 62,
            '/' | '_' => 63,
            _ => return None,
        };
        bits = (bits << 6) | v;
        count += 6;
        if count >= 8 {
            count -= 8;
            out.push((bits >> count) as u8);
            bits &= (1 << count) - 1;
        }
    }
    Some(out)
}

fn decode_hex(text: &str) -> Option<String> {
    let digits: Vec<u8> = text.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    let bytes = digits
        .chunks(2)
        .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok())
        .collect::<Option<Vec<u8>>>()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}
