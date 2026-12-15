use crate::policy::shell::{parse, ParseError, Part, Stage};

fn first_words(src: &str) -> Vec<String> {
    let script = parse(src).unwrap();
    let Stage::Simple(sc) = &script.pipelines[0].stages[0] else {
        panic!("not a simple command")
    };
    sc.words
        .iter()
        .map(|w| {
            w.parts
                .iter()
                .map(|p| match p {
                    Part::Lit { text, .. } => text.clone(),
                    _ => "<x>".into(),
                })
                .collect()
        })
        .collect()
}

#[test]
fn fr_exec_07_quotes_and_escapes_are_removed_like_the_shell_does() {
    let words = first_words(r#"r'm' -"r"f \/ $'\x2f'"#);

    assert_eq!(words, ["rm", "-rf", "/", "/"]);
}

#[test]
fn fr_exec_07_pipes_and_lists_split_into_pipelines_and_stages() {
    let script = parse("ls | wc -l && echo ok; pwd || true").unwrap();

    let stages: Vec<usize> = script.pipelines.iter().map(|p| p.stages.len()).collect();
    assert_eq!(stages, [2, 1, 1, 1]);
}

#[test]
fn fr_exec_07_substitutions_subshells_and_process_substitution_are_parsed_as_code() {
    let script = parse("echo $(whoami) `id` <(uname); ( cd /tmp; ls )").unwrap();

    let Stage::Simple(sc) = &script.pipelines[0].stages[0] else {
        panic!()
    };
    let kinds: Vec<&str> = sc.words[1..]
        .iter()
        .map(|w| match &w.parts[0] {
            Part::Subst { .. } => "subst",
            Part::ProcSubst(_) => "proc",
            _ => "other",
        })
        .collect();
    assert_eq!(kinds, ["subst", "subst", "proc"]);
    assert!(matches!(script.pipelines[1].stages[0], Stage::Group(..)));
}

#[test]
fn fr_exec_07_here_document_body_is_kept_for_the_command_that_reads_it() {
    let script = parse("bash <<EOF\nrm -rf /\nEOF\necho after").unwrap();

    let Stage::Simple(sc) = &script.pipelines[0].stages[0] else {
        panic!()
    };
    assert!(sc.redirects[0].body.is_some());
    assert_eq!(script.pipelines.len(), 2);
}

#[test]
fn fr_exec_07_broken_syntax_is_an_error_not_a_guess() {
    let cases = [
        ("echo \"abc", ParseError::Unterminated("\"")),
        ("echo 'abc", ParseError::Unterminated("'")),
        ("echo $(ls", ParseError::Unterminated("(")),
        ("ls |", ParseError::MissingCommand),
        ("ls &&", ParseError::MissingCommand),
        ("echo a )", ParseError::Unexpected(')')),
    ];

    for (src, expected) in cases {
        assert_eq!(parse(src), Err(expected), "{src}");
    }
}

#[test]
fn fr_exec_07_nesting_beyond_the_limit_is_refused() {
    let deep = format!("{}ls{}", "$(echo ".repeat(20), ")".repeat(20));

    assert_eq!(parse(&deep), Err(ParseError::TooDeep));
}
