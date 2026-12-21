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
    let mut output = String::new();
    if statements.iter().any(Statement::needs_runtime) {
        output.push_str(include_str!("runtime.rs"));
        output.push('\n');
    }
    for statement in &statements {
        if let Statement::Function {
            name,
            parameters,
            body,
        } = statement
        {
            output.push_str(&format!(
                "#[allow(dead_code, non_snake_case, unreachable_code)]\nfn _bloodstone_function_{name}("
            ));
            for index in 0..*parameters {
                if index > 0 {
                    output.push_str(", ");
                }
                output.push_str(&format!("_bloodstone_{index}: BloodstoneValue"));
            }
            output.push_str(") -> BloodstoneValue {\n");
            for (index, statement) in body.iter().enumerate() {
                emit_statement(&mut output, statement, index + 1 == body.len());
            }
            if body.is_empty() {
                output.push_str("    BloodstoneValue::Nil\n");
            }
            output.push_str("}\n");
        }
    }
    output.push_str("fn main() {\n");
    for statement in &statements {
        if !matches!(statement, Statement::Function { .. }) {
            emit_statement(&mut output, statement, false);
        }
    }
    output.push_str("}\n");
    Ok(output)
}

fn emit_statement(output: &mut String, statement: &Statement, is_last: bool) {
    match statement {
        Statement::Assign { variable, value } => {
            output.push_str(&format!(
                "    let _bloodstone_{variable} = {};\n",
                value.rust()
            ));
            if is_last {
                output.push_str(&format!(
                    "    BloodstoneValue::from(_bloodstone_{variable})\n"
                ));
            }
        }
        Statement::Print(value) => {
            emit_print(output, value);
            if is_last {
                output.push_str("    BloodstoneValue::Nil\n");
            }
        }
        Statement::Expression(value) => {
            if is_last {
                output.push_str(&format!("    BloodstoneValue::from({})\n", value.rust()));
            } else {
                output.push_str(&format!("    let _ = {};\n", value.rust()));
            }
        }
        Statement::Return(value) => match value {
            Some(value) => output.push_str(&format!(
                "    return BloodstoneValue::from({});\n",
                value.rust()
            )),
            None => output.push_str("    return BloodstoneValue::Nil;\n"),
        },
        Statement::Function { .. } => unreachable!("nested functions are rejected by the parser"),
    }
    if is_last && matches!(statement, Statement::Return(_)) {
        output.push_str("    BloodstoneValue::Nil\n");
    }
}

fn emit_print(output: &mut String, value: &Expression) {
    let (format, value) = match value.value_type() {
        ValueType::Float => ("{:?}", value.rust()),
        ValueType::Dynamic => ("{}", format!("({}).text()", value.rust())),
        _ => ("{}", value.rust()),
    };
    output.push_str(&format!("    println!(\"{format}\", {value});\n"));
}

#[derive(Debug, PartialEq, Eq)]
enum Statement {
    Assign {
        variable: usize,
        value: Expression,
    },
    Print(Expression),
    Expression(Expression),
    Return(Option<Expression>),
    Function {
        name: String,
        parameters: usize,
        body: Vec<Statement>,
    },
}

