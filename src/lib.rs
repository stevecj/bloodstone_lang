use std::collections::HashMap;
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
    let statements = Parser::new(source).parse()?;
    let mut output = String::from("fn main() {\n");
    for statement in statements {
        match statement {
            Statement::Assign { variable, value } => {
                output.push_str(&format!(
                    "    let _bloodstone_{variable} = {};\n",
                    value.rust()
                ));
            }
            Statement::Print(value) => {
                output.push_str(&format!("    println!(\"{{}}\", {});\n", value.rust()));
            }
            Statement::Expression(value) => {
                output.push_str(&format!("    let _ = {};\n", value.rust()));
            }
        }
    }
    output.push_str("}\n");
    Ok(output)
}

#[derive(Debug, PartialEq, Eq)]
enum Statement {
    Assign { variable: usize, value: Expression },
    Print(Expression),
    Expression(Expression),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ValueType {
    String,
    Integer,
}

impl fmt::Display for ValueType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::String => write!(f, "string"),
            Self::Integer => write!(f, "integer"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Variable {
    id: usize,
    value_type: ValueType,
}

#[derive(Debug, PartialEq, Eq)]
enum Expression {
    String(String),
    Integer(i64),
    Variable(Variable),
    Concat(Box<Expression>, Vec<Expression>),
    ToString(Box<Expression>),
}

impl Expression {
    fn value_type(&self) -> ValueType {
        match self {
            Self::String(_) | Self::Concat(..) | Self::ToString(_) => ValueType::String,
            Self::Integer(_) => ValueType::Integer,
            Self::Variable(variable) => variable.value_type,
        }
    }

    fn to_string_rust(&self) -> String {
        format!("({}).to_string()", self.rust())
    }

    fn rust(&self) -> String {
        match self {
            // Debug formatting produces a correctly escaped Rust string literal.
            Self::String(value) => format!("String::from({value:?})"),
            Self::Integer(value) => format!("{value}i64"),
            Self::Variable(variable) if variable.value_type == ValueType::String => {
                format!("_bloodstone_{}.clone()", variable.id)
            }
            Self::Variable(variable) => format!("_bloodstone_{}", variable.id),
            Self::ToString(value) => value.to_string_rust(),
            Self::Concat(receiver, arguments) => {
                if arguments.is_empty() {
                    return receiver.rust();
                }
                let mut output = format!("{{ let mut _bloodstone_result = {}; ", receiver.rust());
                for argument in arguments {
                    let value = match argument.value_type() {
                        ValueType::String => argument.rust(),
                        ValueType::Integer => argument.to_string_rust(),
                    };
                    output.push_str(&format!("_bloodstone_result.push_str(&{value}); "));
                }
                output.push_str("_bloodstone_result }");
                output
            }
        }
    }
}

struct Parser<'a> {
    source: &'a str,
    offset: usize,
    line: usize,
    column: usize,
    variables: HashMap<String, Variable>,
}

impl<'a> Parser<'a> {
    fn new(source: &'a str) -> Self {
        Self {
            source,
            offset: 0,
            line: 1,
            column: 1,
            variables: HashMap::new(),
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

    fn parse(mut self) -> Result<Vec<Statement>, Error> {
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

            statements.push(self.statement()?);
            self.skip_inline_space();
            if !matches!(self.peek(), None | Some('\n' | ';')) {
                return Err(self.error("expected a newline or ';' after the statement"));
            }
        }
    }

    fn statement(&mut self) -> Result<Statement, Error> {
        if matches!(self.peek(), Some(c) if c.is_ascii_alphabetic() || c == '_') {
            let position = (self.offset, self.line, self.column);
            let name = self.identifier()?;
            self.skip_space();
            if self.peek() == Some('=') {
                self.advance();
                self.skip_space();
                let value = self.expression()?;
                let next_variable = self.variables.len();
                let variable = self.variables.entry(name.to_owned()).or_insert(Variable {
                    id: next_variable,
                    value_type: value.value_type(),
                });
                variable.value_type = value.value_type();
                return Ok(Statement::Assign {
                    variable: variable.id,
                    value,
                });
            }
            if name == "println" && self.peek() == Some('(') {
                self.advance();
                self.skip_space();
                let value = self.expression()?;
                self.skip_space();
                self.expect(')')?;
                return Ok(Statement::Print(value));
            }
            (self.offset, self.line, self.column) = position;
        }
        Ok(Statement::Expression(self.expression()?))
    }

    fn identifier(&mut self) -> Result<&'a str, Error> {
        let start = self.offset;
        if !matches!(self.peek(), Some(c) if c.is_ascii_alphabetic() || c == '_') {
            return Err(self.error("expected a variable name or println call"));
        }
        self.advance();
        while matches!(self.peek(), Some(c) if c.is_ascii_alphanumeric() || c == '_') {
            self.advance();
        }
        Ok(&self.source[start..self.offset])
    }

