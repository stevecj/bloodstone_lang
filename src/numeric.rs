#[derive(Clone, Copy)]
enum Numeric {
    Signed(u32),
    Unsigned(u32),
    Float(u32),
}

#[allow(dead_code)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Op {
    Add,
    Subtract,
    Multiply,
    Divide,
    FloorDivide,
    Modulo,
    Power,
    Less,
    LessEqual,
    Greater,
    GreaterEqual,
    NotEqual,
}

impl Op {
    pub(crate) fn symbol(self) -> &'static str {
        match self {
            Self::Add => "+",
            Self::Subtract => "-",
            Self::Multiply => "*",
            Self::Divide => "/",
            Self::FloorDivide => "//",
            Self::Modulo => "%",
            Self::Power => "**",
            Self::Less => "<",
            Self::LessEqual => "<=",
            Self::Greater => ">",
            Self::GreaterEqual => ">=",
            Self::NotEqual => "!=",
        }
    }

    pub(crate) fn is_comparison(self) -> bool {
        matches!(
            self,
            Self::Less | Self::LessEqual | Self::Greater | Self::GreaterEqual | Self::NotEqual
        )
    }
}

fn numeric_type(name: &str) -> Option<Numeric> {
    match name {
        "i8" => Some(Numeric::Signed(8)),
        "i16" => Some(Numeric::Signed(16)),
        "i32" => Some(Numeric::Signed(32)),
        "i64" => Some(Numeric::Signed(64)),
        "u8" => Some(Numeric::Unsigned(8)),
        "u16" => Some(Numeric::Unsigned(16)),
        "u32" => Some(Numeric::Unsigned(32)),
        "u64" => Some(Numeric::Unsigned(64)),
        "f32" => Some(Numeric::Float(24)),
        "f64" => Some(Numeric::Float(53)),
        _ => None,
    }
}

pub(crate) fn is_numeric(name: &str) -> bool {
    numeric_type(name).is_some()
}

pub(crate) fn result_type(op: Op, left: &str, right: &str) -> Result<&'static str, &'static str> {
    let (a, b) = (
        numeric_type(left).ok_or("operands must be numeric")?,
        numeric_type(right).ok_or("operands must be numeric")?,
    );
    if matches!(op, Op::FloorDivide | Op::Modulo)
        && (matches!(a, Numeric::Float(_)) || matches!(b, Numeric::Float(_)))
    {
        return Err("operands must be integers");
    }
    let common = match (a, b) {
        (Numeric::Float(53), _) | (_, Numeric::Float(53)) => "f64",
        (Numeric::Float(_), _) | (_, Numeric::Float(_)) => "f32",
        (Numeric::Signed(a), Numeric::Unsigned(b)) | (Numeric::Unsigned(b), Numeric::Signed(a))
            if a <= b =>
        {
            return Err("signed operand must be wider than unsigned operand");
        }
        (Numeric::Signed(a), Numeric::Signed(b))
        | (Numeric::Signed(a), Numeric::Unsigned(b))
        | (Numeric::Unsigned(b), Numeric::Signed(a)) => match a.max(b) {
            8 => "i8",
            16 => "i16",
            32 => "i32",
            _ => "i64",
        },
        (Numeric::Unsigned(a), Numeric::Unsigned(b)) => match a.max(b) {
            8 => "u8",
            16 => "u16",
            32 => "u32",
            _ => "u64",
        },
    };
    if op == Op::Power
        || (op == Op::Divide && !matches!(a, Numeric::Float(_)) && !matches!(b, Numeric::Float(_)))
    {
        Ok("f64")
    } else {
        Ok(common)
    }
}

pub(crate) fn represents_all(target: &str, source: &str) -> bool {
    match (numeric_type(target), numeric_type(source)) {
        (Some(Numeric::Signed(t)), Some(Numeric::Signed(s)))
        | (Some(Numeric::Unsigned(t)), Some(Numeric::Unsigned(s))) => t >= s,
        (Some(Numeric::Signed(t)), Some(Numeric::Unsigned(s))) => t > s,
        (Some(Numeric::Float(t)), Some(Numeric::Signed(s))) => t >= s - 1,
        (Some(Numeric::Float(t)), Some(Numeric::Unsigned(s)))
        | (Some(Numeric::Float(t)), Some(Numeric::Float(s))) => t >= s,
        _ => false,
    }
}
