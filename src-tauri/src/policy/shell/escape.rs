//! Backslash escapes shared by `$'...'`, `echo -e` and `printf`, so hex/octal-spelled commands
//! (`$'\x72\x6d'`) are seen as the text they produce.

pub fn decode(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] != '\\' || i + 1 == chars.len() {
            out.push(chars[i]);
            i += 1;
            continue;
        }
        let (decoded, used) = escape(&chars[i + 1..]);
        out.push_str(&decoded);
        i += 1 + used;
    }
    out
}

fn escape(rest: &[char]) -> (String, usize) {
    let simple = match rest[0] {
        'a' => Some('\u{7}'),
        'b' => Some('\u{8}'),
        'e' | 'E' => Some('\u{1b}'),
        'f' => Some('\u{c}'),
        'n' => Some('\n'),
        'r' => Some('\r'),
        't' => Some('\t'),
        'v' => Some('\u{b}'),
        '\\' | '\'' | '"' | '?' => Some(rest[0]),
        _ => None,
    };
    if let Some(c) = simple {
        return (c.to_string(), 1);
    }
    match rest[0] {
        'x' => number(&rest[1..], 16, 2).map_or(("\\x".into(), 1), |(s, n)| (s, n + 1)),
        'u' => number(&rest[1..], 16, 4).map_or(("\\u".into(), 1), |(s, n)| (s, n + 1)),
        'U' => number(&rest[1..], 16, 8).map_or(("\\U".into(), 1), |(s, n)| (s, n + 1)),
        '0'..='7' => {
            // `echo -e` spells octal `\0NNN`; `$'...'` and printf spell it `\NNN`.
            let skip = usize::from(rest[0] == '0' && rest.len() > 1 && rest[1].is_digit(8));
            number(&rest[skip..], 8, 3).map_or(("\\".into(), 0), |(s, n)| (s, n + skip))
        }
        'c' if rest.len() > 1 => (char::from(rest[1] as u8 & 0x1f).to_string(), 2),
        other => (format!("\\{other}"), 1),
    }
}

fn number(digits: &[char], radix: u32, max: usize) -> Option<(String, usize)> {
    let n = digits
        .iter()
        .take(max)
        .take_while(|c| c.is_digit(radix))
        .count();
    let text: String = digits[..n].iter().collect();
    let value = u32::from_str_radix(&text, radix).ok()?;
    Some((char::from_u32(value)?.to_string(), n))
}
