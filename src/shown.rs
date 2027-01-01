//! What a step did and gave, in a form that is easy to read on the screen.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Same,
    Gone,
    New,
}

/// Comparing more pairs of lines than this takes too long to do while drawing.
const PAIRS: usize = 250_000;

/// The file and, when it was changed and not written anew, its lines before and after.
pub fn change(detail: &str) -> Option<(&str, Vec<(Side, String)>)> {
    let (file, lines) = detail.split_once("\n\n")?;
    let (mut old, mut new) = (Vec::new(), Vec::new());
    for line in lines.split('\n') {
        let side = match line.as_bytes().first()? {
            b'-' if new.is_empty() => &mut old,
            b'+' => &mut new,
            _ => return None,
        };
        side.push(line[1..].strip_prefix(' ').unwrap_or(&line[1..]));
    }
    if old.is_empty() || new.is_empty() {
        return None;
    }
    let nothing = |side: &Vec<&str>| side.iter().all(|line| line.trim().is_empty());
    if nothing(&old) {
        old.clear();
    }
    if nothing(&new) {
        new.clear();
    }
    let filled = old
        .iter()
        .chain(&new)
        .filter(|line| !line.trim().is_empty());
    let indent = |line: &&str| line.len() - line.trim_start_matches([' ', '\t']).len();
    let indent = filled.map(indent).min().unwrap_or(0);
    let mut blocks: Vec<(Side, String)> = Vec::new();
    for (side, line) in compare(&old, &new) {
        let line = line.get(indent..).unwrap_or_default();
        match blocks.last_mut() {
            Some((last, text)) if *last == side => {
                text.push('\n');
                text.push_str(line);
            }
            _ => blocks.push((side, line.into())),
        }
    }
    Some((file, blocks))
}

/// How many lines of a file a step wrote.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lines {
    Changed { new: usize, gone: usize },
    Whole(usize),
}

pub fn lines(detail: &str) -> Option<Lines> {
    let Some((_, blocks)) = change(detail) else {
        let (_, text) = detail.split_once("\n\n")?;
        return Some(Lines::Whole(text.lines().count()));
    };
    let count = |side: Side| {
        let blocks = blocks.iter().filter(|(of, _)| *of == side);
        blocks.map(|(_, text)| text.split('\n').count()).sum()
    };
    let (new, gone) = (count(Side::New), count(Side::Gone));
    Some(Lines::Changed { new, gone })
}

fn compare<'a>(old: &[&'a str], new: &[&'a str]) -> Vec<(Side, &'a str)> {
    let mut told = Vec::new();
    if old.len() * new.len() > PAIRS {
        told.extend(old.iter().map(|line| (Side::Gone, *line)));
        told.extend(new.iter().map(|line| (Side::New, *line)));
        return told;
    }
    // How many lines the rest of both have in common.
    let mut common = vec![vec![0u32; new.len() + 1]; old.len() + 1];
    for i in (0..old.len()).rev() {
        for j in (0..new.len()).rev() {
            common[i][j] = match old[i] == new[j] {
                true => common[i + 1][j + 1] + 1,
                false => common[i + 1][j].max(common[i][j + 1]),
            };
        }
    }
    let (mut i, mut j) = (0, 0);
    while i < old.len() || j < new.len() {
        if i < old.len() && j < new.len() && old[i] == new[j] {
            told.push((Side::Same, old[i]));
            (i, j) = (i + 1, j + 1);
        } else if j == new.len() || (i < old.len() && common[i + 1][j] >= common[i][j + 1]) {
            told.push((Side::Gone, old[i]));
            i += 1;
        } else {
            told.push((Side::New, new[j]));
            j += 1;
        }
    }
    told
}

/// An `echo` whose output only says again what already stands in the command.
pub fn says_itself(command: &str, output: &str) -> bool {
    let Some(said) = command.trim().strip_prefix("echo ") else {
        return false;
    };
    let said = said.trim();
    let bare = ['"', '\'']
        .iter()
        .find_map(|quote| said.strip_prefix(*quote)?.strip_suffix(*quote));
    bare.unwrap_or(said) == output.trim()
}

