//! 自动展开的纯逻辑：记着的字、边界与取最长、占位符替换（M25 规则 14 / 15）。
//! 不读系统时钟、不做 IO，日期和时间由调用方传入。

use std::collections::VecDeque;

/// 内存里只记最近这么多个字符（M25 规则 14）。
pub const BUFFER_CHARS: usize = 64;

#[derive(Default)]
pub struct TypeBuffer {
    chars: VecDeque<char>,
    suspended: bool,
}

impl TypeBuffer {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn push(&mut self, s: &str) {
        if self.suspended {
            return;
        }
        for c in s.chars() {
            if self.chars.len() == BUFFER_CHARS {
                self.chars.pop_front();
            }
            self.chars.push_back(c);
        }
    }

    pub fn backspace(&mut self) {
        if !self.suspended {
            self.chars.pop_back();
        }
    }

    pub fn reset(&mut self) {
        self.chars.clear();
    }

    pub fn suspended(&self) -> bool {
        self.suspended
    }

    /// 暂停期间不记；从暂停恢复时清空。
    pub fn set_suspended(&mut self, on: bool) {
        if self.suspended && !on {
            self.chars.clear();
        }
        self.suspended = on;
    }

    /// 返回 (片段 id, 关键词字符数)：区分大小写，关键词前一个字符须是开头或非字母数字，
    /// 几个都对上取最长。
    pub fn find(&self, keywords: &[(i64, String)]) -> Option<(i64, usize)> {
        self.find_with_case(keywords, true)
    }

    /// 仅折叠 ASCII 字母。最长匹配有歧义时不执行退格或粘贴。
    pub fn find_with_case(
        &self,
        keywords: &[(i64, String)],
        match_case: bool,
    ) -> Option<(i64, usize)> {
        let mut ambiguous = false;
        let mut best: Option<(i64, usize)> = None;
        for (id, kw) in keywords {
            let n = kw.chars().count();
            if n == 0 || n > self.chars.len() || best.is_some_and(|(_, m)| m > n) {
                continue;
            }
            let start = self.chars.len() - n;
            if !self
                .chars
                .iter()
                .skip(start)
                .zip(kw.chars())
                .all(|(a, b)| *a == b || (!match_case && a.eq_ignore_ascii_case(&b)))
            {
                continue;
            }
            if start > 0 && self.chars[start - 1].is_alphanumeric() {
                continue;
            }
            ambiguous = best.is_some_and(|(_, m)| m == n);
            best = Some((*id, n));
        }
        best.filter(|_| !ambiguous)
    }
}

const TOKENS: [&str; 4] = ["{cursor}", "{clipboard}", "{date}", "{time}"];

pub fn has_placeholder(text: &str) -> bool {
    TOKENS.iter().any(|t| text.contains(t))
}

pub struct Filled {
    pub text: String,
    /// 第一个 `{cursor}` 之后的字符数；没有则为 0。
    pub cursor_back: usize,
}

