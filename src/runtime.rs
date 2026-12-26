#[allow(dead_code)]
#[derive(Clone)]
enum BloodstoneValue {
    Null,
    Bool(bool),
    String(String),
    I8(i8),
    I16(i16),
    I32(i32),
    I64(i64),
    U8(u8),
    U16(u16),
    U32(u32),
    U64(u64),
    F32(f32),
    F64(f64),
    Array(Vec<BloodstoneValue>),
    ClassRef(&'static str),
    Object(std::rc::Rc<std::cell::RefCell<BloodstoneObject>>),
}

#[allow(dead_code)]
struct BloodstoneObject {
    class: &'static str,
    fields: std::collections::HashMap<&'static str, BloodstoneField>,
}

struct BloodstoneField {
    mutable: bool,
    value: BloodstoneValue,
    type_name: Option<&'static str>,
}

#[allow(dead_code)]
fn _bloodstone_check_type(value: BloodstoneValue, expected: &str) -> BloodstoneValue {
    if let Some(element) = expected
        .strip_prefix("array<")
        .and_then(|s| s.strip_suffix('>'))
    {
        if let BloodstoneValue::Array(values) = value {
            return BloodstoneValue::Array(
                values
                    .into_iter()
                    .map(|value| _bloodstone_check_type(value, element))
                    .collect(),
            );
        }
    }
    let matches = match (expected, &value) {
        ("any", _)
        | ("null", BloodstoneValue::Null)
        | ("bool", BloodstoneValue::Bool(_))
        | ("string", BloodstoneValue::String(_))
        | ("i8", BloodstoneValue::I8(_))
        | ("i16", BloodstoneValue::I16(_))
        | ("i32", BloodstoneValue::I32(_))
        | ("i64", BloodstoneValue::I64(_))
        | ("u8", BloodstoneValue::U8(_))
        | ("u16", BloodstoneValue::U16(_))
        | ("u32", BloodstoneValue::U32(_))
        | ("u64", BloodstoneValue::U64(_))
        | ("f32", BloodstoneValue::F32(_))
        | ("f64", BloodstoneValue::F64(_)) => true,
        (name, BloodstoneValue::Object(object)) => _bloodstone_is_a(object.borrow().class, name),
        ("class", BloodstoneValue::ClassRef(_)) => true,
        _ => false,
    };
    if matches {
        return value;
    }
    let integer = _bloodstone_integer(&value);
    if let Some(integer) = integer {
        if let Some(converted) = _bloodstone_try_integer(integer, expected) {
            return converted;
        }
    }
    let source = value.type_name();
    if numeric::represents_all(expected, source) {
        if let Some(integer) = integer {
            match expected {
                "f32" => return BloodstoneValue::F32(integer as f32),
                "f64" => return BloodstoneValue::F64(integer as f64),
                _ => {}
            }
        }
        if let (BloodstoneValue::F32(number), "f64") = (&value, expected) {
            return BloodstoneValue::F64(f64::from(*number));
        }
    }
    let actual = value.type_name();
    eprintln!("bloodstone: expected {expected}, got {actual}");
    std::process::exit(1);
}

#[allow(dead_code)]
fn _bloodstone_index(receiver: BloodstoneValue, index: BloodstoneValue) -> BloodstoneValue {
    let Some(index) = _bloodstone_integer(&index).and_then(|value| usize::try_from(value).ok())
    else {
        eprintln!("bloodstone: array index must be a non-negative integer");
        std::process::exit(1);
    };
    match receiver {
        BloodstoneValue::Array(values) => values.get(index).cloned().unwrap_or_else(|| {
            eprintln!(
                "bloodstone: array index {index} out of bounds for length {}",
                values.len()
            );
            std::process::exit(1);
        }),
        other => {
            eprintln!("bloodstone: cannot index {}; expected array", other.kind());
            std::process::exit(1);
        }
    }
}

macro_rules! bloodstone_value_from {
    ($($ty:ty => $variant:ident),* $(,)?) => {
        $(impl From<$ty> for BloodstoneValue {
            fn from(value: $ty) -> Self {
                Self::$variant(value)
            }
        })*
    };
}

bloodstone_value_from! {
    bool => Bool, String => String, i8 => I8, i16 => I16, i32 => I32, i64 => I64,
    u8 => U8, u16 => U16, u32 => U32, u64 => U64, f32 => F32, f64 => F64,
}

#[allow(dead_code)]
fn _bloodstone_truthy(value: &BloodstoneValue) -> bool {
    !matches!(value, BloodstoneValue::Null | BloodstoneValue::Bool(false))
}

#[allow(dead_code)]
fn _bloodstone_math_error(message: &str) -> ! {
    eprintln!("bloodstone: {message}");
    std::process::exit(1)
}

#[allow(dead_code)]
fn _bloodstone_integer(value: &BloodstoneValue) -> Option<i128> {
    match value {
        BloodstoneValue::I8(v) => Some(i128::from(*v)),
        BloodstoneValue::I16(v) => Some(i128::from(*v)),
        BloodstoneValue::I32(v) => Some(i128::from(*v)),
        BloodstoneValue::I64(v) => Some(i128::from(*v)),
        BloodstoneValue::U8(v) => Some(i128::from(*v)),
        BloodstoneValue::U16(v) => Some(i128::from(*v)),
        BloodstoneValue::U32(v) => Some(i128::from(*v)),
        BloodstoneValue::U64(v) => Some(i128::from(*v)),
        _ => None,
    }
}

#[allow(dead_code)]
fn _bloodstone_try_integer(value: i128, ty: &str) -> Option<BloodstoneValue> {
    match ty {
        "i8" => i8::try_from(value).ok().map(BloodstoneValue::I8),
        "i16" => i16::try_from(value).ok().map(BloodstoneValue::I16),
        "i32" => i32::try_from(value).ok().map(BloodstoneValue::I32),
        "i64" => i64::try_from(value).ok().map(BloodstoneValue::I64),
        "u8" => u8::try_from(value).ok().map(BloodstoneValue::U8),
        "u16" => u16::try_from(value).ok().map(BloodstoneValue::U16),
        "u32" => u32::try_from(value).ok().map(BloodstoneValue::U32),
        "u64" => u64::try_from(value).ok().map(BloodstoneValue::U64),
        _ => None,
    }
}

#[allow(dead_code)]
fn _bloodstone_integer_result(value: Option<i128>, ty: &str) -> BloodstoneValue {
    value
        .and_then(|value| _bloodstone_try_integer(value, ty))
        .unwrap_or_else(|| _bloodstone_math_error("integer overflow"))
}

#[allow(dead_code)]
fn _bloodstone_float64(value: &BloodstoneValue) -> f64 {
    match value {
        BloodstoneValue::F32(v) => f64::from(*v),
        BloodstoneValue::F64(v) => *v,
        _ => _bloodstone_integer(value).expect("numeric operand") as f64,
    }
}

#[allow(dead_code)]
fn _bloodstone_float32(value: &BloodstoneValue) -> f32 {
    match value {
        BloodstoneValue::F32(v) => *v,
        _ => _bloodstone_integer(value).expect("numeric operand") as f32,
    }
}

#[allow(dead_code)]
fn _bloodstone_cast(value: BloodstoneValue, target: &str) -> BloodstoneValue {
    let source = value.type_name();
    if !numeric::is_numeric(source) {
        _bloodstone_math_error(&format!(
            "cannot cast {source} to {target}: expected numeric value"
        ));
    }
    if target == "f64" {
        return BloodstoneValue::F64(_bloodstone_float64(&value));
    }
    if target == "f32" {
        if let BloodstoneValue::F64(number) = &value {
            if number.is_finite() && number.abs() > f64::from(f32::MAX) {
                _bloodstone_math_error(&format!(
                    "cannot cast {source} to {target}: value out of range"
                ));
            }
            return BloodstoneValue::F32(*number as f32);
        }
        return BloodstoneValue::F32(_bloodstone_float32(&value));
    }
    let integer = match &value {
        BloodstoneValue::F32(number) => f64::from(*number),
        BloodstoneValue::F64(number) => *number,
        _ => {
            return _bloodstone_try_integer(_bloodstone_integer(&value).expect("integer"), target)
                .unwrap_or_else(|| {
                    _bloodstone_math_error(&format!(
                        "cannot cast {source} to {target}: value out of range"
                    ))
                });
        }
    };
    if integer.is_finite() {
        // Every supported integer target fits strictly inside i128.
        if let Some(result) = _bloodstone_try_integer(integer.trunc() as i128, target) {
            return result;
        }
    }
    _bloodstone_math_error(&format!(
        "cannot cast {source} to {target}: value out of range"
    ))
}

#[allow(dead_code)]
fn _bloodstone_unary(value: BloodstoneValue, negative: bool) -> BloodstoneValue {
    if !numeric::is_numeric(value.type_name()) {
        _bloodstone_math_error("unary operand must be numeric");
    }
    if !negative {
        return value;
    }
    match value {
        BloodstoneValue::F32(v) => BloodstoneValue::F32(-v),
        BloodstoneValue::F64(v) => BloodstoneValue::F64(-v),
        _ => _bloodstone_integer_result(
            _bloodstone_integer(&value).and_then(i128::checked_neg),
            value.type_name(),
        ),
    }
}

#[allow(dead_code)]
fn _bloodstone_binary(
    left: BloodstoneValue,
    right: BloodstoneValue,
    op: numeric::Op,
) -> BloodstoneValue {
    use numeric::Op;
    let ty =
        numeric::result_type(op, left.type_name(), right.type_name()).unwrap_or_else(|message| {
            _bloodstone_math_error(&format!("operator '{}': {message}", op.symbol()))
        });
    if op == Op::Power {
        let a = _bloodstone_float64(&left);
        let b = _bloodstone_float64(&right);
        if a == 0.0 && b < 0.0 {
            _bloodstone_math_error("division by zero");
        }
        let result = a.powf(b);
        if result.is_nan() || (result.is_infinite() && a.is_finite() && b.is_finite()) {
            _bloodstone_math_error("invalid or overflowing exponentiation");
        }
        return BloodstoneValue::F64(result);
    }
    if ty == "f32" {
        let a = _bloodstone_float32(&left);
        let b = _bloodstone_float32(&right);
        if op == Op::Divide && b == 0.0 {
            _bloodstone_math_error("division by zero");
        }
        return BloodstoneValue::F32(match op {
            Op::Add => a + b,
            Op::Subtract => a - b,
            Op::Multiply => a * b,
            Op::Divide => a / b,
            _ => unreachable!(),
        });
    }
    if ty == "f64" {
        let a = _bloodstone_float64(&left);
        let b = _bloodstone_float64(&right);
        if op == Op::Divide && b == 0.0 {
            _bloodstone_math_error("division by zero");
        }
        return BloodstoneValue::F64(match op {
            Op::Add => a + b,
            Op::Subtract => a - b,
            Op::Multiply => a * b,
            Op::Divide => a / b,
            _ => unreachable!(),
        });
    }
    let a = _bloodstone_integer(&left).expect("integer operand");
    let b = _bloodstone_integer(&right).expect("integer operand");
    let result = match op {
        Op::Add => a.checked_add(b),
        Op::Subtract => a.checked_sub(b),
        Op::Multiply => a.checked_mul(b),
        Op::FloorDivide | Op::Modulo => {
            if b == 0 {
                _bloodstone_math_error("division by zero");
            }
            let quotient = a / b;
            let remainder = a % b;
            let adjust = remainder != 0 && (a < 0) != (b < 0);
            Some(if op == Op::FloorDivide {
                quotient - i128::from(adjust)
            } else if adjust {
                remainder + b
            } else {
                remainder
            })
        }
        _ => unreachable!(),
    };
    _bloodstone_integer_result(result, ty)
}

#[allow(dead_code)]
fn bloodstone_quote(value: &str) -> String {
    let mut output = String::from("\"");
    let mut chars = value.chars().peekable();
    while let Some(character) = chars.next() {
        match character {
            '"' => output.push_str("\\\""),
            '\\' => output.push_str("\\\\"),
            '\n' => output.push_str("\\n"),
            '\r' => output.push_str("\\r"),
            '\t' => output.push_str("\\t"),
            '\u{000c}' => output.push_str("\\f"),
            '\u{000b}' => output.push_str("\\v"),
            '\u{0007}' => output.push_str("\\a"),
            '\u{0008}' => output.push_str("\\b"),
            '\u{001b}' => output.push_str("\\e"),
            '#' if matches!(chars.peek().copied(), Some('{' | '$' | '@')) => output.push_str("\\#"),
            character if character.is_control() => {
                output.push_str(&format!("\\u{{{:x}}}", character as u32))
            }
            character => output.push(character),
        }
    }
    output.push('"');
    output
}

#[allow(dead_code)]
impl BloodstoneValue {
    fn type_name(&self) -> &'static str {
        match self {
            Self::Null => "null",
            Self::Bool(_) => "bool",
            Self::String(_) => "string",
            Self::I8(_) => "i8",
            Self::I16(_) => "i16",
            Self::I32(_) => "i32",
            Self::I64(_) => "i64",
            Self::U8(_) => "u8",
            Self::U16(_) => "u16",
            Self::U32(_) => "u32",
            Self::U64(_) => "u64",
            Self::F32(_) => "f32",
            Self::F64(_) => "f64",
            Self::Array(_) => "array",
            Self::ClassRef(_) => "class",
            Self::Object(object) => object.borrow().class,
        }
    }