/// Output in parts; true for a table, whose columns are brought close together.
pub fn parts(output: &str) -> Vec<(bool, String)> {
    let mut parts: Vec<(bool, Vec<&str>)> = Vec::new();
    for line in output.lines() {
        let line = line.trim_end();
        let table = line.trim_start().contains("   ") && !line.contains('\t');
        // A row whose cells happen to fill their columns still belongs to its table.
        let row = table || line.trim_start().contains("  ");
        match parts.last_mut() {
            Some((true, lines)) if row => lines.push(line),
            Some((false, lines)) if !table => lines.push(line),
            _ => parts.push((table, vec![line])),
        }
    }
    let told = parts.into_iter().map(|(table, lines)| match table {
        true => (true, closer(&lines)),
        false => (false, lines.join("\n")),
    });
    told.collect()
}

fn closer(lines: &[&str]) -> String {
    let lines: Vec<Vec<char>> = lines.iter().map(|line| line.chars().collect()).collect();
    let width = lines.iter().map(Vec::len).max().unwrap_or(0);
    let mut kept = Vec::new();
    let (mut begun, mut gap) = (false, 0);
    for column in 0..width {
        let blank = |line: &Vec<char>| line.get(column).is_none_or(|c| *c == ' ');
        gap = if lines.iter().all(blank) { gap + 1 } else { 0 };
        begun |= gap == 0;
        if !begun || gap <= 2 {
            kept.push(column);
        }
    }
    let lines = lines.iter().map(|line| {
        let line: String = kept.iter().filter_map(|column| line.get(*column)).collect();
        line.trim_end().to_string()
    });
    lines.collect::<Vec<_>>().join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_change_is_told_by_its_lines() {
        let detail = "/a/b.py\n\n-     x = 1\n-     y = 2\n- \n-       z\n+     x = 1\n+     y = 3\n+ \n+       z";
        let (file, blocks) = change(detail).unwrap();
        assert_eq!(file, "/a/b.py");
        let told: Vec<_> = blocks.iter().map(|(s, t)| (*s, t.as_str())).collect();
        assert_eq!(
            told,
            [
                (Side::Same, "x = 1"),
                (Side::Gone, "y = 2"),
                (Side::New, "y = 3"),
                (Side::Same, "\n  z"),
            ]
        );
        let (_, added) = change("/a\n\n- \n+ yeni").unwrap();
        assert_eq!(added, [(Side::New, "yeni".to_string())]);
        let (_, removed) = change("/a\n\n- eski\n+ ").unwrap();
        assert_eq!(removed, [(Side::Gone, "eski".to_string())]);
        assert_eq!(change("/a/liste.md\n\n- süt\n- ekmek"), None);
        assert_eq!(change("/a/b.py\n\nprint(1)"), None);
        assert_eq!(change("/a/b.py"), None);
        assert_eq!(lines(detail), Some(Lines::Changed { new: 1, gone: 1 }));
        assert_eq!(lines("/a/b.py\n\nbir\n\niki"), Some(Lines::Whole(3)));
        assert_eq!(lines("/a/b.py"), None);
    }

    #[test]
    fn an_echo_is_not_told_twice() {
        assert!(says_itself("echo \"== kopya\"", "== kopya\n"));
        assert!(says_itself("echo bitti", "bitti"));
        assert!(!says_itself("echo \"kod: $?\"", "kod: 0"));
        assert!(!says_itself("ls", "ls"));
    }

    #[test]
    fn a_single_row_is_a_table_too() {
        let row = format!("ag/izin{}kume=kopya{}22h", " ".repeat(50), " ".repeat(40));
        assert_eq!(parts(&row), [(true, "ag/izin  kume=kopya  22h".into())]);
    }

    #[test]
    fn a_table_comes_closer_together() {
        let output = "bakıyorum\nNAME           TYPE        AGE\nçay            ClusterIP   2d\nuzun-bir-isim  ClusterIP   126d\nbitti";
        let told = parts(output);
        assert_eq!(told[0], (false, "bakıyorum".into()));
        let table = "NAME           TYPE       AGE\nçay            ClusterIP  2d\nuzun-bir-isim  ClusterIP  126d";
        assert_eq!(told[1], (true, table.into()));
        assert_eq!(told[2], (false, "bitti".into()));
        let code = "def a():\n    return 1\n\n        x";
        assert_eq!(parts(code), [(false, code.to_string())]);
    }
}
