//! Reads TOML, for `pyproject.toml` and the like. What it takes and what it refuses is the same as
//! for Python's `tomllib`.

use std::collections::HashSet;

#[derive(Clone, Debug, PartialEq)]
pub enum Toml {
    Text(String),
    Bool(bool),
    /// A number, a date or a time, as it is written. Nobody has to calculate with one.
    Other(String),
    List(Vec<Toml>),
    Table(Vec<(String, Toml)>),
}

/// The line where a text stops being TOML, and why.
pub type Problem = (usize, &'static str);

impl Toml {
    /// Reads a whole file, which is a table.
    pub fn read(text: &str) -> Result<Toml, Problem> {
        let text = text.replace("\r\n", "\n");
        let mut reader = Reader { text: &text, at: 0, depth: 0, marks: Marks::default() };
        reader.file().map_err(|problem| (text[..reader.at].matches('\n').count() + 1, problem))
    }

    /// The value below these names, as in `["tool", "uv"]`.
    pub fn get(&self, names: &[&str]) -> Option<&Toml> {
        names.iter().try_fold(self, |table, name| match table {
            Toml::Table(all) => all.iter().find(|(known, _)| known == name).map(|(_, value)| value),
            _ => None,
        })
    }

    pub fn text(&self) -> Option<&str> {
        if let Toml::Text(text) = self { Some(text) } else { None }
    }

    /// The values of a list. Everything else has none.
    pub fn items(&self) -> &[Toml] {
        if let Toml::List(items) = self { items } else { &[] }
    }

    /// The names and values of a table. Everything else has none.
    pub fn entries(&self) -> &[(String, Toml)] {
        if let Toml::Table(all) = self { all } else { &[] }
    }
}

/// What can't change any more in the table that is being read, by the names of its places.
#[derive(Default)]
struct Marks {
    /// The values in brackets, and all that is in them.
    whole: HashSet<Vec<String>>,
    /// The tables with a header, or that `a.b = 1` made in an earlier part of the file.
    known: HashSet<Vec<String>>,
    /// Those that the current part made.
    fresh: Vec<Vec<String>>,
}

impl Marks {
    fn is_whole(&self, place: &[String]) -> bool {
        (1..=place.len()).any(|end| self.whole.contains(&place[..end]))
    }

    /// Forgets everything about a place, for the next table of a list.
    fn clear(&mut self, place: &[String]) {
        self.whole.retain(|known| !known.starts_with(place));
        self.known.retain(|known| !known.starts_with(place));
    }
}

struct Reader<'a> {
    text: &'a str,
    at: usize,
    /// How many brackets are open.
    depth: usize,
    marks: Marks,
}

type Read<T> = Result<T, &'static str>;
type Table = Vec<(String, Toml)>;

const OPEN: &str = "the text has no end";
const TAKEN: &str = "this name has a value already";
const UNREADABLE: &str = "this character can't be here";
const TOO_DEEP: &str = "this is nested too deeply";

