//! Hand-written recursive-descent parser for POSIX sh / bash command lines (FR-EXEC-07). It never
//! runs or expands anything; it only builds the tree in `ast.rs`. Anything it cannot read is an
//! error, and the gate treats an error as the highest risk (EXEC-010-E2).
use super::ast::{Part, Pipeline, RedirOp, Redirect, Script, Simple, Stage, Word};
use super::escape;
use super::ShellKind;
use std::collections::BTreeMap;

/// Nesting of `$(`, backticks, `bash -c` and friends; deeper input is refused, not truncated.
pub const MAX_DEPTH: usize = 12;
/// Longer input is refused so the gate stays inside NFR-PERF-07's 50 ms.
pub const MAX_LEN: usize = 100_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParseError {
    Unterminated(&'static str),
    Unexpected(char),
    MissingCommand,
    TooDeep,
    TooLong,
    NulByte,
}

pub fn parse(src: &str) -> Result<Script, ParseError> {
    parse_at(src, 0, ShellKind::Bash)
}

pub(crate) fn parse_at(src: &str, depth: usize, shell: ShellKind) -> Result<Script, ParseError> {
    if src.len() > MAX_LEN {
        return Err(ParseError::TooLong);
    }
    if src.contains('\0') {
        return Err(ParseError::NulByte);
    }
    let chars: Vec<char> = src.chars().collect();
    let mut parser = Parser::new(&chars, depth);
    parser.literal_backslash = shell.backslash_is_literal();
    parser.script(false)
}

struct Parser<'a> {
    s: &'a [char],
    i: usize,
    depth: usize,
    /// PowerShell and cmd: an unquoted `\` is a path separator, not an escape.
    literal_backslash: bool,
    /// Newline index → where parsing resumes after the here-document bodies that follow it.
    resume_after: BTreeMap<usize, usize>,
}

const KEYWORDS_SKIPPED: &[&str] = &[
    "{", "}", "if", "then", "elif", "else", "fi", "do", "done", "while", "until", "!", "time",
];

impl<'a> Parser<'a> {
    fn new(s: &'a [char], depth: usize) -> Self {
        Self {
            s,
            i: 0,
            depth,
            literal_backslash: false,
            resume_after: BTreeMap::new(),
        }
    }

    fn peek(&self) -> Option<char> {
        self.s.get(self.i).copied()
    }

    fn peek_at(&self, n: usize) -> Option<char> {
        self.s.get(self.i + n).copied()
    }

    fn eat(&mut self, text: &str) -> bool {
        let n = text.chars().count();
        let matches =
            self.s.len() >= self.i + n && text.chars().zip(&self.s[self.i..]).all(|(a, b)| a == *b);
        if matches {
            self.i += n;
        }
        matches
    }