    fn expression(&mut self) -> Result<Expression, Error> {
        let mut receiver = self.primary()?;
        loop {
            self.skip_inline_space();
            if self.peek() != Some('.') {
                return Ok(receiver);
            }
            self.advance();
            self.skip_space();
            let (line, column) = (self.line, self.column);
            let method = self.identifier()?;
            self.skip_space();
            self.expect('(')?;
            self.skip_space();
            let mut arguments = Vec::new();
            while self.peek() != Some(')') {
                arguments.push(self.expression()?);
                self.skip_space();
                if self.peek() != Some(',') {
                    break;
                }
                self.advance();
                self.skip_space();
            }
            self.expect(')')?;

            receiver = match (receiver.value_type(), method) {
                (ValueType::String, "concat") => Expression::Concat(Box::new(receiver), arguments),
                (ValueType::Integer, "to_s") if arguments.is_empty() => {
                    Expression::ToString(Box::new(receiver))
                }
                (ValueType::Integer, "to_s") => {
                    return Err(Error {
                        line,
                        column,
                        message: "integer method 'to_s' takes no arguments".into(),
                    });
                }
                (value_type, _) => {
                    return Err(Error {
                        line,
                        column,
                        message: format!("undefined method '{method}' for {value_type}"),
                    });
                }
            };
        }
    }

    fn primary(&mut self) -> Result<Expression, Error> {
        match self.peek() {
            Some('\'' | '"') => Ok(Expression::String(self.string()?)),
            Some('-' | '0'..='9') => Ok(Expression::Integer(self.integer()?)),
            Some(c) if c.is_ascii_alphabetic() || c == '_' => {
                let line = self.line;
                let column = self.column;
                let name = self.identifier()?;
                self.variables
                    .get(name)
                    .copied()
                    .map(Expression::Variable)
                    .ok_or_else(|| Error {
                        line,
                        column,
                        message: format!("undefined variable '{name}'"),
                    })
            }
            _ => Err(self.error("expected a string, integer, or variable")),
        }
    }

