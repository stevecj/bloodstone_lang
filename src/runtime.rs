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
    Object(std::rc::Rc<std::cell::RefCell<BloodstoneObject>>),
}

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
        (name, BloodstoneValue::Object(object)) => object.borrow().class == name,
        _ => false,
    };
    if matches {
        return value;
    }
    let integer = match &value {
        BloodstoneValue::I8(v) => Some(i128::from(*v)),
        BloodstoneValue::I16(v) => Some(i128::from(*v)),
        BloodstoneValue::I32(v) => Some(i128::from(*v)),
        BloodstoneValue::I64(v) => Some(i128::from(*v)),
        BloodstoneValue::U8(v) => Some(i128::from(*v)),
        BloodstoneValue::U16(v) => Some(i128::from(*v)),
        BloodstoneValue::U32(v) => Some(i128::from(*v)),
        BloodstoneValue::U64(v) => Some(i128::from(*v)),
        _ => None,
    };
    if let Some(integer) = integer {
        let converted = match expected {
            "i8" => i8::try_from(integer).ok().map(BloodstoneValue::I8),
            "i16" => i16::try_from(integer).ok().map(BloodstoneValue::I16),
            "i32" => i32::try_from(integer).ok().map(BloodstoneValue::I32),
            "i64" => i64::try_from(integer).ok().map(BloodstoneValue::I64),
            "u8" => u8::try_from(integer).ok().map(BloodstoneValue::U8),
            "u16" => u16::try_from(integer).ok().map(BloodstoneValue::U16),
            "u32" => u32::try_from(integer).ok().map(BloodstoneValue::U32),
            "u64" => u64::try_from(integer).ok().map(BloodstoneValue::U64),
            _ => None,
        };
        if let Some(converted) = converted {
            return converted;
        }
    }
    let source = match &value {
        BloodstoneValue::I8(_) => "i8",
        BloodstoneValue::I16(_) => "i16",
        BloodstoneValue::I32(_) => "i32",
        BloodstoneValue::I64(_) => "i64",
        BloodstoneValue::U8(_) => "u8",
        BloodstoneValue::U16(_) => "u16",
        BloodstoneValue::U32(_) => "u32",
        BloodstoneValue::U64(_) => "u64",
        BloodstoneValue::F32(_) => "f32",
        BloodstoneValue::F64(_) => "f64",
        _ => "",
    };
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
    let actual = match &value {
        BloodstoneValue::Null => "null",
        BloodstoneValue::Bool(_) => "bool",
        BloodstoneValue::String(_) => "string",
        BloodstoneValue::I8(_) => "i8",
        BloodstoneValue::I16(_) => "i16",
        BloodstoneValue::I32(_) => "i32",
        BloodstoneValue::I64(_) => "i64",
        BloodstoneValue::U8(_) => "u8",
        BloodstoneValue::U16(_) => "u16",
        BloodstoneValue::U32(_) => "u32",
        BloodstoneValue::U64(_) => "u64",
        BloodstoneValue::F32(_) => "f32",
        BloodstoneValue::F64(_) => "f64",
        BloodstoneValue::Object(object) => object.borrow().class,
    };
    eprintln!("bloodstone: expected {expected}, got {actual}");
    std::process::exit(1);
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
impl BloodstoneValue {
    fn kind(&self) -> &'static str {
        match self {
            Self::Null => "null",
            Self::Bool(_) => "bool",
            Self::String(_) => "string",
            Self::F32(_) | Self::F64(_) => "float",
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
            Self::Object(value) => match _bloodstone_invoke(Self::Object(value), "to_s", vec![]) {
                Self::String(value) => value,
                other => {
                    eprintln!(
                        "bloodstone: to_s must return a string, got {}",
                        other.kind()
                    );
                    std::process::exit(1);
                }
            },
        }
    }

    fn numeric_to_s(self) -> String {
        if matches!(
            self,
            Self::Null | Self::Bool(_) | Self::String(_) | Self::Object(_)
        ) {
            eprintln!("bloodstone: undefined method 'to_s' for {}", self.kind());
            std::process::exit(1);
        }
        self.text()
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