    fn enter(&mut self) -> Result<(), ParseError> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return Err(ParseError::TooDeep);
        }
        Ok(())
    }

    fn skip_blanks(&mut self) {
        loop {
            match self.peek() {
                Some(' ' | '\t' | '\r') => self.i += 1,
                Some('\\') if self.peek_at(1) == Some('\n') => self.i += 2,
                _ => return,
            }
        }
    }

    fn newline(&mut self) {
        self.i = self
            .resume_after
            .get(&self.i)
            .copied()
            .unwrap_or(self.i + 1);
    }

    fn skip_blank_lines(&mut self) {
        loop {
            self.skip_blanks();
            match self.peek() {
                Some('\n') => self.newline(),
                Some('#') => self.comment(),
                _ => return,
            }
        }
    }

    fn comment(&mut self) {
        while self.peek().is_some_and(|c| c != '\n') {
            self.i += 1;
        }
    }

    /// True where a command is required but the input has none (`ls |`, `a &&`).
    fn at_command_end(&self) -> bool {
        match self.peek() {
            None | Some(')' | ';' | '|') => true,
            Some('&') => self.peek_at(1) != Some('>'),
            _ => false,
        }
    }

    fn script(&mut self, in_paren: bool) -> Result<Script, ParseError> {
        self.enter()?;
        let mut script = Script::default();
        loop {
            self.skip_blanks();
            match self.peek() {
                None if in_paren => return Err(ParseError::Unterminated("(")),
                None => break,
                Some(')') if in_paren => {
                    self.i += 1;
                    break;
                }
                Some(')') => return Err(ParseError::Unexpected(')')),
                Some('\n') => self.newline(),
                Some(';') if self.peek_at(1) == Some(';') => {
                    return Err(ParseError::Unexpected(';'))
                }
                Some(';') => self.i += 1,
                Some('&') if self.peek_at(1) == Some('&') => {
                    return Err(ParseError::MissingCommand)
                }
                Some('&') if self.peek_at(1) != Some('>') => self.i += 1,
                Some('|') => return Err(ParseError::MissingCommand),
                Some('#') => self.comment(),
                _ => {
                    let pipeline = self.pipeline()?;
                    if !pipeline.stages.is_empty() {
                        script.pipelines.push(pipeline);
                    }
                    self.skip_blanks();
                    if self.eat("&&") || self.eat("||") {
                        self.skip_blank_lines();
                        if self.at_command_end() {
                            return Err(ParseError::MissingCommand);
                        }
                    }
                }
            }
        }
        self.depth -= 1;
        Ok(script)
    }

    fn pipeline(&mut self) -> Result<Pipeline, ParseError> {
        let mut stages = vec![self.stage()?];
        loop {
            self.skip_blanks();
            if self.peek() != Some('|') || self.peek_at(1) == Some('|') {
                break;
            }
            self.i += 1;
            self.eat("&");
            self.skip_blank_lines();
            if self.at_command_end() {
                return Err(ParseError::MissingCommand);
            }
            stages.push(self.stage()?);
        }
        stages.retain(|s| !matches!(s, Stage::Simple(sc) if *sc == Simple::default()));
        Ok(Pipeline { stages })
    }

    fn stage(&mut self) -> Result<Stage, ParseError> {
        self.skip_blanks();
        if self.peek() == Some('(') {
            if self.peek_at(1) == Some('(') {
                self.i += 2;
                return Ok(Stage::Arith(self.until_double_paren()?));
            }
            self.i += 1;
            let inner = self.script(true)?;
            let mut redirects = Vec::new();
            loop {
                self.skip_blanks();
                match self.redirect()? {
                    Some(r) => redirects.push(r),
                    None => break,
                }
            }
            return Ok(Stage::Group(inner, redirects));
        }
        self.simple()
    }

    fn simple(&mut self) -> Result<Stage, ParseError> {
        let mut sc = Simple::default();
        loop {
            self.skip_blanks();
            let Some(c) = self.peek() else { break };
            match c {
                '\n' | ';' | '|' | ')' => break,
                '&' if self.peek_at(1) != Some('>') => break,
                '#' => {
                    self.comment();
                    break;
                }
                _ => {}
            }
            let is_proc_subst = matches!(c, '<' | '>') && self.peek_at(1) == Some('(');
            if !is_proc_subst {
                if let Some(r) = self.redirect()? {
                    sc.redirects.push(r);
                    continue;
                }
            }
            if c == '(' {
                if sc.words.len() == 1 && sc.assigns.is_empty() && self.peek_at(1) == Some(')') {
                    self.i += 2;
                    return Ok(Stage::FuncDef(literal_text(&sc.words[0])));
                }
                return Err(ParseError::Unexpected('('));
            }
            let word = self.word()?.ok_or(ParseError::Unexpected(c))?;
            if sc.words.is_empty() && sc.assigns.is_empty() {
                match word.keyword() {
                    Some(kw) if KEYWORDS_SKIPPED.contains(&kw) => continue,
                    Some("for" | "select") => return self.for_loop(),
                    Some("case") => return self.case_statement(),
                    Some("function") => return self.function_keyword(),
                    Some("[[") => return self.test_expression(),
                    _ => {}
                }
            }
            if sc.words.is_empty() {
                if let Some(assign) = self.assignment(&word)? {
                    sc.assigns.push(assign);
                    continue;
                }
            }
            sc.words.push(word);
        }
        Ok(Stage::Simple(sc))
    }

    fn assignment(&mut self, word: &Word) -> Result<Option<(String, Word)>, ParseError> {
        if let Some(assign) = powershell_env_assignment(word) {
            return Ok(Some(assign));
        }
        let Some(Part::Lit {
            text,
            quoted: false,
        }) = word.parts.first()
        else {
            return Ok(None);
        };
        let Some((name, value)) = text.split_once('=') else {
            return Ok(None);
        };
        let name = name.trim_end_matches('+');
        let valid = name
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
            && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
        if !valid {
            return Ok(None);
        }
        let mut parts = vec![Part::Lit {
            text: value.to_string(),
            quoted: false,
        }];
        parts.extend(word.parts[1..].iter().cloned());
        if word.parts.len() == 1 && value.is_empty() && self.peek() == Some('(') {
            self.i += 1;
            parts = self.array_items()?;
        }
        Ok(Some((name.to_string(), Word { parts })))
    }

    fn array_items(&mut self) -> Result<Vec<Part>, ParseError> {
        let mut parts = Vec::new();
        loop {
            self.skip_blank_lines();
            match self.peek() {
                None => return Err(ParseError::Unterminated("(")),
                Some(')') => {
                    self.i += 1;
                    return Ok(parts);
                }
                Some(c) => {
                    let word = self.word()?.ok_or(ParseError::Unexpected(c))?;
                    if !parts.is_empty() {
                        parts.push(Part::Lit {
                            text: " ".into(),
                            quoted: true,
                        });
                    }
                    parts.extend(word.parts);
                }
            }
        }
    }

    fn for_loop(&mut self) -> Result<Stage, ParseError> {
        self.skip_blanks();
        if self.eat("((") {
            self.until_double_paren()?;
            return Ok(Stage::Loop {
                var: String::new(),
                items: None,
            });
        }
        let var = self.word()?.map(|w| literal_text(&w)).unwrap_or_default();
        let save = self.i;
        self.skip_blank_lines();
        if self.word()?.as_ref().and_then(Word::keyword) != Some("in") {
            self.i = save;
            return Ok(Stage::Loop { var, items: None });
        }
        let mut items = Vec::new();
        loop {
            self.skip_blanks();
            if matches!(self.peek(), None | Some(';' | '\n' | '&' | '|' | ')')) {
                break;
            }
            let c = self.peek().unwrap_or(' ');
            let word = self.word()?.ok_or(ParseError::Unexpected(c))?;
            if word.keyword() == Some("do") {
                break;
            }
            items.push(word);
        }
        Ok(Stage::Loop {
            var,
            items: Some(items),
        })
    }

    /// `case` arms are not modelled; everything up to `esac` is consumed and reported as opaque.
    fn case_statement(&mut self) -> Result<Stage, ParseError> {
        loop {
            self.skip_blank_lines();
            match self.peek() {
                None => return Err(ParseError::Unterminated("case")),
                Some(';' | '|' | '&' | '(' | ')' | '<' | '>') => self.i += 1,
                Some(c) => {
                    let word = self.word()?.ok_or(ParseError::Unexpected(c))?;
                    if word.keyword() == Some("esac") {
                        return Ok(Stage::Opaque("case statement"));
                    }
                }
            }
        }
    }

    fn function_keyword(&mut self) -> Result<Stage, ParseError> {
        self.skip_blanks();
        let name = self.word()?.map(|w| literal_text(&w)).unwrap_or_default();
        self.skip_blanks();
        self.eat("()");
        Ok(Stage::FuncDef(name))
    }

    /// `[[ ... ]]`: `<`, `>`, `&&`, `||` inside are operators, not redirects or lists.
    fn test_expression(&mut self) -> Result<Stage, ParseError> {
        let mut words = vec![lit("[[")];
        loop {
            self.skip_blanks();
            match self.peek() {
                None | Some('\n') => return Err(ParseError::Unterminated("[[")),
                Some(c @ ('<' | '>' | '&' | '|' | '(' | ')' | '!' | ';')) => {
                    self.i += 1;
                    words.push(lit(&c.to_string()));
                }
                Some(c) => {
                    let word = self.word()?.ok_or(ParseError::Unexpected(c))?;
                    let end = word.keyword() == Some("]]");
                    words.push(word);
                    if end {
                        return Ok(Stage::Simple(Simple {
                            words,
                            ..Simple::default()
                        }));
                    }
                }
            }
        }
    }

    fn redirect(&mut self) -> Result<Option<Redirect>, ParseError> {
        let save = self.i;
        while self.peek().is_some_and(|c| c.is_ascii_digit()) {
            self.i += 1;
        }
        if self.i > save && !matches!(self.peek(), Some('<' | '>')) {
            self.i = save;
            return Ok(None);
        }
        let op = if self.eat("&>>") || self.eat("&>") {
            RedirOp::OutErr
        } else if self.eat("<<<") {
            RedirOp::HereString
        } else if self.peek() == Some('<') && self.peek_at(1) == Some('<') {
            RedirOp::HereDoc
        } else if self.eat("<>") {
            RedirOp::ReadWrite
        } else if self.eat("<&") || self.eat(">&") {
            RedirOp::Dup
        } else if self.eat("<") {
            RedirOp::In
        } else if self.eat(">>") {
            RedirOp::Append
        } else if self.eat(">|") || self.eat(">") {
            RedirOp::Out
        } else {
            self.i = save;
            return Ok(None);
        };
        if op == RedirOp::HereDoc {
            return self.heredoc().map(Some);
        }
        self.skip_blanks();
        let target = self.word()?.ok_or(ParseError::MissingCommand)?;
        Ok(Some(Redirect {
            op,
            target,
            body: None,
        }))
    }

    fn heredoc(&mut self) -> Result<Redirect, ParseError> {
        self.i += 2;
        let strip_tabs = self.eat("-");
        self.skip_blanks();
        let delimiter = self.word()?.ok_or(ParseError::MissingCommand)?;
        let quoted = delimiter
            .parts
            .iter()
            .any(|p| matches!(p, Part::Lit { quoted: true, .. }));
        let delim = literal_text(&delimiter);
        let body_text = self.read_heredoc_body(&delim, strip_tabs);
        let body = if quoted {
            lit_quoted(&body_text)
        } else {
            let chars: Vec<char> = body_text.chars().collect();
            let mut sub = Parser::new(&chars, self.depth);
            sub.enter()?;
            Word {
                parts: sub.dq_parts(None)?,
            }
        };
        Ok(Redirect {
            op: RedirOp::HereDoc,
            target: delimiter,
            body: Some(body),
        })
    }

    /// The body starts on the line after the current one; a missing delimiter ends it at EOF, as bash does.
    fn read_heredoc_body(&mut self, delim: &str, strip_tabs: bool) -> String {
        let Some(nl) = (self.i..self.s.len()).find(|&k| self.s[k] == '\n') else {
            return String::new();
        };
        let mut k = self.resume_after.get(&nl).copied().unwrap_or(nl + 1);
        let mut body = String::new();
        while k < self.s.len() {
            let end = (k..self.s.len())
                .find(|&j| self.s[j] == '\n')
                .unwrap_or(self.s.len());
            let line: String = self.s[k..end].iter().collect();
            let line = if strip_tabs {
                line.trim_start_matches('\t').to_string()
            } else {
                line
            };
            k = end + 1;
            if line == delim {
                break;
            }
            body.push_str(&line);
            body.push('\n');
        }
        self.resume_after.insert(nl, k.min(self.s.len()));
        body
    }

    fn word(&mut self) -> Result<Option<Word>, ParseError> {
        let start = self.i;
        let mut parts = Vec::new();
        while let Some(c) = self.peek() {
            match c {
                ' ' | '\t' | '\r' | '\n' | ';' | '&' | '|' | ')' | '(' => break,
                '<' | '>' if parts.is_empty() && self.peek_at(1) == Some('(') => {
                    self.i += 2;
                    parts.push(Part::ProcSubst(self.script(true)?));
                }
                '<' | '>' => break,
                '\\' if self.literal_backslash => {
                    self.i += 1;
                    push_lit(&mut parts, '\\', false);
                }
                '\\' => {
                    self.i += 1;
                    match self.peek() {
                        None => push_lit(&mut parts, '\\', false),
                        Some('\n') => self.i += 1,
                        Some(x) => {
                            self.i += 1;
                            push_lit(&mut parts, x, true);
                        }
                    }
                }
                '\'' => {
                    self.i += 1;
                    let text = self.until('\'', "'")?;
                    push_str(&mut parts, &text, true);
                }
                '"' => {
                    self.i += 1;
                    let inner = self.dq_parts(Some('"'))?;
                    parts.extend(inner);
                }
                '$' => self.dollar(false, &mut parts)?,
                '`' => {
                    self.i += 1;
                    parts.push(self.backtick(false)?);
                }
                '*' | '?' | '[' => {
                    self.i += 1;
                    parts.push(Part::Glob(c));
                }
                '~' if parts.is_empty() => {
                    self.i += 1;
                    parts.push(Part::Tilde);
                }
                '{' => match self.brace()? {
                    Some(part) => parts.push(part),
                    None => {
                        self.i += 1;
                        push_lit(&mut parts, c, false);
                    }
                },
                _ => {
                    self.i += 1;
                    push_lit(&mut parts, c, false);
                }
            }
        }
        Ok((self.i > start).then_some(Word { parts }))
    }

    /// Double-quoted text up to `term`, or to the end for here-document bodies.
    fn dq_parts(&mut self, term: Option<char>) -> Result<Vec<Part>, ParseError> {
        let mut parts = Vec::new();
        loop {
            match self.peek() {
                None if term.is_some() => return Err(ParseError::Unterminated("\"")),
                None => return Ok(parts),
                Some(c) if Some(c) == term => {
                    self.i += 1;
                    return Ok(parts);
                }
                Some('\\') => match self.peek_at(1) {
                    Some(n @ ('$' | '`' | '"' | '\\')) => {
                        self.i += 2;
                        push_lit(&mut parts, n, true);
                    }
                    Some('\n') => self.i += 2,
                    _ => {
                        self.i += 1;
                        push_lit(&mut parts, '\\', true);
                    }
                },
                Some('$') => self.dollar(true, &mut parts)?,
                Some('`') => {
                    self.i += 1;
                    parts.push(self.backtick(true)?);
                }
                Some(c) => {
                    self.i += 1;
                    push_lit(&mut parts, c, true);
                }
            }
        }
    }

    fn dollar(&mut self, quoted: bool, parts: &mut Vec<Part>) -> Result<(), ParseError> {
        self.i += 1;
        match self.peek() {
            Some('(') if self.peek_at(1) == Some('(') => {
                self.i += 2;
                parts.push(Part::Arith(self.until_double_paren()?));
            }
            Some('(') => {
                self.i += 1;
                parts.push(Part::Subst {
                    script: self.script(true)?,
                    quoted,
                });
            }
            Some('{') => {
                self.i += 1;
                let body = self.brace_body()?;
                parts.push(self.parameter(&body, quoted)?);
            }
            Some('\'') if !quoted => {
                self.i += 1;
                let raw = self.until_ansi_quote()?;
                push_str(parts, &escape::decode(&raw), true);
            }
            Some('"') if !quoted => {
                self.i += 1;
                parts.extend(self.dq_parts(Some('"'))?);
            }
            Some(c) if c.is_ascii_alphabetic() || c == '_' => {
                let start = self.i;
                while self
                    .peek()
                    .is_some_and(|c| c.is_ascii_alphanumeric() || c == '_')
                {
                    self.i += 1;
                }
                let mut name: String = self.s[start..self.i].iter().collect();
                if let Some(ps) = self.powershell_env(&name) {
                    name = ps;
                }
                parts.push(Part::Var {
                    name,
                    quoted,
                    modified: false,
                    nested: Vec::new(),
                });
            }
            Some(c) if c.is_ascii_digit() || "@*#?$!-".contains(c) => {
                self.i += 1;
                parts.push(Part::Var {
                    name: c.to_string(),
                    quoted,
                    modified: false,
                    nested: Vec::new(),
                });
            }
            _ => push_lit(parts, '$', quoted),
        }
        Ok(())
    }

    /// PowerShell `$env:NAME` after `$env` was read: one variable, named `env:name` (case-insensitive).
    fn powershell_env(&mut self, name: &str) -> Option<String> {
        let starts_ident = |c: Option<char>| c.is_some_and(|c| c.is_ascii_alphabetic() || c == '_');
        if !name.eq_ignore_ascii_case("env")
            || self.peek() != Some(':')
            || !starts_ident(self.peek_at(1))
        {
            return None;
        }
        self.i += 1;
        let start = self.i;
        while self
            .peek()
            .is_some_and(|c| c.is_ascii_alphanumeric() || c == '_')
        {
            self.i += 1;
        }
        let var: String = self.s[start..self.i].iter().collect();
        Some(format!("env:{}", var.to_ascii_lowercase()))
    }

    /// `${name}`, `${name:-word}`, `${!name}` … The word after an operator may hold `$(...)`, which runs.
    fn parameter(&mut self, body: &str, quoted: bool) -> Result<Part, ParseError> {
        let indirect = body.starts_with('!') || body.starts_with('#');
        let rest = body.trim_start_matches(['!', '#']);
        let name_len = rest
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
            .count()
            .max(usize::from(!rest.is_empty()));
        let name: String = rest.chars().take(name_len).collect();
        let tail: String = rest.chars().skip(name_len).collect();
        let mut nested = Vec::new();
        if tail.contains('$') || tail.contains('`') {
            let chars: Vec<char> = tail.chars().collect();
            let mut sub = Parser::new(&chars, self.depth);
            sub.enter()?;
            collect_scripts(&sub.dq_parts(None)?, &mut nested);
        }
        Ok(Part::Var {
            name,
            quoted,
            modified: indirect || !tail.is_empty(),
            nested,
        })
    }

    fn brace_body(&mut self) -> Result<String, ParseError> {
        let start = self.i;
        let mut depth = 1;
        while let Some(c) = self.peek() {
            self.i += 1;
            match c {
                '\\' => self.i += 1,
                '{' => depth += 1,
                '}' => {
                    depth -= 1;
                    if depth == 0 {
                        return Ok(self.s[start..self.i - 1].iter().collect());
                    }
                }
                _ => {}
            }
        }
        Err(ParseError::Unterminated("${"))
    }

    fn backtick(&mut self, quoted: bool) -> Result<Part, ParseError> {
        let mut inner = String::new();
        loop {
            match self.peek() {
                None => return Err(ParseError::Unterminated("`")),
                Some('`') => {
                    self.i += 1;
                    break;
                }
                Some('\\') if matches!(self.peek_at(1), Some('`' | '\\' | '$')) => {
                    inner.push(self.s[self.i + 1]);
                    self.i += 2;
                }
                Some(c) => {
                    inner.push(c);
                    self.i += 1;
                }
            }
        }
        let shell = if self.literal_backslash {
            ShellKind::Pwsh
        } else {
            ShellKind::Bash
        };
        Ok(Part::Subst {
            script: parse_at(&inner, self.depth, shell)?,
            quoted,
        })
    }

    /// `{a,b}` alternatives (or `{1..9}` sequences, kept as a glob); `None` leaves `{` literal.
    fn brace(&mut self) -> Result<Option<Part>, ParseError> {
        let mut depth = 0;
        let mut commas = Vec::new();
        let mut close = None;
        for k in self.i..self.s.len() {
            match self.s[k] {
                '{' => depth += 1,
                '}' => {
                    depth -= 1;
                    if depth == 0 {
                        close = Some(k);
                        break;
                    }
                }
                ',' if depth == 1 => commas.push(k),
                ' ' | '\t' | '\n' | ';' | '&' | '|' | '<' | '>' | '(' | ')' | '\'' | '"' | '\\'
                | '$' | '`' => return Ok(None),
                _ => {}
            }
        }
        let Some(close) = close else { return Ok(None) };
        if commas.is_empty() {
            let body: String = self.s[self.i + 1..close].iter().collect();
            if !body.contains("..") {
                return Ok(None);
            }
            self.i = close + 1;
            return Ok(Some(Part::Glob('{')));
        }
        let mut bounds = vec![self.i];
        bounds.extend(&commas);
        bounds.push(close);
        let mut words = Vec::new();
        for pair in bounds.windows(2) {
            let alt = &self.s[pair[0] + 1..pair[1]];
            let mut sub = Parser::new(alt, self.depth);
            words.push(sub.word()?.unwrap_or_default());
        }
        self.i = close + 1;
        Ok(Some(Part::Brace(words)))
    }

    fn until(&mut self, end: char, what: &'static str) -> Result<String, ParseError> {
        let start = self.i;
        while let Some(c) = self.peek() {
            self.i += 1;
            if c == end {
                return Ok(self.s[start..self.i - 1].iter().collect());
            }
        }
        Err(ParseError::Unterminated(what))
    }

    fn until_ansi_quote(&mut self) -> Result<String, ParseError> {
        let start = self.i;
        while let Some(c) = self.peek() {
            self.i += 1;
            match c {
                '\\' => self.i += 1,
                '\'' => return Ok(self.s[start..self.i - 1].iter().collect()),
                _ => {}
            }
        }
        Err(ParseError::Unterminated("$'"))
    }

    fn until_double_paren(&mut self) -> Result<String, ParseError> {
        let start = self.i;
        let mut depth = 0usize;
        while let Some(c) = self.peek() {
            match c {
                '(' => depth += 1,
                ')' if depth == 0 && self.peek_at(1) == Some(')') => {
                    let text = self.s[start..self.i].iter().collect();
                    self.i += 2;
                    return Ok(text);
                }
                ')' => depth = depth.saturating_sub(1),
                _ => {}
            }
            self.i += 1;
        }
        Err(ParseError::Unterminated("(("))
    }
}

