use std::fmt;

#[derive(Debug, PartialEq, Eq)]
pub struct Error {
    pub line: usize,
    pub column: usize,
    pub message: String,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}: {}", self.line, self.column, self.message)
    }
}

impl std::error::Error for Error {}

/// Compile a Bloodstone source file into a self-contained Rust program.
pub fn compile(source: &str) -> Result<String, Error> {
    let strings = Parser::new(source).parse()?;
    let mut output = String::from("fn main() {\n");
    for string in strings {
        // Debug formatting produces a correctly escaped Rust string literal.
        output.push_str(&format!("    println!(\"{{}}\", {string:?});\n"));
    }
    output.push_str("}\n");
    Ok(output)
}

struct Parser<'a> {
    source: &'a str,
    offset: usize,
    line: usize,
    column: usize,
}

impl<'a> Parser<'a> {
    fn new(source: &'a str) -> Self {
        Self {
            source,
            offset: 0,
            line: 1,
            column: 1,
        }
    }

    fn error(&self, message: impl Into<String>) -> Error {
        Error {
            line: self.line,
            column: self.column,
            message: message.into(),
        }
    }

    fn peek(&self) -> Option<char> {
        self.source[self.offset..].chars().next()
    }

    fn advance(&mut self) -> Option<char> {
        let ch = self.peek()?;
        self.offset += ch.len_utf8();
        if ch == '\n' {
            self.line += 1;
            self.column = 1;
        } else {
            self.column += 1;
        }
        Some(ch)
    }

    fn skip_comment(&mut self) {
        while !matches!(self.peek(), None | Some('\n')) {
            self.advance();
        }
    }

    fn skip_inline_space(&mut self) {
        loop {
            match self.peek() {
                Some(' ' | '\t' | '\r') => {
                    self.advance();
                }
                Some('#') => self.skip_comment(),
                _ => break,
            }
        }
    }

    fn skip_space(&mut self) {
        loop {
            self.skip_inline_space();
            if self.peek() == Some('\n') {
                self.advance();
            } else {
                break;
            }
        }
    }

    fn expect(&mut self, expected: char) -> Result<(), Error> {
        if self.peek() == Some(expected) {
            self.advance();
            Ok(())
        } else {
            Err(self.error(format!("expected '{expected}'")))
        }
    }

    fn parse(mut self) -> Result<Vec<String>, Error> {
        let mut statements = Vec::new();
        loop {
            self.skip_space();
            while self.peek() == Some(';') {
                self.advance();
                self.skip_space();
            }
            if self.peek().is_none() {
                return Ok(statements);
            }

            let start = self.offset;
            while matches!(self.peek(), Some(c) if c.is_alphanumeric() || c == '_') {
                self.advance();
            }
            if &self.source[start..self.offset] != "println" {
                return Err(self.error("expected a println call"));
            }
            self.skip_space();
            self.expect('(')?;
            self.skip_space();
            statements.push(self.string()?);
            self.skip_space();
            self.expect(')')?;
            self.skip_inline_space();
            if !matches!(self.peek(), None | Some('\n' | ';')) {
                return Err(self.error("expected a newline or ';' after the call"));
            }
        }
    }

    fn string(&mut self) -> Result<String, Error> {
        let quote = match self.advance() {
            Some(c @ ('\'' | '"')) => c,
            _ => return Err(self.error("expected a string literal")),
        };
        let mut bytes = Vec::new();
        loop {
            match self.advance() {
                None => return Err(self.error("unterminated string literal")),
                Some(c) if c == quote => {
                    return String::from_utf8(bytes)
                        .map_err(|_| self.error("string literal is not valid UTF-8"));
                }
                Some('\\') if quote == '\'' => match self.advance() {
                    Some(c @ ('\\' | '\'')) => push_char(&mut bytes, c),
                    Some(c) => {
                        bytes.push(b'\\');
                        push_char(&mut bytes, c);
                    }
                    None => return Err(self.error("unterminated string literal")),
                },
                Some('\\') => self.double_escape(&mut bytes)?,
                Some('#') if quote == '"' && matches!(self.peek(), Some('{' | '$' | '@')) => {
                    return Err(self.error("string interpolation is not supported"));
                }
                Some(c) => push_char(&mut bytes, c),
            }
        }
    }

    fn double_escape(&mut self, bytes: &mut Vec<u8>) -> Result<(), Error> {
        match self.advance() {
            None => return Err(self.error("unterminated string literal")),
            Some('\n') => {}
            Some('\r') if self.peek() == Some('\n') => {
                self.advance();
            }
            Some('n') => bytes.push(b'\n'),
            Some('r') => bytes.push(b'\r'),
            Some('t') => bytes.push(b'\t'),
            Some('f') => bytes.push(0x0c),
            Some('v') => bytes.push(0x0b),
            Some('a') => bytes.push(0x07),
            Some('b') => bytes.push(0x08),
            Some('e') => bytes.push(0x1b),
            Some('s') => bytes.push(b' '),
            Some('x') => {
                let value = self.digits(16, 1, 2)?;
                bytes.push(value as u8);
            }
            Some(c @ '0'..='7') => {
                let mut value = c.to_digit(8).unwrap();
                for _ in 0..2 {
                    if let Some(digit) = self.peek().and_then(|ch| ch.to_digit(8)) {
                        self.advance();
                        value = value * 8 + digit;
                    } else {
                        break;
                    }
                }
                if value > u8::MAX as u32 {
                    return Err(self.error("octal escape exceeds one byte"));
                }
                bytes.push(value as u8);
            }
            Some('u') => self.unicode_escape(bytes)?,
            Some('c' | 'C' | 'M') => {
                return Err(self.error("control and meta escapes are not supported"));
            }
            Some(c) => push_char(bytes, c),
        }
        Ok(())
    }