    fn integer(&mut self) -> Result<i64, Error> {
        let start = self.offset;
        if self.peek() == Some('-') {
            self.advance();
        }
        if !matches!(self.peek(), Some('0'..='9')) {
            return Err(self.error("expected a digit after '-'"));
        }
        while matches!(self.peek(), Some('0'..='9' | '_')) {
            if self.advance() == Some('_') && !matches!(self.peek(), Some('0'..='9')) {
                return Err(self.error("underscores must appear singly between digits"));
            }
        }
        let value = self.source[start..self.offset].replace('_', "");
        value
            .parse()
            .map_err(|_| self.error("integer literal is outside the 64-bit signed range"))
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
        Parser::new(source)
            .parse()
            .unwrap()
            .into_iter()
            .map(|statement| match statement {
                Statement::Print(Expression::String(value)) => value,
                other => panic!("expected a string print, got {other:?}"),
            })
            .collect()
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
    fn integer_literals() {
        assert_eq!(
            Parser::new(
                "println(0); println(-0); println(000_123); \
                 println(9_223_372_036_854_775_807); \
                 println(-9_223_372_036_854_775_808)"
            )
            .parse()
            .unwrap(),
            [
                Statement::Print(Expression::Integer(0)),
                Statement::Print(Expression::Integer(0)),
                Statement::Print(Expression::Integer(123)),
                Statement::Print(Expression::Integer(i64::MAX)),
                Statement::Print(Expression::Integer(i64::MIN)),
            ]
        );
        assert_eq!(
            Parser::new(&format!("println({}1)", "0".repeat(100)))
                .parse()
                .unwrap(),
            [Statement::Print(Expression::Integer(1))]
        );
    }

    #[test]
    fn invalid_integer_literals() {
        for source in [
            "println(1_)",
            "println(1__2)",
            "println(-_1)",
            "println(-)",
            "println(--1)",
            "println(+1)",
            "println(1_foo)",
            "println(1.0)",
            "println(0x10)",
        ] {
            assert!(Parser::new(source).parse().is_err(), "{source}");
        }
        for source in [
            "println(9223372036854775808)",
            "println(-9223372036854775809)",
            "println(999999999999999999999999999999999999999)",
        ] {
            rejects(source, "outside the 64-bit signed range");
        }
    }

    #[test]
    fn variables_are_defined_in_statement_order() {
        assert_eq!(
            Parser::new("x = 1; y = x; x = 'hello'; println(x); println(y)")
                .parse()
                .unwrap(),
            [
                Statement::Assign {
                    variable: 0,
                    value: Expression::Integer(1)
                },
                Statement::Assign {
                    variable: 1,
                    value: Expression::Variable(Variable {
                        id: 0,
                        value_type: ValueType::Integer,
                    })
                },
                Statement::Assign {
                    variable: 0,
                    value: Expression::String("hello".into())
                },
                Statement::Print(Expression::Variable(Variable {
                    id: 0,
                    value_type: ValueType::String,
                })),
                Statement::Print(Expression::Variable(Variable {
                    id: 1,
                    value_type: ValueType::Integer,
                })),
            ]
        );
        for source in ["println(x)", "x = x", "x = y; y = 1", "println(x); x = 1"] {
            rejects(source, "undefined variable");
        }
        let error = compile("\nx = missing").unwrap_err();
        assert_eq!((error.line, error.column), (2, 5));
        assert_eq!(error.message, "undefined variable 'missing'");
    }

    #[test]
    fn method_calls_are_typed_and_can_be_chained() {
        let statements = Parser::new("x = 42; x = x.to_s().concat('!', -1); println(x)")
            .parse()
            .unwrap();
        assert_eq!(
            statements,
            [
                Statement::Assign {
                    variable: 0,
                    value: Expression::Integer(42),
                },
                Statement::Assign {
                    variable: 0,
                    value: Expression::Concat(
                        Box::new(Expression::ToString(Box::new(Expression::Variable(
                            Variable {
                                id: 0,
                                value_type: ValueType::Integer,
                            }
                        )))),
                        vec![Expression::String("!".into()), Expression::Integer(-1)]
                    ),
                },
                Statement::Print(Expression::Variable(Variable {
                    id: 0,
                    value_type: ValueType::String,
                })),
            ]
        );
    }

    #[test]
    fn invalid_method_calls_are_errors() {
        for (source, message) in [
            (
                "println(1.concat())",
                "undefined method 'concat' for integer",
            ),
            ("println('x'.to_s())", "undefined method 'to_s' for string"),
            (
                "println('x'.unknown())",
                "undefined method 'unknown' for string",
            ),
            ("println(1.to_s(2))", "takes no arguments"),
            (
                "println('x'.concat(missing))",
                "undefined variable 'missing'",
            ),
            ("println('x'.concat)", "expected '('"),
            (
                "println('x'.concat(,1))",
                "expected a string, integer, or variable",
            ),
            (
                "println('x'.concat(1,,2))",
                "expected a string, integer, or variable",
            ),
        ] {
            rejects(source, message);
        }
        let error = compile("\nprintln(1.nope())").unwrap_err();
        assert_eq!((error.line, error.column), (2, 11));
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