impl Reader<'_> {
    fn file(&mut self) -> Read<Toml> {
        let mut all = vec![];
        // The names of the table that this part of the file is about.
        let mut place: Vec<String> = vec![];
        loop {
            self.blank_lines()?;
            let Some(first) = self.peek() else { return Ok(Toml::Table(all)) };
            if first == '[' {
                self.at += 1;
                let is_list = self.eat('[');
                place = self.names()?;
                if !self.eat(']') || is_list && !self.eat(']') {
                    return Err("a `]` is missing");
                }
                self.open(&mut all, &place, is_list)?;
            } else {
                let (names, value) = self.pair()?;
                self.put(&mut all, &place, names, value)?;
            }
            self.spaces();
            self.comment()?;
            if !matches!(self.peek(), None | Some('\n')) {
                return Err("the line should end here");
            }
        }
    }

    /// `[a.b]`, or `[[a.b]]` for one more table in a list.
    fn open(&mut self, all: &mut Table, place: &[String], is_list: bool) -> Read<()> {
        let made = std::mem::take(&mut self.marks.fresh);
        self.marks.known.extend(made);
        if self.marks.is_whole(place) || !is_list && self.marks.known.contains(place) {
            return Err(TAKEN);
        }
        if is_list {
            self.marks.clear(place);
        }
        self.marks.known.insert(place.to_vec());
        if !is_list {
            return below(all, place, true).map(|_| ());
        }
        let (last, first) = place.split_last().expect("there is at least one name");
        let table = below(all, first, true)?;
        match table.iter_mut().find(|(known, _)| known == last) {
            None => table.push((last.clone(), Toml::List(vec![Toml::Table(vec![])]))),
            Some((_, Toml::List(items))) => items.push(Toml::Table(vec![])),
            Some(_) => return Err(TAKEN),
        }
        Ok(())
    }

    /// `a.b = 1` in the table at some place.
    fn put(&mut self, all: &mut Table, place: &[String], names: Vec<String>, value: Toml) -> Read<()> {
        let mut whole = place.to_vec();
        whole.extend(names);
        for end in place.len() + 1..whole.len() {
            if self.marks.known.contains(&whole[..end]) {
                return Err(TAKEN);
            }
            self.marks.fresh.push(whole[..end].to_vec());
        }
        let (last, first) = whole.split_last().expect("there is at least one name");
        if self.marks.is_whole(first) {
            return Err(TAKEN);
        }
        let is_whole = matches!(value, Toml::List(_) | Toml::Table(_));
        add(below(all, first, true)?, last, value)?;
        if is_whole {
            self.marks.whole.insert(whole);
        }
        Ok(())
    }

    fn peek(&self) -> Option<char> {
        self.text[self.at..].chars().next()
    }

    fn next(&mut self) -> Option<char> {
        let c = self.peek()?;
        self.at += c.len_utf8();
        Some(c)
    }

    fn eat(&mut self, wanted: char) -> bool {
        let is_there = self.peek() == Some(wanted);
        self.at += if is_there { wanted.len_utf8() } else { 0 };
        is_there
    }

    /// Goes past all characters of a kind, and returns them.
    fn word(&mut self, is_part: impl Fn(char) -> bool) -> &str {
        let start = self.at;
        while self.peek().is_some_and(&is_part) {
            self.next();
        }
        &self.text[start..self.at]
    }

    fn spaces(&mut self) {
        self.word(|c| c == ' ' || c == '\t');
    }

    fn comment(&mut self) -> Read<()> {
        if self.eat('#') {
            self.word(|c| c != '\n' && is_readable(c));
            if self.peek().is_some_and(|c| c != '\n') {
                return Err(UNREADABLE);
            }
        }
        Ok(())
    }

    /// Spaces, comments, and the ends of lines.
    fn blank_lines(&mut self) -> Read<()> {
        loop {
            self.word(is_blank);
            if self.peek() != Some('#') {
                return Ok(());
            }
            self.comment()?;
        }
    }

    /// One or more names with dots between them, such as `tool."my tool"`, and the spaces around.
    fn names(&mut self) -> Read<Vec<String>> {
        // Python's limit.
        const MOST: usize = 1000;
        let mut all = vec![];
        loop {
            self.spaces();
            all.push(match self.peek() {
                Some(quote @ ('"' | '\'')) => {
                    self.at += 1;
                    self.string(quote, false)?
                }
                _ => match self.word(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-') {
                    "" => return Err("a name is missing"),
                    name => name.to_string(),
                },
            });
            self.spaces();
            if !self.eat('.') {
                return if all.len() > MOST { Err(TOO_DEEP) } else { Ok(all) };
            }
        }
    }

    /// `a.b = 1`
    fn pair(&mut self) -> Read<(Vec<String>, Toml)> {
        let names = self.names()?;
        if !self.eat('=') {
            return Err("a `=` is missing");
        }
        self.spaces();
        Ok((names, self.value()?))
    }

    fn value(&mut self) -> Read<Toml> {
        let rest = &self.text[self.at..];
        match self.peek() {
            Some(quote @ ('"' | '\'')) => {
                let is_long = rest.starts_with(&String::from_iter([quote; 3]));
                self.at += if is_long { 3 } else { 1 };
                self.string(quote, is_long).map(Toml::Text)
            }
            Some('[') => {
                let mut items = vec![];
                self.each(']', |reader| {
                    items.push(reader.value()?);
                    Ok(())
                })?;
                Ok(Toml::List(items))
            }
            Some('{') => {
                let (mut all, mut whole) = (vec![], HashSet::new());
                self.each('}', |reader| {
                    let (names, value) = reader.pair()?;
                    if (1..=names.len()).any(|end| whole.contains(&names[..end])) {
                        return Err(TAKEN);
                    }
                    let (last, first) = names.split_last().expect("there is at least one name");
                    let is_whole = matches!(value, Toml::List(_) | Toml::Table(_));
                    add(below(&mut all, first, false)?, last, value)?;
                    if is_whole {
                        whole.insert(names);
                    }
                    Ok(())
                })?;
                Ok(Toml::Table(all))
            }
            _ if let Some((end, is_real)) = date(rest) => {
                if !is_real {
                    return Err("there is no such date");
                }
                Ok(self.other(end))
            }
            _ if let Some(end) = time(rest).or_else(|| number(rest)) => Ok(self.other(end)),
            _ => {
                let word = self.word(|c| c.is_ascii_alphanumeric() || "+-_.:".contains(c));
                match word {
                    "true" => Ok(Toml::Bool(true)),
                    "false" => Ok(Toml::Bool(false)),
                    "" => Err("a value is missing"),
                    "inf" | "+inf" | "-inf" | "nan" | "+nan" | "-nan" => Ok(Toml::Other(word.to_string())),
                    _ => Err("a text needs quotes"),
                }
            }
        }
    }

    fn other(&mut self, end: usize) -> Toml {
        let start = self.at;
        self.at += end;
        Toml::Other(self.text[start..self.at].to_string())
    }

    /// Everything between two brackets, which can be on several lines.
    fn each(&mut self, close: char, mut item: impl FnMut(&mut Self) -> Read<()>) -> Read<()> {
        // Nobody writes that, and each level needs a part of the stack.
        const DEEPEST: usize = 250;
        self.at += 1;
        self.depth += 1;
        if self.depth > DEEPEST {
            return Err(TOO_DEEP);
        }
        loop {
            self.blank_lines()?;
            if self.eat(close) {
                break;
            }
            item(self)?;
            self.blank_lines()?;
            if !self.eat(',') {
                if self.eat(close) {
                    break;
                }
                return Err("a `,` or the end of the list is missing");
            }
        }
        self.depth -= 1;
        Ok(())
    }

    /// The rest of a text after its first quotes.
    fn string(&mut self, quote: char, is_long: bool) -> Read<String> {
        if is_long {
            self.eat('\n');
        }
        let (mut text, end) = (String::new(), String::from_iter([quote; 3]));
        loop {
            let c = self.peek().ok_or(OPEN)?;
            if c == '\n' && !is_long {
                return Err(OPEN);
            }
            if c != '\n' && !is_readable(c) {
                return Err(UNREADABLE);
            }
            if is_long && self.text[self.at..].starts_with(&end) {
                self.at += 3;
                // Up to two quotes can stand right before the three at the end.
                for _ in 0..2 {
                    text.extend(self.eat(quote).then_some(quote));
                }
                return Ok(text);
            }
            self.next();
            if c == quote && !is_long {
                return Ok(text);
            } else if c == '\\' && quote == '"' {
                self.escaped(&mut text, is_long)?;
            } else {
                text.push(c);
            }
        }
    }

    fn escaped(&mut self, text: &mut String, is_long: bool) -> Read<()> {
        const WRONG: &str = "there is no such character after a `\\`";
        let c = self.next().ok_or(WRONG)?;
        let plain = match c {
            'b' => Some('\u{8}'),
            't' => Some('\t'),
            'n' => Some('\n'),
            'f' => Some('\u{c}'),
            'r' => Some('\r'),
            'e' => Some('\u{1b}'),
            '"' | '\\' => Some(c),
            _ => None,
        };
        if let Some(plain) = plain {
            text.push(plain);
            return Ok(());
        }
        let digits = match c {
            'x' => 2,
            'u' => 4,
            'U' => 8,
            // A `\` at the end of a line takes all that is blank with it.
            c if is_long && is_blank(c) => {
                if c != '\n' {
                    self.spaces();
                    if !self.eat('\n') {
                        return Err(WRONG);
                    }
                }
                self.word(is_blank);
                return Ok(());
            }
            _ => return Err(WRONG),
        };
        let number = (0..digits).try_fold(0, |number, _| Some(number << 4 | self.next()?.to_digit(16)?));
        text.push(number.and_then(char::from_u32).ok_or(WRONG)?);
        Ok(())
    }
}