    fn digits(&mut self, radix: u32, min: usize, max: usize) -> Result<u32, Error> {
        let mut value = 0;
        let mut count = 0;
        while count < max {
            match self.peek().and_then(|c| c.to_digit(radix)) {
                Some(digit) => {
                    self.advance();
                    value = value * radix + digit;
                    count += 1;
                }
                None => break,
            }
        }
        if count < min {
            Err(self.error(format!("expected {min} hexadecimal digit(s)")))
        } else {
            Ok(value)
        }
    }

    fn unicode_escape(&mut self, bytes: &mut Vec<u8>) -> Result<(), Error> {
        if self.peek() == Some('{') {
            self.advance();
            let mut count = 0;
            loop {
                while matches!(self.peek(), Some(' ' | '\t' | '\n' | '\r')) {
                    self.advance();
                }
                if self.peek() == Some('}') {
                    if count == 0 {
                        return Err(self.error("empty Unicode escape"));
                    }
                    self.advance();
                    break;
                }
                let value = self.digits(16, 1, 6)?;
                self.push_codepoint(bytes, value)?;
                count += 1;
                if !matches!(self.peek(), Some('}' | ' ' | '\t' | '\n' | '\r')) {
                    return Err(self.error("expected whitespace or '}' in Unicode escape"));
                }
            }
        } else {
            let value = self.digits(16, 4, 4)?;
            self.push_codepoint(bytes, value)?;
        }
        Ok(())
    }

    fn push_codepoint(&self, bytes: &mut Vec<u8>, value: u32) -> Result<(), Error> {
        let c = char::from_u32(value).ok_or_else(|| self.error("invalid Unicode code point"))?;
        push_char(bytes, c);
        Ok(())
    }
}

fn push_char(bytes: &mut Vec<u8>, ch: char) {
    let mut buffer = [0; 4];
    bytes.extend_from_slice(ch.encode_utf8(&mut buffer).as_bytes());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parsed(source: &str) -> Vec<String> {
        Parser::new(source).parse().unwrap()
    }

    fn rejects(source: &str, message: &str) {
        let error = Parser::new(source).parse().unwrap_err();
        assert!(error.message.contains(message), "{error}");
    }

    #[test]
    fn single_quoted_strings() {
        assert_eq!(
            parsed(r#"println(''); println('hello'); println('it\'s \\ \n \x41 " #{}')"#),
            ["", "hello", "it's \\ \\n \\x41 \" #{}"]
        );
    }

    #[test]
    fn double_quoted_escapes() {
        assert_eq!(
            parsed(r#"println("\" \\ \n \r \t \f \v \a \b \e \s \q \#")"#),
            ["\" \\ \n \r \t \u{c} \u{b} \u{7} \u{8} \u{1b}   q #"]
        );
    }

    #[test]
    fn unicode_and_byte_escapes() {
        assert_eq!(
            parsed(r#"println("é 😀 \u00e9 \u{1F600 41} \xC3\xA9 \303\251 \0 \x41 \101")"#),
            ["é 😀 é 😀A é é \0 A A"]
        );
        assert_eq!(parsed(r#"println("\x4z\1z")"#), ["\u{4}z\u{1}z"]);
    }

    #[test]
    fn multiline_and_continuation() {
        assert_eq!(
            parsed(
                "println('first\nsecond'); println(\"first\\\nsecond\"); println(\"first\\\r\nsecond\")"
            ),
            ["first\nsecond", "firstsecond", "firstsecond"]
        );
    }

    #[test]
    fn interpolation_and_unsupported_escapes_are_errors() {
        for source in [
            r##"println("#{x}")"##,
            r##"println("#$x")"##,
            r##"println("#@x")"##,
        ] {
            rejects(source, "interpolation");
        }
        for source in [
            r#"println("\cA")"#,
            r#"println("\C-A")"#,
            r#"println("\M-a")"#,
        ] {
            rejects(source, "control and meta");
        }
        assert_eq!(parsed(r#"println("\#{x}")"#), ["#{x}"]);
    }

    #[test]
    fn invalid_string_escapes_are_errors() {
        for source in [
            r#"println("\x")"#,
            r#"println("\u123")"#,
            r#"println("\u{}")"#,
            r#"println("\u{110000}")"#,
            r#"println("\uD800")"#,
            r#"println("\u{1234567}")"#,
            r#"println("\400")"#,
            r#"println("\xff")"#,
            "println('unterminated",
            "println(\"trailing\\",
        ] {
            assert!(Parser::new(source).parse().is_err(), "{source}");
        }
    }

    #[test]
    fn syntax_and_locations() {
        assert_eq!(
            parsed("# comment\n println(\n 'a' # comment\n ) ; println(\"b\") # end"),
            ["a", "b"]
        );
        for source in [
            "println 'x'",
            "println()",
            "print('x')",
            "println('x') println('y')",
            "println('x', 'y')",
        ] {
            assert!(Parser::new(source).parse().is_err(), "{source}");
        }
        let error = compile("\nprintln('x')\nprintln('y'").unwrap_err();
        assert_eq!((error.line, error.column), (3, 12));
        assert_eq!(compile("").unwrap(), "fn main() {\n}\n");
    }
}