/// 只认 `{cursor}` `{clipboard}` `{date}` `{time}` 四个完整字面量，其余原样保留。
/// 只有第一个 `{cursor}` 生效，后面的删掉（M25 规则 15）。
pub fn fill(text: &str, clipboard: Option<&str>, date: &str, time: &str) -> Filled {
    let text = text.replace("\r\n", "\n");
    let mut out = String::new();
    let mut cursor_at: Option<usize> = None; // out 中的字节位置
    let mut rest = text.as_str();
    while let Some(c) = rest.chars().next() {
        if c == '{'
            && let Some(t) = TOKENS.iter().find(|t| rest.starts_with(**t))
        {
            match *t {
                "{cursor}" => {
                    cursor_at.get_or_insert(out.len());
                }
                "{clipboard}" => out.push_str(clipboard.unwrap_or("")),
                "{date}" => out.push_str(date),
                _ => out.push_str(time),
            }
            rest = &rest[t.len()..];
            continue;
        }
        out.push(c);
        rest = &rest[c.len_utf8()..];
    }
    let cursor_back = cursor_at.map_or(0, |i| out[i..].chars().count());
    Filled {
        text: out,
        cursor_back,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn kws() -> Vec<(i64, String)> {
        vec![
            (1, "hsn".into()),
            (2, "tc".into()),
            (3, "sn".into()),
            (4, "//addr".into()),
        ]
    }
    #[test]
    fn expand_ascii_case_and_ambiguity() {
        let mut buf = TypeBuffer::new();
        let mut keys = vec![(1, ";sig".to_string()), (2, "sig".to_string())];
        buf.push("😀\n;SIG");
        assert_eq!(buf.find_with_case(&keys, true), None);
        assert_eq!(buf.find_with_case(&keys, false), Some((1, 4)));
        keys.push((3, ";SIG".into()));
        assert_eq!(buf.find_with_case(&keys, false), None);
        assert_eq!(buf.find_with_case(&keys, true), Some((3, 4)));
        buf.reset();
        buf.push("x;EMAIL");
        assert_eq!(buf.find_with_case(&[(4, ";email".into())], false), None);
        buf.reset();
        buf.push(";É");
        assert_eq!(buf.find_with_case(&[(4, ";é".into())], false), None);
    }

    #[test]
    fn expands_at_start_and_after_boundary() {
        let mut b = TypeBuffer::new();
        b.push("hsn");
        assert_eq!(b.find(&kws()), Some((1, 3)));
        let mut b = TypeBuffer::new();
        b.push("ls; hsn");
        assert_eq!(b.find(&kws()), Some((1, 3)));
        let mut b = TypeBuffer::new();
        b.push("cd //addr");
        assert_eq!(b.find(&kws()), Some((4, 6)));
        let mut b = TypeBuffer::new();
        b.push("x//addr");
        assert_eq!(b.find(&kws()), None);
    }
    #[test]
    fn no_expand_inside_word() {
        let mut b = TypeBuffer::new();
        b.push("cat /etc");
        assert_eq!(b.find(&kws()), None);
        let mut b = TypeBuffer::new();
        b.push("ahsn");
        assert_eq!(b.find(&kws()), None);
        let mut b = TypeBuffer::new();
        b.push("好hsn");
        assert_eq!(b.find(&kws()), None);
    }
    #[test]
    fn longest_wins_and_case_sensitive() {
        let mut b = TypeBuffer::new();
        b.push("hsn");
        assert_eq!(b.find(&kws()), Some((1, 3)));
        let mut b = TypeBuffer::new();
        b.push("HSN");
        assert_eq!(b.find(&kws()), None);
    }
    #[test]
    fn buffer_caps_backspace_reset_suspend() {
        let mut b = TypeBuffer::new();
        b.push(&"x".repeat(100));
        b.push(" hsn");
        assert_eq!(b.find(&kws()), Some((1, 3)));
        let mut b = TypeBuffer::new();
        b.push("hsnn");
        b.backspace();
        assert_eq!(b.find(&kws()), Some((1, 3)));
        let mut b = TypeBuffer::new();
        b.push("ab");
        b.reset();
        b.push("hsn");
        assert_eq!(b.find(&kws()), Some((1, 3)));
        let mut b = TypeBuffer::new();
        b.set_suspended(true);
        b.push("hsn");
        b.set_suspended(false);
        assert_eq!(b.find(&kws()), None);
    }
    #[test]
    fn fill_placeholders() {
        let f = fill("ps -ef | grep {cursor} | awk", None, "2026-12-08", "13:31");
        assert_eq!(f.text, "ps -ef | grep  | awk");
        assert_eq!(f.cursor_back, 6);
        let f = fill("journalctl -u {clipboard}", Some("nginx"), "d", "t");
        assert_eq!(f.text, "journalctl -u nginx");
        let f = fill("{clipboard}", None, "d", "t");
        assert_eq!(f.text, "");
        let f = fill("backup-{date}-{time}.tgz", None, "2026-12-08", "13:31");
        assert_eq!(f.text, "backup-2026-12-08-13:31.tgz");
        let f = fill("a{cursor}b{cursor}c", None, "d", "t");
        assert_eq!((f.text.as_str(), f.cursor_back), ("abc", 2));
    }
    #[test]
    fn fill_keeps_unknown_braces() {
        let f = fill("awk '{print $1}' {cursor}", None, "d", "t");
        assert_eq!((f.text.as_str(), f.cursor_back), ("awk '{print $1}' ", 0));
        assert_eq!(fill("{date:short}", None, "d", "t").text, "{date:short}");
        let f = fill("{{cursor}}", None, "d", "t");
        assert_eq!((f.text.as_str(), f.cursor_back), ("{}", 1));
        assert!(has_placeholder("x{time}"));
        assert!(!has_placeholder("awk '{print $1}'"));
    }

    #[test]
    fn longest_wins_over_earlier_shorter() {
        let kws = vec![(3, "sn".to_string()), (5, "-sn".to_string())];
        let mut b = TypeBuffer::new();
        b.push("x -sn");
        assert_eq!(b.find(&kws), Some((5, 3)));
    }

    #[test]
    fn fill_crlf_and_multibyte_cursor() {
        let f = fill("a\r\n{cursor}b\r\nc", None, "d", "t");
        assert_eq!((f.text.as_str(), f.cursor_back), ("a\nb\nc", 3));
        let f = fill("好{cursor}好好", None, "d", "t");
        assert_eq!(f.cursor_back, 2);
    }
}