fn is_blank(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n')
}

/// Whether a character can stand for itself in a comment or a text.
fn is_readable(c: char) -> bool {
    c == '\t' || !c.is_ascii_control()
}

/// The end of digits that can have a single `_` between them. It is `at` if there are none.
fn digits(text: &[u8], mut at: usize, is_digit: fn(&u8) -> bool) -> usize {
    let is_there = |at: usize| text.get(at).is_some_and(is_digit);
    if is_there(at) {
        at += 1;
        while is_there(at) || text.get(at) == Some(&b'_') && is_there(at + 1) {
            at += 1;
        }
    }
    at
}

/// The end of the number that a text starts with.
fn number(text: &str) -> Option<usize> {
    let text = text.as_bytes();
    let is_digit: Option<fn(&u8) -> bool> = match text.get(..2) {
        Some(b"0x") => Some(u8::is_ascii_hexdigit),
        Some(b"0o") => Some(|c| matches!(c, b'0'..=b'7')),
        Some(b"0b") => Some(|c| matches!(c, b'0' | b'1')),
        _ => None,
    };
    if let Some(end) = is_digit.map(|is_digit| digits(text, 2, is_digit)).filter(|&end| end > 2) {
        return Some(end);
    }
    let sign = |at: usize| at + usize::from(matches!(text.get(at), Some(b'+' | b'-')));
    let start = sign(0);
    let mut end = if text.get(start) == Some(&b'0') { start + 1 } else { digits(text, start, u8::is_ascii_digit) };
    if end == start {
        return None;
    }
    if text.get(end) == Some(&b'.') {
        let after = digits(text, end + 1, u8::is_ascii_digit);
        end = if after > end + 1 { after } else { end };
    }
    if matches!(text.get(end), Some(b'e' | b'E')) {
        let after = digits(text, sign(end + 1), u8::is_ascii_digit);
        end = if after > sign(end + 1) { after } else { end };
    }
    Some(end)
}