impl Statement {
    fn needs_runtime(&self) -> bool {
        match self {
            Self::Function { .. } => true,
            Self::Assign { value, .. } | Self::Print(value) | Self::Expression(value) => {
                value.needs_runtime()
            }
            Self::Return(value) => value.as_ref().is_some_and(Expression::needs_runtime),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ValueType {
    String,
    Integer,
    Float,
    Dynamic,
}

impl fmt::Display for ValueType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::String => write!(f, "string"),
            Self::Integer => write!(f, "integer"),
            Self::Float => write!(f, "float"),
            Self::Dynamic => write!(f, "value"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Variable {
    id: usize,
    value_type: ValueType,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum IntegerType {
    I8,
    I16,
    I32,
    I64,
    U8,
    U16,
    U32,
    U64,
}

impl IntegerType {
    fn suffix(self) -> &'static str {
        match self {
            Self::I8 => "i8",
            Self::I16 => "i16",
            Self::I32 => "i32",
            Self::I64 => "i64",
            Self::U8 => "u8",
            Self::U16 => "u16",
            Self::U32 => "u32",
            Self::U64 => "u64",
        }
    }

    fn fits(self, value: i128) -> bool {
        match self {
            Self::I8 => i8::try_from(value).is_ok(),
            Self::I16 => i16::try_from(value).is_ok(),
            Self::I32 => i32::try_from(value).is_ok(),
            Self::I64 => i64::try_from(value).is_ok(),
            Self::U8 => u8::try_from(value).is_ok(),
            Self::U16 => u16::try_from(value).is_ok(),
            Self::U32 => u32::try_from(value).is_ok(),
            Self::U64 => u64::try_from(value).is_ok(),
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
struct IntegerLiteral {
    value: i128,
    integer_type: IntegerType,
}

#[derive(Debug, PartialEq, Eq)]
struct FloatLiteral {
    value: String,
    suffix: &'static str,
}

#[derive(Debug, PartialEq, Eq)]
enum Expression {
    String(String),
    Integer(IntegerLiteral),
    Float(FloatLiteral),
    Variable(Variable),
    Concat(Box<Expression>, Vec<Expression>),
    ToString(Box<Expression>),
    DynamicConcat(Box<Expression>, Vec<Expression>),
    Call(String, Vec<Expression>),
    BuiltinPrint(Box<Expression>),
}

impl Expression {
    fn value_type(&self) -> ValueType {
        match self {
            Self::String(_) | Self::Concat(..) | Self::DynamicConcat(..) | Self::ToString(_) => {
                ValueType::String
            }
            Self::Integer(_) => ValueType::Integer,
            Self::Float(_) => ValueType::Float,
            Self::Call(..) | Self::BuiltinPrint(..) => ValueType::Dynamic,
            Self::Variable(variable) => variable.value_type,
        }
    }

    fn needs_runtime(&self) -> bool {
        match self {
            Self::Call(..) | Self::DynamicConcat(..) | Self::BuiltinPrint(..) => true,
            Self::ToString(value) => value.needs_runtime(),
            Self::Concat(receiver, arguments) => {
                receiver.needs_runtime() || arguments.iter().any(Self::needs_runtime)
            }
            Self::Variable(variable) => variable.value_type == ValueType::Dynamic,
            _ => false,
        }
    }

    fn to_string_rust(&self) -> String {
        match self.value_type() {
            ValueType::Float => format!("format!(\"{{:?}}\", {})", self.rust()),
            ValueType::Dynamic => format!("({}).numeric_to_s()", self.rust()),
            _ => format!("({}).to_string()", self.rust()),
        }
    }

    fn rust(&self) -> String {
        match self {
            // Debug formatting produces a correctly escaped Rust string literal.
            Self::String(value) => format!("String::from({value:?})"),
            Self::Integer(value) => format!("{}{}", value.value, value.integer_type.suffix()),
            Self::Float(value) => format!("{}{}", value.value, value.suffix),
            Self::Variable(variable)
                if matches!(variable.value_type, ValueType::String | ValueType::Dynamic) =>
            {
                format!("_bloodstone_{}.clone()", variable.id)
            }
            Self::Variable(variable) => format!("_bloodstone_{}", variable.id),
            Self::ToString(value) => value.to_string_rust(),
            Self::Call(name, arguments) => {
                let arguments = arguments
                    .iter()
                    .map(|arg| format!("BloodstoneValue::from({})", arg.rust()))
                    .collect::<Vec<_>>()
                    .join(", ");
                format!("_bloodstone_function_{name}({arguments})")
            }
            Self::BuiltinPrint(value) => {
                let mut output = String::from("{\n");
                emit_print(&mut output, value);
                output.push_str("    BloodstoneValue::Nil\n}");
                output
            }
            Self::DynamicConcat(receiver, arguments) => {
                let arguments = arguments
                    .iter()
                    .map(|arg| format!("BloodstoneValue::from({})", arg.rust()))
                    .collect::<Vec<_>>()
                    .join(", ");
                format!("({}).concat(vec![{arguments}])", receiver.rust())
            }
            Self::Concat(receiver, arguments) => {
                if arguments.is_empty() {
                    return receiver.rust();
                }
                let mut output = format!("{{ let mut _bloodstone_result = {}; ", receiver.rust());
                for argument in arguments {
                    let value = match argument.value_type() {
                        ValueType::String => argument.rust(),
                        ValueType::Integer | ValueType::Float => argument.to_string_rust(),
                        ValueType::Dynamic => format!("({}).text()", argument.rust()),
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
    functions: HashMap<String, usize>,
    calls: Vec<(String, usize, usize, usize)>,
    in_function: bool,
}

impl<'a> Parser<'a> {
    fn new(source: &'a str) -> Self {
        Self {
            source,
            offset: 0,
            line: 1,
            column: 1,
            variables: HashMap::new(),
            functions: HashMap::new(),
            calls: Vec::new(),
            in_function: false,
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
        let statements = self.block(false)?;
        for (name, count, line, column) in &self.calls {
            match self.functions.get(name) {
                None => {
                    return Err(Error {
                        line: *line,
                        column: *column,
                        message: format!("undefined function '{name}'"),
                    })
                }
                Some(expected) if expected != count => {
                    return Err(Error {
                        line: *line,
                        column: *column,
                        message: format!(
                            "function '{name}' expects {expected} argument(s), got {count}"
                        ),
                    })
                }
                _ => {}
            }
        }
        Ok(statements)
    }

    fn block(&mut self, in_function: bool) -> Result<Vec<Statement>, Error> {
        let mut statements = Vec::new();
        loop {
            self.skip_space();
            while self.peek() == Some(';') {
                self.advance();
                self.skip_space();
            }
            if self.peek().is_none() {
                return if in_function {
                    Err(self.error("expected 'end' to close function"))
                } else {
                    Ok(statements)
                };
            }
            if self.at_keyword("end") {
                if !in_function {
                    return Err(self.error("unexpected 'end'"));
                }
                for _ in 0..3 {
                    self.advance();
                }
                return Ok(statements);
            }

            statements.push(self.statement()?);
            self.skip_inline_space();
            if !matches!(self.peek(), None | Some('\n' | ';')) {
                return Err(self.error("expected a newline or ';' after the statement"));
            }
        }
    }

    fn at_keyword(&self, keyword: &str) -> bool {
        self.source[self.offset..]
            .strip_prefix(keyword)
            .is_some_and(|rest| !matches!(rest.chars().next(), Some(c) if c.is_ascii_alphanumeric() || c == '_'))
    }

    fn statement(&mut self) -> Result<Statement, Error> {
        if self.at_keyword("def") {
            if self.in_function {
                return Err(self.error("nested function definitions are not supported"));
            }
            for _ in 0..3 {
                self.advance();
            }
            return self.function();
        }
        if self.at_keyword("return") {
            if !self.in_function {
                return Err(self.error("'return' is only allowed inside a function"));
            }
            for _ in 0..6 {
                self.advance();
            }
            self.skip_inline_space();
            let value = if matches!(self.peek(), None | Some('\n' | ';')) {
                None
            } else {
                Some(self.expression()?)
            };
            return Ok(Statement::Return(value));
        }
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

    fn function(&mut self) -> Result<Statement, Error> {
        self.skip_inline_space();
        let name = self.identifier()?.to_owned();
        if matches!(name.as_str(), "println" | "def" | "end" | "return") {
            return Err(self.error(format!("cannot define function '{name}'")));
        }
        if self.functions.contains_key(&name) {
            return Err(self.error(format!("function '{name}' is already defined")));
        }
        self.skip_inline_space();
        let parenthesized = self.peek() == Some('(');
        if parenthesized {
            self.advance();
            self.skip_space();
        }
        let mut parameters = HashMap::new();
        let has_parameters = if parenthesized {
            self.peek() != Some(')')
        } else {
            !matches!(self.peek(), None | Some('\n' | ';'))
        };
        if has_parameters {
            loop {
                let param = self.identifier()?.to_owned();
                if matches!(param.as_str(), "def" | "end" | "return") {
                    return Err(self.error(format!("invalid parameter name '{param}'")));
                }
                let id = parameters.len();
                if parameters
                    .insert(
                        param.clone(),
                        Variable {
                            id,
                            value_type: ValueType::Dynamic,
                        },
                    )
                    .is_some()
                {
                    return Err(self.error(format!("duplicate parameter '{param}'")));
                }
                if parenthesized {
                    self.skip_space();
                } else {
                    self.skip_inline_space();
                }
                if self.peek() != Some(',') {
                    break;
                }
                self.advance();
                if parenthesized {
                    self.skip_space();
                } else {
                    self.skip_inline_space();
                }
            }
        }
        if parenthesized {
            self.expect(')')?;
            self.skip_inline_space();
        }
        if !matches!(self.peek(), Some('\n' | ';')) {
            return Err(self.error("expected a newline or ';' after function header"));
        }
        let count = parameters.len();
        self.functions.insert(name.clone(), count);
        let outer_variables = std::mem::replace(&mut self.variables, parameters);
        self.in_function = true;
        let body = self.block(true)?;
        self.in_function = false;
        self.variables = outer_variables;
        Ok(Statement::Function {
            name,
            parameters: count,
            body,
        })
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
                (ValueType::Dynamic, "concat") => {
                    Expression::DynamicConcat(Box::new(receiver), arguments)
                }
                (ValueType::Integer | ValueType::Float | ValueType::Dynamic, "to_s")
                    if arguments.is_empty() =>
                {
                    Expression::ToString(Box::new(receiver))
                }
                (
                    value_type @ (ValueType::Integer | ValueType::Float | ValueType::Dynamic),
                    "to_s",
                ) => {
                    return Err(Error {
                        line,
                        column,
                        message: format!("{value_type} method 'to_s' takes no arguments"),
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
            Some('-' | '0'..='9') => self.number(),
            Some('(') => {
                self.advance();
                self.skip_space();
                let value = self.expression()?;
                self.skip_space();
                self.expect(')')?;
                Ok(value)
            }
            Some(c) if c.is_ascii_alphabetic() || c == '_' => {
                let line = self.line;
                let column = self.column;
                let name = self.identifier()?;
                self.skip_inline_space();
                if self.peek() == Some('(') {
                    self.advance();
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
                    if name == "println" {
                        if arguments.len() != 1 {
                            return Err(Error {
                                line,
                                column,
                                message: format!(
                                    "function 'println' expects 1 argument, got {}",
                                    arguments.len()
                                ),
                            });
                        }
                        return Ok(Expression::BuiltinPrint(Box::new(arguments.remove(0))));
                    }
                    self.calls
                        .push((name.to_owned(), arguments.len(), line, column));
                    return Ok(Expression::Call(name.to_owned(), arguments));
                }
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
            _ => {
                Err(self.error("expected a string, number, variable, or parenthesized expression"))
            }
        }
    }

    fn number(&mut self) -> Result<Expression, Error> {
        let start = self.offset;
        let negative = self.peek() == Some('-');
        if negative {
            self.advance();
        }
        if !matches!(self.peek(), Some('0'..='9')) {
            return Err(self.error("expected a digit after '-'"));
        }
        self.decimal_digits();
        let integer_end = self.offset;
        let mut is_float = false;
        if self.peek() == Some('.') {
            self.advance();
            is_float = true;
            if matches!(self.peek(), Some('0'..='9')) {
                self.decimal_digits();
            } else {
                if matches!(self.peek(), Some(c) if c.is_ascii_alphabetic() || c == '_') {
                    return Err(self.error(
                        "a period after a number starts a float; use parentheses for method calls",
                    ));
                }
                let value = format!("{}0", self.source[start..self.offset].replace('_', ""));
                return self.float(value, "f64");
            }
        }
        if matches!(self.peek(), Some('e' | 'E')) {
            is_float = true;
            self.advance();
            if matches!(self.peek(), Some('+' | '-')) {
                self.advance();
            }
            while self.peek() == Some('_') {
                self.advance();
            }
            if !matches!(self.peek(), Some('0'..='9')) {
                return Err(self.error("expected digits in floating-point exponent"));
            }
            self.decimal_digits();
        }
        let suffix_start = self.offset;
        while matches!(self.peek(), Some(c) if c.is_ascii_alphanumeric() || c == '_') {
            self.advance();
        }
        let suffix = &self.source[suffix_start..self.offset];
        if is_float || matches!(suffix, "f32" | "f64") {
            let value = self.source[start..suffix_start].replace('_', "");
            return self.float(value, suffix);
        }

        let integer = &self.source[start..integer_end];
        let digits = integer.strip_prefix('-').unwrap_or(integer);
        if digits.ends_with('_') || digits.contains("__") {
            return Err(self.error("underscores must appear singly between digits"));
        }
        self.integer(integer, suffix, negative)
            .map(Expression::Integer)
    }

    fn decimal_digits(&mut self) {
        while matches!(self.peek(), Some('0'..='9' | '_')) {
            self.advance();
        }
    }

    fn float(&self, value: String, suffix: &str) -> Result<Expression, Error> {
        let suffix = match suffix {
            "" | "f64" => "f64",
            "f32" => "f32",
            _ => return Err(self.error(format!("unsupported floating-point suffix '{suffix}'"))),
        };
        let finite = match suffix {
            "f32" => value.parse::<f32>().is_ok_and(f32::is_finite),
            _ => value.parse::<f64>().is_ok_and(f64::is_finite),
        };
        if !finite {
            return Err(self.error(format!(
                "floating-point literal is outside the range of {suffix}"
            )));
        }
        Ok(Expression::Float(FloatLiteral { value, suffix }))
    }

    fn integer(
        &self,
        integer: &str,
        suffix: &str,
        negative: bool,
    ) -> Result<IntegerLiteral, Error> {
        let (candidates, range_error): (&[IntegerType], String) = match suffix {
            "" | "s" => (
                &[
                    IntegerType::I8,
                    IntegerType::I16,
                    IntegerType::I32,
                    IntegerType::I64,
                ],
                "integer literal is outside the 64-bit signed range".into(),
            ),
            "u" => (
                &[
                    IntegerType::U8,
                    IntegerType::U16,
                    IntegerType::U32,
                    IntegerType::U64,
                ],
                "integer literal is outside the 64-bit unsigned range".into(),
            ),
            "i8" => (
                &[IntegerType::I8],
                "integer literal is outside the range of i8".into(),
            ),
            "i16" => (
                &[IntegerType::I16],
                "integer literal is outside the range of i16".into(),
            ),
            "i32" => (
                &[IntegerType::I32],
                "integer literal is outside the range of i32".into(),
            ),
            "i64" => (
                &[IntegerType::I64],
                "integer literal is outside the range of i64".into(),
            ),
            "u8" => (
                &[IntegerType::U8],
                "integer literal is outside the range of u8".into(),
            ),
            "u16" => (
                &[IntegerType::U16],
                "integer literal is outside the range of u16".into(),
            ),
            "u32" => (
                &[IntegerType::U32],
                "integer literal is outside the range of u32".into(),
            ),
            "u64" => (
                &[IntegerType::U64],
                "integer literal is outside the range of u64".into(),
            ),
            _ => return Err(self.error(format!("unsupported integer suffix '{suffix}'"))),
        };
        if negative && suffix.starts_with('u') {
            return Err(self.error("unsigned integer literals cannot be negative"));
        }
        let digits = integer.replace('_', "");
        let value: i128 = digits.parse().map_err(|_| self.error(&range_error))?;
        let integer_type = candidates
            .iter()
            .copied()
            .find(|candidate| candidate.fits(value))
            .ok_or_else(|| self.error(range_error))?;
        Ok(IntegerLiteral {
            value,
            integer_type,
        })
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

    fn integer(value: i128, integer_type: IntegerType) -> Expression {
        Expression::Integer(IntegerLiteral {
            value,
            integer_type,
        })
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
        use IntegerType::*;
        for (literal, value, integer_type) in [
            ("0", 0, I8),
            ("-0", 0, I8),
            ("000_123", 123, I8),
            ("127", 127, I8),
            ("128", 128, I16),
            ("-128", -128, I8),
            ("-129", -129, I16),
            ("32767s", 32767, I16),
            ("32768s", 32768, I32),
            ("-32768s", -32768, I16),
            ("-32769s", -32769, I32),
            ("2147483647", 2147483647, I32),
            ("2147483648", 2147483648, I64),
            ("-2147483648", -2147483648, I32),
            ("-2147483649", -2147483649, I64),
            ("9_223_372_036_854_775_807", i64::MAX as i128, I64),
            ("-9_223_372_036_854_775_808", i64::MIN as i128, I64),
            ("0u", 0, U8),
            ("255u", 255, U8),
            ("256u", 256, U16),
            ("65535u", 65535, U16),
            ("65536u", 65536, U32),
            ("4294967295u", 4294967295, U32),
            ("4294967296u", 4294967296, U64),
            ("18_446_744_073_709_551_615u", u64::MAX as i128, U64),
            ("-128i8", -128, I8),
            ("127i8", 127, I8),
            ("1i16", 1, I16),
            ("1i32", 1, I32),
            ("1i64", 1, I64),
            ("255u8", 255, U8),
            ("1u16", 1, U16),
            ("1u32", 1, U32),
            ("18446744073709551615u64", u64::MAX as i128, U64),
        ] {
            assert_eq!(
                Parser::new(&format!("println({literal})")).parse().unwrap(),
                [Statement::Print(integer(value, integer_type))],
                "{literal}"
            );
        }
        assert_eq!(
            Parser::new(&format!("println({}1)", "0".repeat(100)))
                .parse()
                .unwrap(),
            [Statement::Print(integer(1, I8))]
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
            "println(0x10)",
        ] {
            assert!(Parser::new(source).parse().is_err(), "{source}");
        }
        for source in [
            "println(9223372036854775808)",
            "println(-9223372036854775809)",
            "println(999999999999999999999999999999999999999)",
            "println(9223372036854775808s)",
        ] {
            rejects(source, "outside the 64-bit signed range");
        }
        for (source, message) in [
            ("println(18446744073709551616u)", "64-bit unsigned range"),
            ("println(18446744073709551616u64)", "range of u64"),
            ("println(128i8)", "range of i8"),
            ("println(-129i8)", "range of i8"),
            ("println(32768i16)", "range of i16"),
            ("println(-32769i16)", "range of i16"),
            ("println(2147483648i32)", "range of i32"),
            ("println(-2147483649i32)", "range of i32"),
            ("println(9223372036854775808i64)", "range of i64"),
            ("println(-9223372036854775809i64)", "range of i64"),
            ("println(256u8)", "range of u8"),
            ("println(65536u16)", "range of u16"),
            ("println(4294967296u32)", "range of u32"),
            ("println(-1u)", "cannot be negative"),
            ("println(-0u8)", "cannot be negative"),
            ("println(1i128)", "unsupported integer suffix"),
            ("println(1u128)", "unsupported integer suffix"),
            ("println(1s8)", "unsupported integer suffix"),
            ("println(1u8foo)", "unsupported integer suffix"),
            ("println(1_i8)", "underscores must appear singly"),
        ] {
            rejects(source, message);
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
                    value: integer(1, IntegerType::I8)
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
                    value: integer(42, IntegerType::I8),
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
                        vec![Expression::String("!".into()), integer(-1, IntegerType::I8)]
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
                "println((1).concat())",
                "undefined method 'concat' for integer",
            ),
            ("println('x'.to_s())", "undefined method 'to_s' for string"),
            (
                "println('x'.unknown())",
                "undefined method 'unknown' for string",
            ),
            ("println((1).to_s(2))", "takes no arguments"),
            (
                "println('x'.concat(missing))",
                "undefined variable 'missing'",
            ),
            ("println('x'.concat)", "expected '('"),
            (
                "println('x'.concat(,1))",
                "expected a string, number, variable, or parenthesized expression",
            ),
            (
                "println('x'.concat(1,,2))",
                "expected a string, number, variable, or parenthesized expression",
            ),
        ] {
            rejects(source, message);
        }
        let error = compile("\nprintln((1).nope())").unwrap_err();
        assert_eq!((error.line, error.column), (2, 13));
    }

    #[test]
    fn floating_point_literals() {
        for (literal, value, suffix) in [
            ("1.", "1.0", "f64"),
            ("-0.", "-0.0", "f64"),
            ("1.5", "1.5", "f64"),
            ("1.5f64", "1.5", "f64"),
            ("1.5f32", "1.5", "f32"),
            ("1f32", "1", "f32"),
            ("1f64", "1", "f64"),
            ("1e3", "1e3", "f64"),
            ("1E+3", "1E+3", "f64"),
            ("1.5e-2f32", "1.5e-2", "f32"),
            ("1__2.3__4_", "12.34", "f64"),
            ("1_2_.3_", "12.3", "f64"),
            ("1_f32", "1", "f32"),
            ("1e_2", "1e2", "f64"),
            ("1.2e__3_f64", "1.2e3", "f64"),
            ("1e-9999", "1e-9999", "f64"),
        ] {
            assert_eq!(
                Parser::new(&format!("println({literal})")).parse().unwrap(),
                [Statement::Print(Expression::Float(FloatLiteral {
                    value: value.into(),
                    suffix
                }))],
                "{literal}"
            );
        }
    }

    #[test]
    fn invalid_floating_point_literals() {
        for (source, message) in [
            ("println(1.to_s())", "use parentheses"),
            ("println(1.f32)", "use parentheses"),
            ("println(1._2)", "use parentheses"),
            ("println(1e)", "expected digits in floating-point exponent"),
            (
                "println(1e+__)",
                "expected digits in floating-point exponent",
            ),
            (
                "println(1.0e-)",
                "expected digits in floating-point exponent",
            ),
            ("println(1.0f16)", "unsupported floating-point suffix"),
            ("println(1.0i8)", "unsupported floating-point suffix"),
            ("println(1e9999)", "outside the range of f64"),
            ("println(-1e9999)", "outside the range of f64"),
            ("println(1e39f32)", "outside the range of f32"),
        ] {
            rejects(source, message);
        }
        for source in ["println(.5)", "println(+1.0)", "println(1.2.3)"] {
            assert!(Parser::new(source).parse().is_err(), "{source}");
        }
    }

    #[test]
    fn grouped_numbers_and_float_methods() {
        assert!(compile(
            "println(((1)).to_s()); println(1i8.to_s()); \
             println(1.0.to_s()); println(1f32.to_s()); println(1..to_s())"
        )
        .is_ok());
        rejects(
            "println(1.0.to_s(2))",
            "float method 'to_s' takes no arguments",
        );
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
