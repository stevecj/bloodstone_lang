use super::{Expression, FloatLiteral, IntegerLiteral, IntegerType};
use crate::numeric::{self, Op};

// Keep constant arithmetic consistent with the generated runtime.
#[derive(Clone, Copy)]
enum Number {
    Integer(i128, IntegerType),
    F32(f32),
    F64(f64),
}

impl Number {
    fn from_expression(expression: Expression) -> Result<Self, String> {
        match expression {
            Expression::Integer(value) => Ok(Self::Integer(value.value, value.integer_type)),
            Expression::Float(value) if value.suffix == "f32" => value
                .value
                .parse()
                .map(Self::F32)
                .map_err(|_| "invalid constant float".into()),
            Expression::Float(value) => value
                .value
                .parse()
                .map(Self::F64)
                .map_err(|_| "invalid constant float".into()),
            _ => Err("constant numeric expression requires numeric operands".into()),
        }
    }

    fn type_name(self) -> &'static str {
        match self {
            Self::Integer(_, ty) => ty.suffix(),
            Self::F32(_) => "f32",
            Self::F64(_) => "f64",
        }
    }

    fn f64(self) -> f64 {
        match self {
            Self::Integer(value, _) => value as f64,
            Self::F32(value) => f64::from(value),
            Self::F64(value) => value,
        }
    }

    fn f32(self) -> f32 {
        match self {
            Self::Integer(value, _) => value as f32,
            Self::F32(value) => value,
            Self::F64(value) => value as f32,
        }
    }

    fn expression(self) -> Expression {
        match self {
            Self::Integer(value, integer_type) => Expression::Integer(IntegerLiteral {
                value,
                integer_type,
            }),
            Self::F32(value) => Expression::Float(FloatLiteral {
                value: format!("{value:?}"),
                suffix: "f32",
            }),
            Self::F64(value) => Expression::Float(FloatLiteral {
                value: format!("{value:?}"),
                suffix: "f64",
            }),
        }
    }
}

fn integer(value: i128, ty: &str) -> Result<Number, String> {
    let ty = match ty {
        "i8" => IntegerType::I8,
        "i16" => IntegerType::I16,
        "i32" => IntegerType::I32,
        "i64" => IntegerType::I64,
        "u8" => IntegerType::U8,
        "u16" => IntegerType::U16,
        "u32" => IntegerType::U32,
        "u64" => IntegerType::U64,
        _ => return Err(format!("invalid numeric type '{ty}'")),
    };
    if ty.fits(value) {
        Ok(Number::Integer(value, ty))
    } else {
        Err("integer overflow in constant expression".into())
    }
}

fn cast(value: Number, target: &str) -> Result<Number, String> {
    match target {
        "f64" => Ok(Number::F64(value.f64())),
        "f32" => {
            if let Number::F64(number) = value {
                if number.is_finite() && number.abs() > f64::from(f32::MAX) {
                    return Err("constant cast is out of range".into());
                }
            }
            Ok(Number::F32(value.f32()))
        }
        _ => {
            let value = match value {
                Number::Integer(value, _) => value,
                _ if value.f64().is_finite() => value.f64().trunc() as i128,
                _ => return Err("constant cast is out of range".into()),
            };
            integer(value, target).map_err(|_| "constant cast is out of range".into())
        }
    }
}

fn binary(op: Op, left: Number, right: Number) -> Result<Number, String> {
    let ty = numeric::result_type(op, left.type_name(), right.type_name())
        .map_err(|message| format!("operator '{}': {message}", op.symbol()))?;
    if op == Op::Power {
        let (a, b) = (left.f64(), right.f64());
        if a == 0.0 && b < 0.0 {
            return Err("division by zero in constant expression".into());
        }
        let result = a.powf(b);
        if result.is_nan() || (result.is_infinite() && a.is_finite() && b.is_finite()) {
            return Err("invalid or overflowing constant exponentiation".into());
        }
        return Ok(Number::F64(result));
    }
    if ty == "f32" {
        let (a, b) = (left.f32(), right.f32());
        if op == Op::Divide && b == 0.0 {
            return Err("division by zero in constant expression".into());
        }
        return Ok(Number::F32(match op {
            Op::Add => a + b,
            Op::Subtract => a - b,
            Op::Multiply => a * b,
            Op::Divide => a / b,
            _ => unreachable!(),
        }));
    }
    if ty == "f64" {
        let (a, b) = (left.f64(), right.f64());
        if op == Op::Divide && b == 0.0 {
            return Err("division by zero in constant expression".into());
        }
        return Ok(Number::F64(match op {
            Op::Add => a + b,
            Op::Subtract => a - b,
            Op::Multiply => a * b,
            Op::Divide => a / b,
            _ => unreachable!(),
        }));
    }
    let (Number::Integer(a, _), Number::Integer(b, _)) = (left, right) else {
        unreachable!()
    };
    let value = match op {
        Op::Add => a.checked_add(b),
        Op::Subtract => a.checked_sub(b),
        Op::Multiply => a.checked_mul(b),
        Op::FloorDivide | Op::Modulo => {
            if b == 0 {
                return Err("division by zero in constant expression".into());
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
    }
    .ok_or_else(|| "integer overflow in constant expression".to_owned())?;
    integer(value, ty)
}

pub(super) fn evaluate(expression: &Expression) -> Result<Expression, String> {
    match expression {
        Expression::String(_)
        | Expression::Integer(_)
        | Expression::Float(_)
        | Expression::Bool(_)
        | Expression::FunctionValue(_)
        | Expression::Null => Ok(expression.clone()),
        Expression::Array(values) => values
            .iter()
            .map(evaluate)
            .collect::<Result<_, _>>()
            .map(Expression::Array),
        Expression::Map(entries) => entries
            .iter()
            .map(|(key, value)| Ok((evaluate(key)?, evaluate(value)?)))
            .collect::<Result<_, _>>()
            .map(Expression::Map),
        Expression::Unary(negative, value) => {
            let value = Number::from_expression(evaluate(value)?)?;
            if !negative {
                return Ok(value.expression());
            }
            let result = match value {
                Number::Integer(value, ty) => integer(-value, ty.suffix())?,
                Number::F32(value) => Number::F32(-value),
                Number::F64(value) => Number::F64(-value),
            };
            Ok(result.expression())
        }
        Expression::Binary(op, left, right) => Ok(binary(
            *op,
            Number::from_expression(evaluate(left)?)?,
            Number::from_expression(evaluate(right)?)?,
        )?
        .expression()),
        Expression::Cast(value, target) => {
            Ok(cast(Number::from_expression(evaluate(value)?)?, target)?.expression())
        }
        _ => Err("default must be a compile-time constant".into()),
    }
}