    fn kind(&self) -> &'static str {
        match self {
            Self::Null => "null",
            Self::Bool(_) => "bool",
            Self::String(_) => "string",
            Self::Array(_) => "array",
            Self::F32(_) | Self::F64(_) => "float",
            Self::ClassRef(_) => "class",
            Self::Object(value) => value.borrow().class,
            _ => "integer",
        }
    }

    fn text(self) -> String {
        match self {
            Self::Null => String::new(),
            Self::Bool(value) => value.to_string(),
            Self::String(value) => value,
            Self::I8(value) => value.to_string(),
            Self::I16(value) => value.to_string(),
            Self::I32(value) => value.to_string(),
            Self::I64(value) => value.to_string(),
            Self::U8(value) => value.to_string(),
            Self::U16(value) => value.to_string(),
            Self::U32(value) => value.to_string(),
            Self::U64(value) => value.to_string(),
            Self::F32(value) => format!("{value:?}"),
            Self::F64(value) => format!("{value:?}"),
            Self::Array(values) => format!(
                "[{}]",
                values
                    .into_iter()
                    .map(Self::repr)
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            Self::ClassRef(class) => format!("#<Class:{class}>"),
            Self::Object(value) => match _bloodstone_invoke(Self::Object(value), "$str", vec![]) {
                Self::String(value) => value,
                other => {
                    eprintln!(
                        "bloodstone: $.str must return a string, got {}",
                        other.kind()
                    );
                    std::process::exit(1);
                }
            },
        }
    }

    fn repr(self) -> String {
        match self {
            Self::Null => "null".into(),
            Self::Bool(value) => value.to_string(),
            Self::String(value) => bloodstone_quote(&value),
            Self::I8(value) => format!("{value}i8"),
            Self::I16(value) => format!("{value}i16"),
            Self::I32(value) => format!("{value}i32"),
            Self::I64(value) => format!("{value}i64"),
            Self::U8(value) => format!("{value}u8"),
            Self::U16(value) => format!("{value}u16"),
            Self::U32(value) => format!("{value}u32"),
            Self::U64(value) => format!("{value}u64"),
            Self::F32(value) => format!("{value:?}f32"),
            Self::F64(value) => format!("{value:?}f64"),
            Self::Array(values) => format!(
                "[{}]",
                values
                    .into_iter()
                    .map(Self::repr)
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            Self::ClassRef(class) => format!("#<Class:{class}>"),
            Self::Object(value) => match _bloodstone_invoke(Self::Object(value), "$repr", vec![]) {
                Self::String(value) => value,
                other => {
                    eprintln!(
                        "bloodstone: $.repr must return a string, got {}",
                        other.kind()
                    );
                    std::process::exit(1);
                }
            },
        }
    }

    fn concat(self, arguments: Vec<Self>) -> String {
        match self {
            Self::String(mut value) => {
                for argument in arguments {
                    value.push_str(&argument.text());
                }
                value
            }
            other => {
                eprintln!("bloodstone: undefined method 'concat' for {}", other.kind());
                std::process::exit(1);
            }
        }
    }

    fn get_field(self, name: &str) -> Self {
        match self {
            Self::ClassRef(class) => _bloodstone_get_class_field(class, name),
            Self::Object(object) => {
                let object = object.borrow();
                object
                    .fields
                    .get(name)
                    .map(|field| field.value.clone())
                    .unwrap_or_else(|| {
                        eprintln!("bloodstone: undefined member '{name}' for {}", object.class);
                        std::process::exit(1);
                    })
            }
            other => {
                eprintln!("bloodstone: undefined member '{name}' for {}", other.kind());
                std::process::exit(1);
            }
        }
    }

    fn set_field(self, name: &str, value: Self) -> Self {
        match self {
            Self::ClassRef(class) => _bloodstone_set_class_field(class, name, value),
            Self::Object(object) => {
                let mut object = object.borrow_mut();
                let class = object.class;
                let field = object.fields.get_mut(name).unwrap_or_else(|| {
                    eprintln!("bloodstone: undefined member '{name}' for {class}");
                    std::process::exit(1);
                });
                if !field.mutable {
                    eprintln!("bloodstone: cannot assign to immutable member '{name}'");
                    std::process::exit(1);
                }
                let value = match field.type_name {
                    Some(name) => _bloodstone_check_type(value, name),
                    None => value,
                };
                field.value = value.clone();
                value
            }
            other => {
                eprintln!("bloodstone: undefined member '{name}' for {}", other.kind());
                std::process::exit(1);
            }
        }
    }
}
