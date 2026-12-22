#[derive(Clone, Copy)]
enum Numeric {
    Signed(u32),
    Unsigned(u32),
    Float(u32),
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
