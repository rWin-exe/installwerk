//! The tables of an MSI package in the way Windows stores them.
//!
//! All texts are in a list of their own, and the tables contain their numbers. A table is stored column by column, and
//! its rows are sorted by the numbers in their key.

use super::compound::Compound;
use anyhow::{Context, Result, ensure};
use std::{
    collections::{BTreeMap, HashMap},
    io::{Seek, Write},
};

const SCHEMA: &str = include_str!("schema.txt");
const VALIDATION: &str = "_Validation";

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Nothing,
    Number(i32),
    Text(String),
    /// Has a stream of its own, with the names of the table and the row.
    Data(Vec<u8>),
}

impl From<i32> for Value {
    fn from(number: i32) -> Self {
        Value::Number(number)
    }
}

/// Windows does not know the difference between an empty text and none.
impl From<&str> for Value {
    fn from(text: &str) -> Self {
        if text.is_empty() { Value::Nothing } else { Value::Text(text.to_owned()) }
    }
}

impl From<String> for Value {
    fn from(text: String) -> Self {
        Value::from(text.as_str())
    }
}

impl From<&String> for Value {
    fn from(text: &String) -> Self {
        Value::from(text.as_str())
    }
}

impl From<Vec<u8>> for Value {
    fn from(data: Vec<u8>) -> Self {
        Value::Data(data)
    }
}

impl<T: Into<Value>> From<Option<T>> for Value {
    fn from(value: Option<T>) -> Self {
        value.map_or(Value::Nothing, Into::into)
    }
}

/// The values of a row, whatever they are.
macro_rules! row {
    ($($value:expr),* $(,)?) => { vec![$($crate::packages::msi::database::Value::from($value)),*] };
}
pub(super) use row;

struct Column {
    table: &'static str,
    name: &'static str,
    /// `s`, `l`, `i` or `v`
    kind: char,
    size: i32,
    nullable: bool,
    key: bool,
    rules: &'static str,
}

/// All columns in the order in which they are stored.
fn columns() -> impl Iterator<Item = Column> {
    SCHEMA.lines().filter(|line| !line.starts_with('#')).filter_map(|line| {
        let (name, rest) = line.split_once(' ')?;
        let (table, name) = name.split_once('.')?;
        let (kind, rules) = rest.trim_start().split_once(' ').unwrap_or((rest.trim_start(), ""));
        let (key, kind) = (kind.starts_with('*'), kind.trim_start_matches('*'));
        let (letter, size) = kind.split_at_checked(1)?;
        let letter = letter.chars().next()?;
        Some(Column {
            table,
            name,
            kind: letter.to_ascii_lowercase(),
            size: size.parse().ok()?,
            nullable: letter.is_ascii_uppercase(),
            key,
            rules: rules.trim(),
        })
    })
}

impl Column {
    /// The kind in the notation of Windows.
    fn bits(&self) -> i32 {
        let kind = match self.kind {
            's' => 0xd00,
            'l' => 0xf00,
            'v' => 0x900,
            _ if self.size == 2 => 0x500,
            _ => 0x100,
        };
        kind | self.size | if self.nullable { 0x1000 } else { 0 } | if self.key { 0x2000 } else { 0 }
    }

    /// What programs that check packages need to know.
    fn rule(&self) -> Vec<Value> {
        let mut row =
            row![self.table, self.name, if self.nullable { "Y" } else { "N" }, "", "", "", "", "", "", ""];
        for rule in self.rules.split(' ').filter(|rule| !rule.is_empty()) {
            if let Some((table, column)) = rule.strip_prefix("->").and_then(|rule| rule.rsplit_once('.')) {
                (row[5], row[6]) = (table.into(), column.parse::<i32>().ok().into());
            } else if let Some((low, high)) = rule.split_once("..") {
                (row[3], row[4]) = (low.parse::<i32>().ok().into(), high.parse::<i32>().ok().into());
            } else if let Some(set) = rule.strip_prefix('=') {
                row[8] = set.into();
            } else {
                row[7] = rule.into();
            }
        }
        row
    }
}