/// The number that these bytes are, if all of them are digits.
fn part(text: &str, at: usize, count: usize) -> Option<u32> {
    let part = text.get(at..at + count)?;
    part.bytes().all(|c| c.is_ascii_digit()).then(|| part.parse().ok())?
}

/// The end of the time that a text starts with, such as `07:32` or `07:32:00.5`.
fn time(text: &str) -> Option<usize> {
    let is_there = part(text, 0, 2)? < 24 && text[2..].starts_with(':') && part(text, 3, 2)? < 60;
    let has_seconds = is_there && text[5..].starts_with(':') && part(text, 6, 2).is_some_and(|second| second < 60);
    let fraction =
        |text: &str| text.strip_prefix('.').map_or(0, |text| text.bytes().take_while(u8::is_ascii_digit).count());
    match has_seconds {
        true => Some(match fraction(&text[8..]) {
            0 => 8,
            count => 9 + count,
        }),
        false => is_there.then_some(5),
    }
}

/// The end of the date that a text starts with, with the time behind it, and whether there is such
/// a day.
fn date(text: &str) -> Option<(usize, bool)> {
    let (year, month, day) = (part(text, 0, 4)?, part(text, 5, 2)?, part(text, 8, 2)?);
    if &text[4..5] != "-" || &text[7..8] != "-" {
        return None;
    }
    let is_leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let days = match month {
        2 if is_leap => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        1..=12 => 31,
        _ => 0,
    };
    let is_real = year > 0 && (1..=days).contains(&day);
    let Some(after) = text[10..].strip_prefix(['T', 't', ' ']) else { return Some((10, is_real)) };
    let Some(end) = time(after) else { return Some((10, is_real)) };
    let zone = &after[end..];
    let zone = match zone.chars().next() {
        Some('Z' | 'z') => 1,
        Some('+' | '-') if time(&zone[1..]).is_some() => 6,
        _ => 0,
    };
    Some((11 + end + zone, is_real))
}

/// The table at the end of these names. Those that aren't there yet are made. A list of tables
/// stands for its last one, unless it is in brackets.
fn below<'t>(table: &'t mut Table, names: &[String], has_lists: bool) -> Read<&'t mut Table> {
    names.iter().try_fold(table, |table, name| {
        let at = table.iter().position(|(known, _)| known == name).unwrap_or_else(|| {
            table.push((name.clone(), Toml::Table(vec![])));
            table.len() - 1
        });
        match &mut table[at].1 {
            Toml::Table(inner) => Ok(inner),
            Toml::List(items) if has_lists => match items.last_mut() {
                Some(Toml::Table(inner)) => Ok(inner),
                _ => Err(TAKEN),
            },
            _ => Err(TAKEN),
        }
    })
}

