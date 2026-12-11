//! The code of a c++ file as `cpp_macro::blank` reads it: comments, string
//! and char literals hidden, every byte at its offset. anagnosis
//! units/cpp_macros.py's `_code` and `_starts_declaration` are the twins.

#[cfg(test)]
thread_local! {
    /// Bytes `run_start` walked back over, so a test can see it stays linear.
    static RUN_STEPS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

fn is_ident(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

/// `src` with its comments turned into spaces and its string, raw string and
/// char literals into 0x01 bytes, line breaks kept. A `'` after a number is a
/// digit separator (`1'000`): the run of identifier bytes, `.` and `'` before
/// it starts with a digit.
pub(crate) fn code(src: &[u8]) -> Vec<u8> {
    let mut out = src.to_vec();
    let mut i = 0;
    // the last `'` looked at and where the run before it starts: a run
    // reaching that `'` starts there too, so each byte is walked back over once
    let mut last: Option<(usize, usize)> = None;
    while i < src.len() {
        let at = i;
        let (end, fill) = match src[at] {
            b'/' if src.get(at + 1) == Some(&b'/') => (line_comment_end(src, at), b' '),
            b'/' if src.get(at + 1) == Some(&b'*') => {
                let close = src[at + 2..].windows(2).position(|w| w == b"*/");
                (close.map_or(src.len(), |c| at + 2 + c + 2), b' ')
            }
            b'\'' => {
                let run = run_start(src, at, last);
                last = Some((at, run));
                if run < at && src[run].is_ascii_digit() {
                    i += 1;
                    continue;
                }
                (quoted_end(src, at), 1)
            }
            b'"' => (raw_end(src, at).unwrap_or_else(|| quoted_end(src, at)), 1),
            _ => {
                i += 1;
                continue;
            }
        };
        out[at..end]
            .iter_mut()
            .filter(|b| **b != b'\n')
            .for_each(|b| *b = fill);
        i = end;
    }
    out
}

/// Where the run of identifier bytes, `.` and `'` ending before `at` starts,
/// taken from `last` (a `'` and its run's start) once the walk reaches it.
fn run_start(src: &[u8], at: usize, last: Option<(usize, usize)>) -> usize {
    let mut run = at;
    while run > 0 && (is_ident(src[run - 1]) || matches!(src[run - 1], b'.' | b'\'')) {
        if let Some((_, start)) = last.filter(|&(quote, _)| quote == run - 1) {
            return start;
        }
        #[cfg(test)]
        RUN_STEPS.with(|c| c.set(c.get() + 1));
        run -= 1;
    }
    run
}

/// The end of the `//` comment at `at`: its line break, past every line a
/// `\` continues it onto.
fn line_comment_end(src: &[u8], at: usize) -> usize {
    let mut end = at;
    loop {
        let Some(nl) = src[end..].iter().position(|&b| b == b'\n') else {
            return src.len();
        };
        end += nl;
        let back = if src[end - 1] == b'\r' { end - 1 } else { end };
        if back < at + 3 || src[back - 1] != b'\\' {
            return end;
        }
        end += 1;
    }
}

/// The end of the string or char literal whose quote is at `at`: past its
/// closing quote, or at the line break or the end of `src` that cuts it short.
fn quoted_end(src: &[u8], at: usize) -> usize {
    let mut i = at + 1;
    while i < src.len() {
        match src[i] {
            b'\\' => i += 2,
            b'\n' => return i,
            q if q == src[at] => return i + 1,
            _ => i += 1,
        }
    }
    src.len()
}

/// The end of the raw string whose `"` is at `at`; `None` when it opens none.
fn raw_end(src: &[u8], at: usize) -> Option<usize> {
    [b"R".as_slice(), b"u8R", b"uR", b"UR", b"LR"]
        .iter()
        .any(|p| src[..at].ends_with(p) && (at == p.len() || !is_ident(src[at - p.len() - 1])))
        .then_some(())?;
    let paren = at + 1 + src[at + 1..].iter().take(17).position(|&b| b == b'(')?;
    let delim = &src[at + 1..paren];
    if delim.iter().any(|b| b" ()\\\t\x0b\x0c\r\n".contains(b)) {
        return None;
    }
    let close = [b")", delim, b"\""].concat();
    Some(
        src[paren + 1..]
            .windows(close.len())
            .position(|w| w == close)
            .map_or(src.len(), |c| paren + 1 + c + close.len()),
    )
}

/// Whether the byte before `at` glues it to a word: an identifier byte, `:`
/// or a non-ASCII byte.
pub(crate) fn glued(code: &[u8], at: usize) -> bool {
    at > 0 && {
        let before = code[at - 1];
        is_ident(before) || before == b':' || !before.is_ascii()
    }
}

/// Whether a declaration can start at `at` of `code`: at the start of the
/// file or a line, or after `;`, `{`, `}`, `]`, a template head's `>` or an
/// access specifier's `:`; never after `?` or `case`.
pub(crate) fn starts_declaration(code: &[u8], at: usize) -> bool {
    let blank = |b: u8| matches!(b, b' ' | b'\t' | b'\r' | b'\n' | 0x0b | 0x0c);
    let before = |end: usize| {
        code[..end]
            .iter()
            .rposition(|&b| !blank(b))
            .map_or(0, |p| p + 1)
    };
    let word = |end: usize| {
        let start = code[..end]
            .iter()
            .rposition(|&b| !is_ident(b))
            .map_or(0, |p| p + 1);
        &code[start..end]
    };
    let j = before(at);
    if j == 0 {
        return true;
    }
    match code[j - 1] {
        b':' => matches!(
            word(before(j - 1)),
            b"public" | b"protected" | b"private" | b"slots" | b"Q_SLOTS"
        ),
        b'?' => false,
        _ if word(j) == b"case" => false,
        b'>' => code[j..at].contains(&b'\n') || template_head(code, j - 1),
        p => code[j..at].contains(&b'\n') || b";{}]".contains(&p),
    }
}

/// Whether the `>` at `at` closes a `template <…>` head: its `<` within 256
/// bytes, no `;{}` between, after the word `template`.
fn template_head(code: &[u8], at: usize) -> bool {
    let mut depth = 0;
    for k in (at.saturating_sub(256)..=at).rev() {
        match code[k] {
            b'>' => depth += 1,
            b'<' => depth -= 1,
            b';' | b'{' | b'}' => return false,
            _ => continue,
        }
        if depth == 0 {
            let end = code[..k]
                .iter()
                .rposition(|b| !b.is_ascii_whitespace())
                .map_or(0, |p| p + 1);
            return code[..end].ends_with(b"template") && (end == 8 || !is_ident(code[end - 9]));
        }
    }
    false
}

/// Which lines of a text are preprocessor lines: a line starting with `#`
/// past ` \t\v\f\r`, and every line a `\` continues it to.
pub(crate) struct Lines {
    starts: Vec<usize>,
    directive: Vec<bool>,
}

impl Lines {
    pub(crate) fn new(text: &[u8]) -> Self {
        let starts: Vec<usize> = std::iter::once(0)
            .chain((0..text.len()).filter(|&i| text[i] == b'\n').map(|i| i + 1))
            .collect();
        let mut directive: Vec<bool> = Vec::with_capacity(starts.len());
        for &at in &starts {
            let continued = text[..at].ends_with(b"\\\n") || text[..at].ends_with(b"\\\r\n");
            let hash = text[at..]
                .iter()
                .find(|&&b| !matches!(b, b' ' | b'\t' | 0x0b | 0x0c | b'\r'))
                == Some(&b'#');
            directive.push(match directive.last() {
                Some(&d) if continued => d,
                _ => hash,
            });
        }
        Lines { starts, directive }
    }

    /// Whether byte `at` sits on a preprocessor line.
    pub(crate) fn directive(&self, at: usize) -> bool {
        self.directive[self.starts.partition_point(|&s| s <= at) - 1]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn code_keeps_every_offset_and_line_break() {
        for (src, want) in [
            ("#error don't\nint x;", "#error don\x01\x01\nint x;"),
            ("#include <it's>\nA", "#include <it\x01\x01\x01\nA"),
            ("int n = 1'000'000;", "int n = 1'000'000;"),
            (
                "auto n = 0x1'F'u; char c = 'x';",
                "auto n = 0x1'F'u; char c = \x01\x01\x01;",
            ),
            ("a // b \\\n c\nd", "a       \n  \nd"),
            ("a /* b\n c */ d", "a     \n      d"),
            (
                "s = \"a \\\" b\"; t",
                "s = \x01\x01\x01\x01\x01\x01\x01\x01; t",
            ),
            (
                "R\"x(a \"\n b)x\" c",
                "R\x01\x01\x01\x01\x01\x01\n\x01\x01\x01\x01\x01 c",
            ),
            ("q = '\\''; r", "q = \x01\x01\x01\x01; r"),
            ("x = \"open\ny", "x = \x01\x01\x01\x01\x01\ny"),
        ] {
            let got = code(src.as_bytes());
            assert_eq!(got.len(), src.len(), "{src:?}");
            assert_eq!(String::from_utf8_lossy(&got), want, "{src:?}");
        }
    }

    #[test]
    fn a_declaration_starts_after_a_statement_or_an_access_specifier_only() {
        let starts = |src: &str| starts_declaration(src.as_bytes(), src.find("FOO").expect("FOO"));
        for yes in [
            "FOO",
            "int x;  FOO",
            "{ FOO",
            "} FOO",
            "[[nodiscard]] FOO",
            "template <class T> FOO",
            "template <class T, class U = std::vector<T>> FOO",
            "public: FOO",
            "public slots:\n FOO",
            "x\n  FOO",
        ] {
            assert!(starts(yes), "{yes:?}");
        }
        for no in [
            "case X: FOO",
            "c ? FOO",
            "c ?\n FOO",
            "case\nFOO",
            "a::b: FOO",
            "f(x, FOO",
            "= FOO",
            "x = c > FOO",
            "a<b> FOO",
            "mytemplate <class T> FOO",
        ] {
            assert!(!starts(no), "{no:?}");
        }
    }

    #[test]
    fn code_walks_each_byte_back_once() {
        let steps = |src: String| {
            RUN_STEPS.with(|c| c.set(0));
            code(src.as_bytes());
            RUN_STEPS.with(|c| c.get())
        };
        for unit in ["'", "1'", "a'", "1.2'", "x''"] {
            let n = 20_000;
            assert!(steps(unit.repeat(n)) <= 4 * n, "{unit:?}");
        }
    }
}
