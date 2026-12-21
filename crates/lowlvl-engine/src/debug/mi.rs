// SPDX-License-Identifier: Apache-2.0
//! GDB/MI output parser (`gdb --interpreter=mi2`, `lldb-mi`).
//!
//! ```text
//! 12^done,bkpt={number="1",file="main.c",line="7"}
//! *stopped,reason="breakpoint-hit",frame={func="main",line="7"}
//! ~"Reading symbols...\n"
//! (gdb)
//! ```

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Value {
    Const(String),
    Tuple(Vec<(String, Value)>),
    List(Vec<Value>),
}

impl Value {
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Value::Const(s) => Some(s),
            _ => None,
        }
    }
    /// A field of a tuple (or a `name=value` list item).
    pub fn get(&self, key: &str) -> Option<&Value> {
        match self {
            Value::Tuple(fields) => fields.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }
    pub fn str(&self, key: &str) -> Option<&str> {
        self.get(key).and_then(Value::as_str)
    }
    pub fn items(&self) -> &[Value] {
        match self {
            Value::List(v) => v,
            _ => &[],
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AsyncKind {
    /// `*` execution state.
    Exec,
    /// `+` progress.
    Status,
    /// `=` notification.
    Notify,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StreamKind {
    Console,
    Target,
    Log,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Record {
    Result {
        token: Option<u64>,
        class: String,
        results: Value,
    },
    Async {
        token: Option<u64>,
        kind: AsyncKind,
        class: String,
        results: Value,
    },
    Stream {
        kind: StreamKind,
        text: String,
    },
    Prompt,
    /// Not MI: the debugged program's own output.
    Other(String),
}

pub fn parse_line(line: &str) -> Record {
    let line = line.trim_end_matches(['\r', '\n']);
    if line.trim() == "(gdb)" {
        return Record::Prompt;
    }
    let digits = line.bytes().take_while(u8::is_ascii_digit).count();
    let token = line[..digits].parse::<u64>().ok();
    let rest = &line[digits..];
    let mut chars = rest.chars();
    let Some(first) = chars.next() else {
        return Record::Other(line.to_string());
    };
    let body = chars.as_str();
    match first {
        '^' | '*' | '+' | '=' => {
            let (class, tail) = match body.find(',') {
                Some(i) => (&body[..i], &body[i + 1..]),
                None => (body, ""),
            };
            if class.is_empty()
                || !class
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
            {
                return Record::Other(line.to_string());
            }
            let mut p = P {
                s: tail.as_bytes(),
                i: 0,
            };
            let results = match p.results() {
                Some(r) if p.i == p.s.len() => Value::Tuple(r),
                _ => return Record::Other(line.to_string()),
            };
            let class = class.to_string();
            match first {
                '^' => Record::Result {
                    token,
                    class,
                    results,
                },
                '*' => Record::Async {
                    token,
                    kind: AsyncKind::Exec,
                    class,
                    results,
                },
                '+' => Record::Async {
                    token,
                    kind: AsyncKind::Status,
                    class,
                    results,
                },
                _ => Record::Async {
                    token,
                    kind: AsyncKind::Notify,
                    class,
                    results,
                },
            }
        }
        '~' | '@' | '&' if token.is_none() => {
            let mut p = P {
                s: body.as_bytes(),
                i: 0,
            };
            match p.cstring() {
                Some(text) if p.i == p.s.len() => Record::Stream {
                    kind: match first {
                        '~' => StreamKind::Console,
                        '@' => StreamKind::Target,
                        _ => StreamKind::Log,
                    },
                    text,
                },
                _ => Record::Other(line.to_string()),
            }
        }
        _ => Record::Other(line.to_string()),
    }
}

/// Quote a path or expression for an MI command argument.
pub fn quote(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' | '\0' => {}
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

struct P<'a> {
    s: &'a [u8],
    i: usize,
}

/// Nesting deeper than this is refused (malicious or broken output).
const MAX_DEPTH: usize = 64;

impl P<'_> {
    fn peek(&self) -> Option<u8> {
        self.s.get(self.i).copied()
    }
    fn eat(&mut self, b: u8) -> bool {
        if self.peek() == Some(b) {
            self.i += 1;
            true
        } else {
            false
        }
    }
    fn results(&mut self) -> Option<Vec<(String, Value)>> {
        self.results_at(0)
    }
    fn results_at(&mut self, depth: usize) -> Option<Vec<(String, Value)>> {
        let mut v = Vec::new();
        if self.i == self.s.len() {
            return Some(v);
        }
        loop {
            v.push(self.result(depth)?);
            if !self.eat(b',') {
                return Some(v);
            }
        }
    }
    fn result(&mut self, depth: usize) -> Option<(String, Value)> {
        let start = self.i;
        while self
            .peek()
            .is_some_and(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        {
            self.i += 1;
        }
        let key = std::str::from_utf8(&self.s[start..self.i])
            .ok()?
            .to_string();
        if key.is_empty() || !self.eat(b'=') {
            return None;
        }
        Some((key, self.value(depth + 1)?))
    }
    fn value(&mut self, depth: usize) -> Option<Value> {
        if depth > MAX_DEPTH {
            return None;
        }
        match self.peek()? {
            b'"' => self.cstring().map(Value::Const),
            b'{' => {
                self.i += 1;
                if self.eat(b'}') {
                    return Some(Value::Tuple(Vec::new()));
                }
                let mut fields = Vec::new();
                loop {
                    fields.push(self.result(depth)?);
                    if self.eat(b'}') {
                        return Some(Value::Tuple(fields));
                    }
                    if !self.eat(b',') {
                        return None;
                    }
                }
            }
            b'[' => {
                self.i += 1;
                if self.eat(b']') {
                    return Some(Value::List(Vec::new()));
                }
                let mut items = Vec::new();
                loop {
                    // `[frame={…},frame={…}]` or `["a","b"]`
                    let item = if self.peek() == Some(b'"')
                        || self.peek() == Some(b'{')
                        || self.peek() == Some(b'[')
                    {
                        self.value(depth + 1)?
                    } else {
                        let (k, v) = self.result(depth)?;
                        Value::Tuple(vec![(k, v)])
                    };
                    items.push(flatten(item));
                    if self.eat(b']') {
                        return Some(Value::List(items));
                    }
                    if !self.eat(b',') {
                        return None;
                    }
                }
            }
            _ => None,
        }
    }
    fn cstring(&mut self) -> Option<String> {
        if !self.eat(b'"') {
            return None;
        }
        let mut bytes = Vec::new();
        loop {
            let b = self.peek()?;
            self.i += 1;
            match b {
                b'"' => return Some(String::from_utf8_lossy(&bytes).into_owned()),
                b'\\' => {
                    let e = self.peek()?;
                    self.i += 1;
                    match e {
                        b'n' => bytes.push(b'\n'),
                        b't' => bytes.push(b'\t'),
                        b'r' => bytes.push(b'\r'),
                        b'e' => bytes.push(0x1b),
                        b'0'..=b'7' => {
                            let mut n = u32::from(e - b'0');
                            for _ in 0..2 {
                                match self.peek() {
                                    Some(d @ b'0'..=b'7') => {
                                        n = n * 8 + u32::from(d - b'0');
                                        self.i += 1;
                                    }
                                    _ => break,
                                }
                            }
                            bytes.push((n & 0xff) as u8);
                        }
                        other => bytes.push(other),
                    }
                }
                other => bytes.push(other),
            }
        }
    }
}

/// `frame={level="0",…}` inside a list becomes the inner tuple, so list
/// items can be read with `get()` directly.
fn flatten(v: Value) -> Value {
    match v {
        Value::Tuple(mut f) if f.len() == 1 && matches!(f[0].1, Value::Tuple(_)) => f.remove(0).1,
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records() {
        assert_eq!(parse_line("(gdb) "), Record::Prompt);
        assert_eq!(
            parse_line("~\"Hello \\\"x\\\"\\n\""),
            Record::Stream {
                kind: StreamKind::Console,
                text: "Hello \"x\"\n".into()
            }
        );
        match parse_line(
            "7^done,bkpt={number=\"1\",type=\"breakpoint\",file=\"main.c\",fullname=\"/p/main.c\",line=\"7\",thread-groups=[\"i1\"]}",
        ) {
            Record::Result {
                token,
                class,
                results,
            } => {
                assert_eq!((token, class.as_str()), (Some(7), "done"));
                let b = results.get("bkpt").unwrap();
                assert_eq!(b.str("number"), Some("1"));
                assert_eq!(b.str("line"), Some("7"));
                assert_eq!(
                    b.get("thread-groups").unwrap().items()[0].as_str(),
                    Some("i1")
                );
            }
            r => panic!("{r:?}"),
        }
        match parse_line(
            "*stopped,reason=\"breakpoint-hit\",disp=\"keep\",bkptno=\"1\",frame={addr=\"0x0000000100003f60\",func=\"main\",args=[],file=\"main.c\",fullname=\"/tmp/main.c\",line=\"7\"},thread-id=\"1\"",
        ) {
            Record::Async {
                kind: AsyncKind::Exec,
                class,
                results,
                ..
            } => {
                assert_eq!(class, "stopped");
                assert_eq!(results.str("reason"), Some("breakpoint-hit"));
                assert_eq!(
                    results.get("frame").unwrap().str("fullname"),
                    Some("/tmp/main.c")
                );
            }
            r => panic!("{r:?}"),
        }
        assert_eq!(
            parse_line("^running"),
            Record::Result {
                token: None,
                class: "running".into(),
                results: Value::Tuple(vec![])
            }
        );
    }

    #[test]
    fn lists_of_frames_and_variables() {
        let r = parse_line(
            "3^done,stack=[frame={level=\"0\",func=\"inner\",file=\"a.c\",line=\"3\"},frame={level=\"1\",func=\"main\",file=\"a.c\",line=\"9\"}]",
        );
        let Record::Result { results, .. } = r else {
            panic!()
        };
        let frames = results.get("stack").unwrap().items();
        assert_eq!(frames.len(), 2);
        assert_eq!(frames[1].str("func"), Some("main"));
        let r = parse_line(
            "4^done,variables=[{name=\"i\",type=\"int\",value=\"3\"},{name=\"s\",type=\"char *\",value=\"0x0\"}]",
        );
        let Record::Result { results, .. } = r else {
            panic!()
        };
        let vars = results.get("variables").unwrap().items();
        assert_eq!(vars[0].str("name"), Some("i"));
        assert_eq!(vars[1].str("type"), Some("char *"));
        let r =
            parse_line("5^done,register-values=[{number=\"0\",value=\"0x1\"}],empty={},none=[]");
        let Record::Result { results, .. } = r else {
            panic!()
        };
        assert_eq!(
            results.get("register-values").unwrap().items()[0].str("value"),
            Some("0x1")
        );
        assert_eq!(results.get("empty"), Some(&Value::Tuple(vec![])));
    }

    #[test]
    fn errors_octal_and_garbage() {
        let Record::Result { class, results, .. } =
            parse_line("9^error,msg=\"No symbol \\\"x\\\" in current context.\"")
        else {
            panic!()
        };
        assert_eq!(class, "error");
        assert_eq!(
            results.str("msg"),
            Some("No symbol \"x\" in current context.")
        );
        let Record::Stream { text, .. } = parse_line("~\"caf\\303\\251\\n\"") else {
            panic!()
        };
        assert_eq!(text, "café\n");
        for junk in [
            "Hello from the program",
            "^",
            "^done,",
            "^done,x",
            "^done,x=",
            "^done,x=\"unterminated",
            "*stopped,frame={a=\"1\"",
            "~\"no end",
            "=thread-group-added,id=\"i1\"]",
            "12",
            "^bad class!",
            "^done,x=[a=\"1\",",
            "~\"\\",
            "&\"\\7",
        ] {
            let _ = parse_line(junk);
        }
        assert!(matches!(
            parse_line("Hello from the program"),
            Record::Other(_)
        ));
        let deep = format!("^done,x={}", "{a=".repeat(200));
        assert!(matches!(parse_line(&deep), Record::Other(_)));
        assert_eq!(
            quote("C:\\a b\\\"c\".cpp"),
            "\"C:\\\\a b\\\\\\\"c\\\".cpp\""
        );
    }
}