/// How texts are stored. Every version of Windows and every tool can cope with the first one, but it only knows the
/// letters of Western Europe.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Encoding {
    Western = 1252,
    Unicode = 65001,
}

/// The letters from 0x80 to 0x9f, where this encoding differs from Unicode. Five places are empty.
const WESTERN: &str = "€\u{81}‚ƒ„…†‡ˆ‰Š‹Œ\u{8d}Ž\u{8f}\u{90}‘’“”•–—˜™š›œ\u{9d}žŸ";

impl Encoding {
    fn encode(self, text: &str) -> Option<Vec<u8>> {
        if self == Encoding::Unicode {
            return Some(text.as_bytes().to_vec());
        }
        text.chars()
            .map(|c| match u32::from(c) {
                code @ (0..0x80 | 0xa0..0x100) => Some(code as u8),
                _ => WESTERN.chars().position(|w| w == c).map(|i| 0x80 + i as u8),
            })
            .collect()
    }

    fn for_all<'a>(mut texts: impl Iterator<Item = &'a str>) -> Encoding {
        if texts.all(|text| Encoding::Western.encode(text).is_some()) {
            Encoding::Western
        } else {
            Encoding::Unicode
        }
    }
}

#[derive(Default)]
pub struct Database {
    tables: BTreeMap<&'static str, Vec<Vec<Value>>>,
}

/// The list of all texts. The first one has the number 1.
struct Texts<'a> {
    encoding: Encoding,
    /// The text and how often it is used
    list: Vec<(&'a str, u32)>,
    numbers: HashMap<&'a str, u32>,
}

impl<'a> Texts<'a> {
    fn number(&mut self, text: &'a str) -> u32 {
        let number = *self.numbers.entry(text).or_insert_with(|| {
            self.list.push((text, 0));
            self.list.len() as u32
        });
        self.list[number as usize - 1].1 += 1;
        number
    }

    /// Whether two bytes are not enough for the number of a text.
    fn is_long(&self) -> bool {
        self.list.len() >= 0xffff
    }
}

impl Database {
    /// The table exists even if nothing is added to it.
    pub fn table(&mut self, name: &'static str) -> &mut Vec<Vec<Value>> {
        self.tables.entry(name).or_default()
    }

    /// Whether the table contains anything.
    pub fn has(&self, name: &str) -> bool {
        self.tables.get(name).is_some_and(|rows| !rows.is_empty())
    }

    pub fn add(&mut self, table: &'static str, row: Vec<Value>) {
        self.table(table).push(row);
    }

    /// All rows in a form of which a checksum can be made.
    pub fn contents(&self) -> String {
        format!("{:?}", self.tables)
    }

