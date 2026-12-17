//! FR-FS-05: the line diff shown before an asked write. `-` old line, `+` new line, ` ` same.

/// Above this many line pairs the table would be large, so the diff shows old out, new in.
const MAX_CELLS: usize = 4_000_000;

pub fn line_diff(old: &str, new: &str) -> String {
    let (a, b): (Vec<&str>, Vec<&str>) = (old.lines().collect(), new.lines().collect());
    if a.len() * b.len() > MAX_CELLS {
        return whole_swap(&a, &b);
    }
    let lcs = lcs_table(&a, &b);
    let (mut i, mut j, mut out) = (0, 0, String::new());
    while i < a.len() || j < b.len() {
        if i < a.len() && j < b.len() && a[i] == b[j] {
            push(&mut out, ' ', a[i]);
            (i, j) = (i + 1, j + 1);
        } else if i < a.len() && (j == b.len() || lcs[i + 1][j] >= lcs[i][j + 1]) {
            push(&mut out, '-', a[i]);
            i += 1;
        } else {
            push(&mut out, '+', b[j]);
            j += 1;
        }
    }
    out
}

/// `t[i][j]` = longest common run of `a[i..]` and `b[j..]`.
fn lcs_table(a: &[&str], b: &[&str]) -> Vec<Vec<usize>> {
    let mut t = vec![vec![0; b.len() + 1]; a.len() + 1];
    for i in (0..a.len()).rev() {
        for j in (0..b.len()).rev() {
            t[i][j] = if a[i] == b[j] {
                t[i + 1][j + 1] + 1
            } else {
                t[i + 1][j].max(t[i][j + 1])
            };
        }
    }
    t
}

fn whole_swap(a: &[&str], b: &[&str]) -> String {
    let mut out = String::new();
    a.iter().for_each(|l| push(&mut out, '-', l));
    b.iter().for_each(|l| push(&mut out, '+', l));
    out
}

fn push(out: &mut String, mark: char, line: &str) {
    out.push(mark);
    out.push_str(line);
    out.push('\n');
}