fn add(table: &mut Table, name: &str, value: Toml) -> Read<()> {
    if table.iter().any(|(known, _)| known == name) {
        return Err(TAKEN);
    }
    table.push((name.to_string(), value));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(text: &str) -> Toml {
        Toml::Text(text.into())
    }

    #[test]
    fn a_project_is_read() {
        let file = Toml::read(
            r#"# A project
[project]
name = "app" # its name
dependencies = [
    "one>=1.0", # with a comment
    'two',
]
urls."Home page" = "https://example.com"
is-small = true
is-large = false
size = -1.5e3
since = 2026-12-30

[[tool.uv.index]]
url = "a"
[[tool.uv.index]]
url = "b"
[tool.uv.index.more]
deep = { x = 1, y.z = [], }
"#,
        )
        .expect("it is right");
        let project = file.get(&["project"]).expect("it is there");
        assert_eq!(project.get(&["name"]).and_then(Toml::text), Some("app"));
        let items = project.get(&["dependencies"]).expect("it is there").items();
        assert_eq!(items, [text("one>=1.0"), text("two")]);
        assert_eq!(project.get(&["urls", "Home page"]), Some(&text("https://example.com")));
        assert_eq!(
            [project.get(&["is-small"]), project.get(&["is-large"])],
            [Some(&Toml::Bool(true)), Some(&Toml::Bool(false))]
        );
        assert_eq!(project.get(&["size"]), Some(&Toml::Other("-1.5e3".into())));
        assert_eq!(project.get(&["since"]), Some(&Toml::Other("2026-12-30".into())));
        let [first, second] = file.get(&["tool", "uv", "index"]).expect("it is there").items() else {
            panic!("there are two")
        };
        assert_eq!((first.get(&["url"]), first.entries().len()), (Some(&text("a")), 1));
        assert_eq!(second.get(&["more", "deep", "y", "z"]), Some(&Toml::List(vec![])));
        assert_eq!(
            (file.get(&["project", "name", "x"]), text("").items(), text("").entries()),
            (None, &[][..], &[][..])
        );
        assert_eq!(project.text(), None);
    }

    #[test]
    fn texts_have_their_characters() {
        for (written, wanted) in [
            (r#""a\tb\n\"\\\u00e9\U0001F600\x41\b\f\r\e""#, "a\tb\n\"\\é😀A\u{8}\u{c}\r\u{1b}"),
            (r"'a\t'", r"a\t"),
            ("\"\"\"\na\nb\"\"\"", "a\nb"),
            ("\"\"\"a \\\n   b\"\"\"\"\"", "a b\"\""),
            ("'''\r\nit's'''", "it's"),
            ("\"\"", ""),
        ] {
            let file = Toml::read(&format!("a = {written}")).expect(written);
            assert_eq!(file.get(&["a"]), Some(&text(wanted)), "{written}");
        }
    }

    #[test]
    fn mistakes_have_a_line() {
        for (file, line, problem) in [
            ("a = 1\nb = \"x", 2, "the text has no end"),
            ("a = \"x\ny\"", 1, "the text has no end"),
            ("a = \"", 1, "the text has no end"),
            ("a 1", 1, "a `=` is missing"),
            ("[a\nb = 1", 1, "a `]` is missing"),
            ("[[a]\nb = 1", 1, "a `]` is missing"),
            ("= 1", 1, "a name is missing"),
            ("a =", 1, "a value is missing"),
            ("a = b", 1, "a text needs quotes"),
            ("a = 1 b", 1, "the line should end here"),
            ("\na = [1 2]", 2, "a `,` or the end of the list is missing"),
            ("a = \"\\q\"", 1, "there is no such character after a `\\`"),
            ("a = \"\\ud800\"", 1, "there is no such character after a `\\`"),
            ("a = 1\na = 2", 2, "this name has a value already"),
            ("a = 1\na.b = 2", 2, "this name has a value already"),
            ("a = 1\n[[a]]", 2, "this name has a value already"),
            ("a = [1]\n[a.b]", 2, "this name has a value already"),
        ] {
            assert_eq!(Toml::read(file), Err((line, problem)), "{file}");
        }
    }
}