    pub fn write<W: Write + Seek>(mut self, out: &mut Compound<W>, about: &About) -> Result<()> {
        self.table(VALIDATION);
        let columns: Vec<Column> = columns().filter(|c| self.tables.contains_key(c.table)).collect();
        let rules = columns.iter().map(Column::rule).collect();
        self.tables.insert(VALIDATION, rules);
        self.tables.insert("_Tables", self.tables.keys().map(|name| row![*name]).collect());
        let mut number = 0;
        let described = columns.iter().enumerate().map(|(i, c)| {
            number = if i > 0 && columns[i - 1].table == c.table { number + 1 } else { 1 };
            row![c.table, number, c.name, c.bits()]
        });
        let described = described.collect();
        self.tables.insert("_Columns", described);

        let all = self.tables.values().flatten().flatten();
        let encoding = Encoding::for_all(all.filter_map(|value| match value {
            Value::Text(text) => Some(text.as_str()),
            _ => None,
        }));
        let mut texts = Texts { encoding, list: Vec::new(), numbers: HashMap::new() };
        let mut stored = Vec::new();
        for (table, rows) in &self.tables {
            // These two describe all others, so nothing describes them: one text, and a text, a number, a text, a number.
            let kinds: Vec<(char, i32, bool, bool)> = match *table {
                "_Tables" => vec![('s', 64, false, true)],
                "_Columns" => vec![
                    ('s', 64, false, true),
                    ('i', 2, false, true),
                    ('s', 64, false, false),
                    ('i', 2, false, false),
                ],
                _ => {
                    let own = columns.iter().filter(|c| c.table == *table);
                    own.map(|c| (c.kind, c.size, c.nullable, c.key)).collect()
                }
            };
            ensure!(!kinds.is_empty(), "the table {table} is not known");
            let mut numbers = Vec::with_capacity(rows.len());
            for row in rows {
                ensure!(row.len() == kinds.len(), "a row of {table} has the wrong length");
                let mut line = Vec::with_capacity(row.len());
                for (value, (kind, size, nullable, _)) in row.iter().zip(&kinds) {
                    line.push(match (value, kind) {
                        (Value::Nothing, _) if *nullable => 0,
                        (Value::Text(text), 's' | 'l') => texts.number(text),
                        (Value::Number(n), 'i') if *size == 4 => *n as u32 ^ 0x8000_0000,
                        (Value::Number(n), 'i') if i16::try_from(*n).is_ok() => u32::from(*n as u16 ^ 0x8000),
                        (Value::Data(data), 'v') => {
                            let Some(Value::Text(key)) = row.first() else { continue };
                            out.add(&stream_name(&format!("{table}.{key}"), false), data)?;
                            1
                        }
                        _ => anyhow::bail!("{value:?} does not fit into {table}"),
                    });
                }
                numbers.push(line);
            }
            let keys = kinds.iter().filter(|(.., key)| *key).count();
            numbers.sort_by(|a, b| a[..keys].cmp(&b[..keys]));
            let twice = numbers.windows(2).any(|pair| pair[0][..keys] == pair[1][..keys]);
            ensure!(!twice, "two rows of {table} have the same key");
            let widths: Vec<usize> =
                kinds.iter().map(|(kind, size, ..)| if *kind == 'i' { *size as usize } else { 0 }).collect();
            stored.push((*table, numbers, widths, kinds.iter().map(|k| k.0).collect::<Vec<_>>()));
        }
        let long = if texts.is_long() { 3 } else { 2 };
        for (table, rows, widths, kinds) in stored.iter().filter(|(_, rows, ..)| !rows.is_empty()) {
            let mut data = Vec::new();
            for (column, (width, kind)) in widths.iter().zip(kinds).enumerate() {
                let width = match kind {
                    'i' => *width,
                    'v' => 2,
                    _ => long,
                };
                rows.iter().for_each(|row| data.extend(&row[column].to_le_bytes()[..width]));
            }
            out.add(&stream_name(table, true), &data)?;
        }

        let mark = if texts.is_long() { 0x8000_0000 } else { 0 };
        let mut pool = (encoding as u32 | mark).to_le_bytes().to_vec();
        let mut data = Vec::new();
        for (text, uses) in &texts.list {
            let bytes = texts.encoding.encode(text).context("a text cannot be stored")?;
            let uses = u16::try_from(*uses).unwrap_or(u16::MAX);
            if let Ok(length) = u16::try_from(bytes.len()) {
                pool.extend(length.to_le_bytes());
                pool.extend(uses.to_le_bytes());
            } else {
                pool.extend([0, 0]);
                pool.extend(uses.to_le_bytes());
                pool.extend((bytes.len() as u32).to_le_bytes());
            }
            data.extend(bytes);
        }
        out.add(&stream_name("_StringPool", true), &pool)?;
        out.add(&stream_name("_StringData", true), &data)?;
        out.add("\u{5}SummaryInformation", &about.stream())
    }
}

