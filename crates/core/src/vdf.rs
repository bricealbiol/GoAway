//! Lecture du format texte de Valve (`libraryfolders.vdf`, `appmanifest_*.acf`).

use std::iter::Peekable;
use std::str::Chars;

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Text(String),
    Map(Vec<(String, Value)>),
}

impl Value {
    pub fn get(&self, name: &str) -> Option<&Value> {
        match self {
            Value::Map(items) => items.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v),
            Value::Text(_) => None,
        }
    }

    pub fn text(&self, name: &str) -> Option<&str> {
        match self.get(name)? {
            Value::Text(t) => Some(t),
            Value::Map(_) => None,
        }
    }

    pub fn entries(&self) -> &[(String, Value)] {
        match self {
            Value::Map(items) => items,
            Value::Text(_) => &[],
        }
    }
}

enum Token {
    Text(String),
    Open,
    Close,
}

fn token(chars: &mut Peekable<Chars>) -> Option<Token> {
    loop {
        match chars.next()? {
            c if c.is_whitespace() => {}
            '/' if chars.peek() == Some(&'/') => while chars.next().is_some_and(|c| c != '\n') {},
            '{' => return Some(Token::Open),
            '}' => return Some(Token::Close),
            '"' => {
                let mut s = String::new();
                while let Some(c) = chars.next() {
                    match c {
                        '"' => break,
                        '\\' => match chars.next()? {
                            'n' => s.push('\n'),
                            't' => s.push('\t'),
                            other => s.push(other),
                        },
                        c => s.push(c),
                    }
                }
                return Some(Token::Text(s));
            }
            c => {
                let mut s = String::from(c);
                while chars.peek().is_some_and(|c| !c.is_whitespace() && !"{}\"".contains(*c)) {
                    s.extend(chars.next());
                }
                return Some(Token::Text(s));
            }
        }
    }
}

fn map(chars: &mut Peekable<Chars>, depth: u8) -> Value {
    let mut items = Vec::new();
    while let Some(Token::Text(name)) = token(chars) {
        match token(chars) {
            Some(Token::Text(v)) => items.push((name, Value::Text(v))),
            // Un fichier abîmé ne doit pas faire exploser la pile.
            Some(Token::Open) if depth < 32 => items.push((name, map(chars, depth + 1))),
            _ => break,
        }
    }
    Value::Map(items)
}

pub fn parse(text: &str) -> Value {
    map(&mut text.trim_start_matches('\u{feff}').chars().peekable(), 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lit_un_manifeste() {
        let v = parse("\"AppState\"\n{\n\t\"appid\"\t\t\"620\"\n\t\"name\"\t\t\"Portal \\\"2\\\"\"\n\t\"UserConfig\"\n\t{\n\t\t\"language\"\t\t\"french\"\n\t}\n}\n");
        let app = v.get("appstate").unwrap();
        assert_eq!(app.text("appid"), Some("620"));
        assert_eq!(app.text("name"), Some("Portal \"2\""));
        assert_eq!(app.get("UserConfig").unwrap().text("language"), Some("french"));
    }

    #[test]
    fn chemins_windows_echappes() {
        let v = parse(
            r#""libraryfolders" { "0" { "path" "C:\\Program Files (x86)\\Steam" } // note
            "1" { "path" "D:\\Jeux" } }"#,
        );
        let libs = v.get("libraryfolders").unwrap();
        assert_eq!(libs.entries().len(), 2);
        assert_eq!(libs.entries()[0].1.text("path"), Some(r"C:\Program Files (x86)\Steam"));
    }

    #[test]
    fn fichier_abime() {
        parse("\"a\" { \"b\" \"c");
        parse("}}}{{{");
        parse(&"\"a\" {".repeat(10_000));
    }
}
