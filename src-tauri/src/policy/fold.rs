//! Unicode folding for matching only (NFR-SEC-07 homoglyph and whitespace tricks). The folded text
//! is never executed; it lets `rｍ -rf /` or `rm\u{a0}-rf /` meet the same deny list as `rm -rf /`.

pub fn fold(text: &str) -> String {
    text.chars()
        .filter_map(fold_char)
        .collect::<String>()
        .to_lowercase()
}

fn fold_char(c: char) -> Option<char> {
    let folded = match c {
        // Fullwidth ASCII block.
        '\u{ff01}'..='\u{ff5e}' => char::from_u32(c as u32 - 0xfee0)?,
        '\u{200b}'..='\u{200d}' | '\u{2060}' | '\u{feff}' | '\u{00ad}' | '\u{180e}' => return None,
        '\u{0300}'..='\u{036f}' => return None,
        '\u{00a0}'
        | '\u{1680}'
        | '\u{2000}'..='\u{200a}'
        | '\u{202f}'
        | '\u{205f}'
        | '\u{3000}' => ' ',
        '\u{2010}'..='\u{2015}' | '\u{2212}' | '\u{fe63}' => '-',
        '\u{2044}' | '\u{2215}' => '/',
        '\u{2216}' | '\u{29f5}' => '\\',
        '\u{2024}' => '.',
        _ => confusable(c).unwrap_or(c),
    };
    Some(folded)
}

/// Cyrillic and Greek letters that render like Latin ones.
fn confusable(c: char) -> Option<char> {
    const PAIRS: &[(char, char)] = &[
        ('а', 'a'),
        ('в', 'b'),
        ('е', 'e'),
        ('к', 'k'),
        ('м', 'm'),
        ('н', 'h'),
        ('о', 'o'),
        ('р', 'p'),
        ('с', 'c'),
        ('т', 't'),
        ('у', 'y'),
        ('х', 'x'),
        ('і', 'i'),
        ('ѕ', 's'),
        ('ј', 'j'),
        ('ԁ', 'd'),
        ('һ', 'h'),
        ('ӏ', 'l'),
        ('ɡ', 'g'),
        ('А', 'a'),
        ('В', 'b'),
        ('Е', 'e'),
        ('К', 'k'),
        ('М', 'm'),
        ('Н', 'h'),
        ('О', 'o'),
        ('Р', 'p'),
        ('С', 'c'),
        ('Т', 't'),
        ('Х', 'x'),
        ('І', 'i'),
        ('Ѕ', 's'),
        ('ο', 'o'),
        ('α', 'a'),
        ('ε', 'e'),
        ('ι', 'i'),
        ('κ', 'k'),
        ('ν', 'v'),
        ('ρ', 'p'),
        ('τ', 't'),
        ('υ', 'u'),
        ('χ', 'x'),
        ('Ο', 'o'),
        ('Α', 'a'),
        ('Ε', 'e'),
        ('Ι', 'i'),
        ('Κ', 'k'),
        ('Ρ', 'p'),
        ('Τ', 't'),
        ('Χ', 'x'),
        ('Μ', 'm'),
        ('Ν', 'n'),
    ];
    PAIRS.iter().find(|(from, _)| *from == c).map(|(_, to)| *to)
}