/// Names of streams can only have 31 letters. So two ordinary letters become one from a range that nobody else uses.
pub fn stream_name(name: &str, table: bool) -> String {
    let place = |c: char| "0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz._".find(c);
    let letter = |code: usize| char::from_u32(code as u32).unwrap_or_default();
    let mut out = String::new();
    if table {
        out.push('\u{4840}');
    }
    let mut letters = name.chars().peekable();
    while let Some(c) = letters.next() {
        let Some(first) = place(c) else {
            out.push(c);
            continue;
        };
        out.push(match letters.peek().and_then(|next| place(*next)) {
            Some(second) => {
                letters.next();
                letter(0x3800 + first + (second << 6))
            }
            None => letter(0x4800 + first),
        });
    }
    out
}

/// What Windows and its Explorer show without opening the database.
pub struct About {
    pub name: String,
    pub publisher: String,
    pub comment: String,
    /// `x64;0`: the processor and the language, where 0 stands for all.
    pub template: String,
    /// The oldest version of Windows Installer that can read the package, times 100.
    pub needs: i32,
    /// Changes with every package.
    pub code: String,
    /// Seconds since 1970
    pub date: u32,
}

impl About {
    fn stream(&self) -> Vec<u8> {
        let texts = [&self.name, &self.publisher, &self.comment, &self.template];
        let encoding = Encoding::for_all(texts.iter().map(|text| text.as_str()));
        let text = |text: &str| {
            let mut bytes = encoding.encode(text).unwrap_or_default();
            bytes.push(0);
            let mut out = 30u32.to_le_bytes().to_vec();
            out.extend((bytes.len() as u32).to_le_bytes());
            bytes.resize(bytes.len().next_multiple_of(4), 0);
            out.extend(bytes);
            out
        };
        let number = |number: i32| [3u32.to_le_bytes(), number.to_le_bytes()].concat();
        // Windows counts pieces of 100 nanoseconds since 1601.
        let date = (u64::from(self.date) + 11_644_473_600) * 10_000_000;
        let date = [&64u32.to_le_bytes()[..], &date.to_le_bytes()].concat();
        let properties = [
            (1, [2u32.to_le_bytes(), (encoding as u32 & 0xffff).to_le_bytes()].concat()),
            (2, text("Installation Database")),
            (3, text(&self.name)),
            (4, text(&self.publisher)),
            (5, text("Installer")),
            (6, text(&self.comment)),
            (7, text(&self.template)),
            (9, text(&self.code)),
            (12, date.clone()),
            (13, date),
            (14, number(self.needs)),
            // The files are compressed and have long names.
            (15, number(2)),
            (18, text("Installwerk")),
            // Changes are not recommended.
            (19, number(2)),
        ];
        let (mut head, mut body): (Vec<u8>, Vec<u8>) = Default::default();
        for (id, value) in &properties {
            head.extend((*id as u32).to_le_bytes());
            head.extend(((8 + properties.len() * 8 + body.len()) as u32).to_le_bytes());
            body.extend(value);
        }
        let mut out = vec![0xfe, 0xff, 0, 0, 10, 0, 2, 0];
        out.extend([0; 16]);
        out.extend(1u32.to_le_bytes());
        // The identifier of this kind of list, and where it begins
        out.extend([
            0xe0, 0x85, 0x9f, 0xf2, 0xf9, 0x4f, 0x68, 0x10, 0xab, 0x91, 0x08, 0x00, 0x2b, 0x27, 0xb3, 0xd9,
        ]);
        out.extend(48u32.to_le_bytes());
        out.extend(((8 + head.len() + body.len()) as u32).to_le_bytes());
        out.extend((properties.len() as u32).to_le_bytes());
        out.extend(head);
        out.extend(body);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn about(name: &str) -> About {
        About {
            name: name.into(),
            publisher: "Acme".into(),
            comment: "A test".into(),
            template: "x64;0".into(),
            needs: 200,
            code: "{A0CFC986-489D-452B-8A8F-F9DBEF6916F4}".into(),
            date: 1_767_225_600,
        }
    }

    fn read(database: Database, about: &About) -> msi::Package<Cursor<Vec<u8>>> {
        let mut out = Compound::new(Cursor::new(Vec::new())).unwrap();
        database.write(&mut out, about).unwrap();
        msi::Package::open(out.finish().unwrap()).unwrap()
    }

    /// Another program reads everything, in Western and in all other letters.
    #[test]
    fn others_read_the_same() {
        for (name, codepage) in [("Grüße – €", 1252), ("メモ帳 Grüße", 65001)] {
            let mut database = Database::default();
            database.add("Property", row!["ProductName", name]);
            database.add("Property", row!["Long", "x".repeat(70_000)]);
            database.add("Media", row![1, 70_000, None::<String>, "#files.cab", "", ""]);
            database.add("Registry", row!["r", -1, "Software\\Acme", "", "", "c"]);
            database.add("Icon", row!["app.ico", vec![1u8, 2, 3]]);
            database.table("Signature");
            let mut package = read(database, &about(name));
            assert_eq!(package.database_codepage().id(), codepage);
            let about = package.summary_info();
            assert_eq!((about.subject(), about.author()), (Some(name), Some("Acme")));
            assert_eq!((about.arch(), about.word_count()), (Some("x64"), Some(2)));
            assert_eq!(
                about.creation_time().unwrap().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs(),
                1_767_225_600
            );

            let mut rows = |table: &str| -> Vec<Vec<msi::Value>> {
                let rows = package.select_rows(msi::Select::table(table)).unwrap();
                rows.map(|row| (0..row.len()).map(|i| row[i].clone()).collect()).collect()
            };
            let text = |text: &str| msi::Value::Str(text.into());
            let (none, number) = (msi::Value::Null, msi::Value::Int);
            let mut properties = rows("Property");
            properties.sort_by_key(|row| row[0].as_str().map(str::to_owned));
            assert_eq!(properties[0], [text("Long"), text(&"x".repeat(70_000))]);
            assert_eq!(properties[1], [text("ProductName"), text(name)]);
            let media =
                [number(1), number(70_000), none.clone(), text("#files.cab"), none.clone(), none.clone()];
            assert_eq!(rows("Media"), [media]);
            assert_eq!(
                rows("Registry"),
                [[text("r"), number(-1), text("Software\\Acme"), none.clone(), none, text("c")]]
            );
            assert!(rows("Signature").is_empty());
            // Every column of every table is described.
            let count = columns().filter(|c| package.has_table(c.table)).count();
            let described = package.select_rows(msi::Select::table("_Validation")).unwrap().count();
            assert_eq!(
                (described, package.streams().collect::<Vec<_>>()),
                (count, vec!["Icon.app.ico".into()])
            );
        }
    }

    /// From 65,535 texts on, their numbers need another byte.
    #[test]
    fn many_texts_have_room() {
        let mut database = Database::default();
        for i in 0..40_000 {
            database.add("Property", row![format!("Name{i}"), format!("value {i}")]);
        }
        let mut package = read(database, &about("Large"));
        let rows = package.select_rows(msi::Select::table("Property")).unwrap();
        let mut count = 0;
        for row in rows {
            let number = row[0].as_str().unwrap().strip_prefix("Name").unwrap().to_owned();
            assert_eq!(row[1].as_str(), Some(format!("value {number}").as_str()));
            count += 1;
        }
        assert_eq!(count, 40_000);
    }

    #[test]
    fn mistakes_are_noticed() {
        let write = |table: &'static str, rows: Vec<Vec<Value>>| {
            let mut database = Database::default();
            rows.into_iter().for_each(|row| database.add(table, row));
            let mut out = Compound::new(Cursor::new(Vec::new())).unwrap();
            database.write(&mut out, &about("x")).map_err(|e| e.to_string())
        };
        assert!(write("Property", vec![row!["Name", ""]]).unwrap_err().contains("does not fit"));
        assert!(write("Property", vec![row!["Name"]]).unwrap_err().contains("wrong length"));
        assert!(write("Property", vec![row!["Name", 1]]).unwrap_err().contains("does not fit"));
        assert!(write("Property", vec![row!["A", "1"], row!["A", "2"]]).unwrap_err().contains("same key"));
        assert!(write("Nonsense", vec![row!["A"]]).unwrap_err().contains("not known"));
    }
}