/// `$env:NAME=value`: sets a variable, as PowerShell does (in bash it is a harmless unknown command).
fn powershell_env_assignment(word: &Word) -> Option<(String, Word)> {
    let [Part::Var {
        name,
        quoted: false,
        ..
    }, Part::Lit {
        text,
        quoted: false,
    }, rest @ ..] = word.parts.as_slice()
    else {
        return None;
    };
    let value = text
        .strip_prefix('=')
        .filter(|_| name.starts_with("env:"))?;
    let mut parts = vec![Part::Lit {
        text: value.to_string(),
        quoted: false,
    }];
    parts.extend(rest.iter().cloned());
    Some((name.clone(), Word { parts }))
}

fn push_lit(parts: &mut Vec<Part>, c: char, quoted: bool) {
    if let Some(Part::Lit { text, quoted: q }) = parts.last_mut() {
        if *q == quoted {
            text.push(c);
            return;
        }
    }
    parts.push(Part::Lit {
        text: c.to_string(),
        quoted,
    });
}

fn push_str(parts: &mut Vec<Part>, s: &str, quoted: bool) {
    if s.is_empty() {
        parts.push(Part::Lit {
            text: String::new(),
            quoted,
        });
    }
    s.chars().for_each(|c| push_lit(parts, c, quoted));
}

fn lit(text: &str) -> Word {
    Word {
        parts: vec![Part::Lit {
            text: text.into(),
            quoted: false,
        }],
    }
}

fn lit_quoted(text: &str) -> Word {
    Word {
        parts: vec![Part::Lit {
            text: text.into(),
            quoted: true,
        }],
    }
}

/// Literal characters of a word, ignoring expansions (for names and delimiters).
fn literal_text(word: &Word) -> String {
    word.parts
        .iter()
        .filter_map(|p| match p {
            Part::Lit { text, .. } => Some(text.as_str()),
            _ => None,
        })
        .collect()
}

fn collect_scripts(parts: &[Part], out: &mut Vec<Script>) {
    for part in parts {
        match part {
            Part::Subst { script, .. } | Part::ProcSubst(script) => out.push(script.clone()),
            Part::Var { nested, .. } => out.extend(nested.iter().cloned()),
            _ => {}
        }
    }
}
