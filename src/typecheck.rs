use std::cell::Cell;
use std::collections::{HashMap, HashSet};

use super::arguments;
use super::basic::{
    argument_names, check_call, display_method_name, file_open_parameters, print_parameter, Class,
    Error, Expression, MethodKind, Mixin, ParameterSpec, Statement,
};
use super::numeric;

fn map_type(name: &str) -> Option<(&str, &str, &str)> {
    for kind in ["map_fixed_mut", "map_fixed", "map_mut", "map_literal"] {
        let Some(arguments) = name
            .strip_prefix(kind)
            .and_then(|name| name.strip_prefix('<'))
            .and_then(|name| name.strip_suffix('>'))
        else {
            continue;
        };
        let mut depth = 0;
        for (index, character) in arguments.char_indices() {
            match character {
                '<' => depth += 1,
                '>' => depth -= 1,
                ',' if depth == 0 => {
                    let key = arguments[..index].trim();
                    let value = arguments[index + 1..].trim();
                    if !key.is_empty() && !value.is_empty() {
                        return Some((kind, key, value));
                    }
                }
                _ => {}
            }
        }
    }
    None
}

fn contains_map_literal_type(name: &str) -> bool {
    if let Some((kind, key, value)) = map_type(name) {
        return kind == "map_literal"
            || contains_map_literal_type(key)
            || contains_map_literal_type(value);
    }
    name.strip_prefix("array<")
        .and_then(|element| element.strip_suffix('>'))
        .is_some_and(contains_map_literal_type)
}

fn primitive_key_type(name: &str) -> bool {
    matches!(
        name,
        "null_type"
            | "bool"
            | "char"
            | "string"
            | "i8"
            | "i16"
            | "i32"
            | "i64"
            | "u8"
            | "u16"
            | "u32"
            | "u64"
            | "f32"
            | "f64"
    )
}

fn builtin_exception_parent(name: &str) -> Option<&'static str> {
    match name {
        "std::exception" => Some("std::base_exception"),
        "std::argument_error"
        | "std::arithmetic_error"
        | "std::index_error"
        | "std::io_error"
        | "std::key_error"
        | "std::parse_error"
        | "std::range_error"
        | "std::type_error" => Some("std::exception"),
        "std::zero_division_error" | "std::overflow_error" => Some("std::arithmetic_error"),
        "std::signal" | "std::exit" => Some("std::base_exception"),
        _ => None,
    }
}

fn is_builtin_exception_type(name: &str) -> bool {
    matches!(
        name,
        "std::base_exception"
            | "std::exception"
            | "std::argument_error"
            | "std::arithmetic_error"
            | "std::index_error"
            | "std::io_error"
            | "std::key_error"
            | "std::parse_error"
            | "std::range_error"
            | "std::type_error"
            | "std::zero_division_error"
            | "std::overflow_error"
            | "std::signal"
            | "std::exit"
    )
}

#[derive(Clone, PartialEq, Eq)]
struct Signature {
    parameters: Vec<(ParameterSpec, String)>,
    result: String,
}

#[derive(Clone)]
struct ClassInfo {
    parent: Option<String>,
    mixins: HashSet<String>,
    fields: HashMap<String, String>,
    methods: HashMap<String, Signature>,
    class_fields: HashMap<String, String>,
    hierarchy_fields: HashMap<String, String>,
    class_methods: HashMap<String, Signature>,
    hierarchy_methods: HashMap<String, Signature>,
}

struct Checker {
    functions: HashMap<String, Signature>,
    classes: HashMap<String, ClassInfo>,
    mixins: HashSet<String>,
    positions: HashMap<usize, (usize, usize)>,
    position: Cell<(usize, usize)>,
}

fn signature(statement: &Statement) -> Signature {
    if let Statement::Function {
        name,
        parameter_types,
        parameter_specs,
        return_type,
        ..
    } = statement
    {
        let parameters = parameter_types
            .iter()
            .zip(parameter_specs)
            .map(|(ty, spec)| (spec.clone(), ty.as_deref().unwrap_or("any").to_owned()))
            .collect();
        Signature {
            parameters,
            result: if matches!(name.as_str(), "$str" | "$repr") {
                "string".into()
            } else {
                return_type.as_deref().unwrap_or("any").to_owned()
            },
        }
    } else {
        unreachable!()
    }
}

fn literal_type(expression: &Expression) -> &'static str {
    match expression {
        Expression::String(_) | Expression::Concat(..) => "string",
        Expression::Integer(value) => value.integer_type.suffix(),
        Expression::Float(value) => value.suffix,
        Expression::Bool(_) => "bool",
        Expression::FunctionValue(_) => "func",
        Expression::Null | Expression::BuiltinPrint(_) | Expression::BuiltinWrite(_) => "null_type",
        _ => "any",
    }
}

fn field_literal_type(expression: &Expression) -> String {
    match expression {
        Expression::Array(values) => format!(
            "array<{}>",
            common_literal_type(values.iter().map(field_literal_type))
        ),
        Expression::Map(entries) => {
            let key = common_literal_type(entries.iter().map(|(key, _)| field_literal_type(key)));
            let value =
                common_literal_type(entries.iter().map(|(_, value)| field_literal_type(value)));
            format!("map_literal<{key}, {value}>")
        }
        _ => literal_type(expression).into(),
    }
}

fn common_literal_type(mut types: impl Iterator<Item = String>) -> String {
    let first = types.next().unwrap_or_else(|| "any".into());
    if types.all(|ty| ty == first) {
        first
    } else {
        "any".into()
    }
}

impl Checker {
    fn error(&self, message: impl Into<String>) -> Error {
        let (line, column) = self.position.get();
        Error {
            line,
            column,
            message: message.into(),
        }
    }

    fn locate(&self, statement: &Statement) {
        let key = statement as *const Statement as usize;
        if let Some(position) = self.positions.get(&key) {
            self.position.set(*position);
        }
    }

    fn valid_type(&self, name: &str) -> Result<(), Error> {
        if let Some(element) = name
            .strip_prefix("array<")
            .and_then(|s| s.strip_suffix('>'))
        {
            return self.valid_type(element);
        }
        if let Some((kind, key, value)) = map_type(name) {
            if kind == "map_literal" {
                return Err(self.error(format!("unknown type '{name}'")));
            }
            if !primitive_key_type(key) {
                return Err(self.error(format!(
                    "map key type must be a primitive immutable type, got '{key}'"
                )));
            }
            self.valid_type(key)?;
            return self.valid_type(value);
        }
        if matches!(
            name,
            "any"
                | "null_type"
                | "bool"
                | "char"
                | "string"
                | "i8"
                | "i16"
                | "i32"
                | "i64"
                | "u8"
                | "u16"
                | "u32"
                | "u64"
                | "f32"
                | "f64"
                | "progression"
                | "std::base_exception"
                | "std::exception"
                | "std::argument_error"
                | "std::arithmetic_error"
                | "std::index_error"
                | "std::io_error"
                | "std::key_error"
                | "std::parse_error"
                | "std::range_error"
                | "std::type_error"
                | "std::zero_division_error"
                | "std::overflow_error"
                | "std::signal"
                | "std::exit"
                | "class"
                | "func"
                | "callable"
                | "type"
                | "std::time::timestamp"
        ) || self.classes.contains_key(name)
            || self.mixins.contains(name)
        {
            Ok(())
        } else {
            Err(self.error(format!("unknown type '{name}'")))
        }
    }

    fn compatible(&self, expected: &str, actual: &str) -> Result<(), Error> {
        if let (
            Some((expected_kind, expected_key, expected_value)),
            Some((actual_kind, actual_key, actual_value)),
        ) = (map_type(expected), map_type(actual))
        {
            if actual_kind != "map_literal" && expected_kind != actual_kind {
                return Err(self.error(format!("type mismatch: expected {expected}, got {actual}")));
            }
            if actual_kind != "map_literal"
                && (expected_key != actual_key || expected_value != actual_value)
            {
                return Err(self.error(format!("type mismatch: expected {expected}, got {actual}")));
            }
            self.compatible(expected_key, actual_key)?;
            return self.compatible(expected_value, actual_value);
        }
        if let (Some(expected), Some(actual)) = (
            expected
                .strip_prefix("array<")
                .and_then(|s| s.strip_suffix('>')),
            actual
                .strip_prefix("array<")
                .and_then(|s| s.strip_suffix('>')),
        ) {
            return self.compatible(expected, actual);
        }
        if expected == "any"
            || actual == "any"
            || expected == actual
            || (expected == "type" && actual == "class")
            || (expected == "callable" && matches!(actual, "func" | "class" | "type"))
            || self.is_subclass(actual, expected)
            || self
                .classes
                .get(actual)
                .is_some_and(|info| info.mixins.contains(expected))
            || numeric::represents_all(expected, actual)
        {
            Ok(())
        } else {
            Err(self.error(format!("type mismatch: expected {expected}, got {actual}")))
        }
    }

    fn is_subclass(&self, actual: &str, expected: &str) -> bool {
        let mut current = Some(actual);
        while let Some(name) = current {
            if name == expected {
                return true;
            }
            current = self
                .classes
                .get(name)
                .and_then(|info| info.parent.as_deref())
                .or_else(|| builtin_exception_parent(name));
        }
        false
    }

    fn validate_catch_selector(&self, selector: &Expression) -> Result<(), Error> {
        match selector {
            Expression::Array(values) => {
                for value in values {
                    self.validate_catch_selector(value)?;
                }
            }
            Expression::NamedValue(name) if self.classes.contains_key(name) => {
                if !self.is_subclass(name, "std::base_exception") {
                    return Err(self.error(format!(
                        "catch type '{name}' is not a subtype of 'std::base_exception'"
                    )));
                }
            }
            Expression::TypeValue(name) if is_builtin_exception_type(name) => {
                if !self.is_subclass(name, "std::base_exception") {
                    return Err(self.error(format!(
                        "catch type '{name}' is not a subtype of 'std::base_exception'"
                    )));
                }
            }
            Expression::TypeValue(name) => {
                return Err(self.error(format!("catch selector '{name}' is not an exception type")));
            }
            Expression::NamedValue(name)
                if self.functions.contains_key(name) || self.mixins.contains(name) =>
            {
                return Err(self.error(format!("catch selector '{name}' is not an exception type")));
            }
            _ => {}
        }
        Ok(())
    }

    fn catches_only_standard_exception(&self, selector: &Expression) -> bool {
        match selector {
            Expression::Array(values) => values
                .iter()
                .all(|value| self.catches_only_standard_exception(value)),
            Expression::NamedValue(name) if self.classes.contains_key(name) => {
                self.is_subclass(name, "std::exception")
            }
            Expression::TypeValue(name) => self.is_subclass(name, "std::exception"),
            _ => false,
        }
    }

    fn varying_method(&self, class: &str, name: &str, class_side: bool) -> bool {
        fn lookup<'a>(info: &'a ClassInfo, name: &str, class_side: bool) -> Option<&'a Signature> {
            if class_side {
                info.class_methods
                    .get(name)
                    .or_else(|| info.hierarchy_methods.get(name))
            } else {
                info.methods.get(name)
            }
        }
        let original = self
            .classes
            .get(class)
            .and_then(|info| lookup(info, name, class_side));
        self.classes.iter().any(|(candidate, info)| {
            candidate != class
                && self.is_subclass(candidate, class)
                && lookup(info, name, class_side) != original
        })
    }

    fn arguments(
        &self,
        arguments: &[Expression],
        signature: &Signature,
        variables: &HashMap<usize, String>,
        class: Option<&str>,
    ) -> Result<(), Error> {
        let specs: Vec<_> = signature
            .parameters
            .iter()
            .map(|(spec, _)| arguments::Parameter {
                name: &spec.name,
                keyword_only: spec.keyword_only,
                has_default: spec.default.is_some(),
                variadic: spec.variadic,
                callback: spec.callback,
            })
            .collect();
        for argument in arguments {
            if let Expression::Keyword(name, value) = argument {
                if name == "$context" {
                    let actual = self.expression(value, variables, class)?;
                    self.compatible("context", &actual)?;
                }
            }
        }
        let supplied = arguments.iter().filter_map(|argument| match argument {
            Expression::Keyword(name, _) if name == "$context" => None,
            Expression::Keyword(name, value) => Some((Some(name.as_str()), value.as_ref())),
            value => Some((None, value)),
        });
        if let Ok(bound) = arguments::bind(&specs, supplied) {
            for ((spec, expected), argument) in signature.parameters.iter().zip(bound.values) {
                if let Some(argument) = argument {
                    let actual = self.expression(argument, variables, class)?;
                    let expected = if spec.variadic && expected == "any" {
                        "array<any>"
                    } else {
                        expected
                    };
                    self.compatible(expected, &actual)?;
                }
                if spec.variadic {
                    let expected = expected
                        .strip_prefix("array<")
                        .and_then(|name| name.strip_suffix('>'))
                        .unwrap_or("any");
                    for argument in &bound.rest {
                        let actual = self.expression(argument, variables, class)?;
                        self.compatible(expected, &actual)?;
                    }
                }
            }
        } else {
            for argument in arguments {
                self.expression(argument, variables, class)?;
            }
        }
        Ok(())
    }

    fn expression(
        &self,
        expression: &Expression,
        variables: &HashMap<usize, String>,
        class: Option<&str>,
    ) -> Result<String, Error> {
        let result = match expression {
            Expression::Closure(closure) => {
                let position = self.position.get();
                let mut closure = closure.borrow_mut();
                let mut inner_variables = variables.clone();
                for ((id, annotation), spec) in closure
                    .parameter_ids
                    .iter()
                    .zip(&closure.parameter_types)
                    .zip(&closure.parameter_specs)
                {
                    let ty = annotation.as_deref().unwrap_or("any");
                    self.valid_type(ty)?;
                    if let Some(default) = &spec.default {
                        for id in super::basic::closure_bindings(&[Statement::Expression(
                            default.clone(),
                        )]) {
                            inner_variables.insert(id, "func".into());
                        }
                        let actual = self.expression(default, &inner_variables, class)?;
                        self.compatible(ty, &actual)?;
                    }
                    inner_variables.insert(*id, ty.to_owned());
                }
                let return_type = closure.return_type.clone();
                if let Some(ty) = &return_type {
                    self.valid_type(ty)?;
                }
                self.body(
                    &mut closure.body,
                    &mut inner_variables,
                    class,
                    return_type.as_deref(),
                    true,
                )?;
                self.position.set(position);
                "func".into()
            }
            Expression::Array(values) => {
                let mut element = None;
                for value in values {
                    let ty = self.expression(value, variables, class)?;
                    element = Some(match element {
                        None => ty,
                        Some(previous) if previous == ty => previous,
                        Some(_) => "any".into(),
                    });
                }
                format!("array<{}>", element.unwrap_or_else(|| "any".into()))
            }
            Expression::TypeValue(_) => "type".into(),
            Expression::ImplicitTypeValue(..) => "any".into(),
            Expression::NamedValue(name) => {
                if self.classes.contains_key(name) {
                    "class".into()
                } else if self.mixins.contains(name) {
                    "type".into()
                } else if self.functions.contains_key(name) {
                    "func".into()
                } else {
                    return Err(self.error(format!("unknown type or function '{name}'")));
                }
            }
            Expression::ParameterizedType(_, arguments) => {
                for argument in arguments {
                    let actual = self.expression(argument, variables, class)?;
                    self.compatible("type", &actual)?;
                }
                "type".into()
            }
            Expression::Map(entries) => {
                let mut key_type = None;
                let mut value_type = None;
                for (key, value) in entries {
                    let key = self.expression(key, variables, class)?;
                    if key != "any" && !primitive_key_type(&key) {
                        return Err(self.error(format!(
                            "map keys must have a primitive immutable type, got {key}"
                        )));
                    }
                    key_type = Some(match key_type {
                        None => key,
                        Some(previous) if previous == key => previous,
                        Some(_) => "any".into(),
                    });
                    let value = self.expression(value, variables, class)?;
                    value_type = Some(match value_type {
                        None => value,
                        Some(previous) if previous == value => previous,
                        Some(_) => "any".into(),
                    });
                }
                format!(
                    "map_literal<{}, {}>",
                    key_type.unwrap_or_else(|| "any".into()),
                    value_type.unwrap_or_else(|| "any".into())
                )
            }
            Expression::Index(receiver, index) => {
                let receiver = self.expression(receiver, variables, class)?;
                let index = self.expression(index, variables, class)?;
                if receiver == "any" {
                    "any".into()
                } else if let Some(element) = receiver
                    .strip_prefix("array<")
                    .and_then(|s| s.strip_suffix('>'))
                {
                    if index != "any"
                        && !matches!(
                            index.as_str(),
                            "i8" | "i16" | "i32" | "i64" | "u8" | "u16" | "u32" | "u64"
                        )
                    {
                        return Err(
                            self.error(format!("array index must be an integer, got {index}"))
                        );
                    }
                    element.to_owned()
                } else if let Some((_, key, value)) = map_type(&receiver) {
                    self.compatible(key, &index)?;
                    value.to_owned()
                } else {
                    return Err(
                        self.error(format!("cannot index {receiver}; expected array or map"))
                    );
                }
            }
            Expression::Cast(value, target) => {
                if !numeric::is_numeric(target) {
                    return Err(
                        self.error(format!("cast target '{target}' must be a numeric type"))
                    );
                }
                let source = self.expression(value, variables, class)?;
                if source != "any" && !numeric::is_numeric(&source) {
                    return Err(self.error(format!(
                        "cannot cast {source} to {target}: expected numeric value"
                    )));
                }
                target.clone()
            }
            Expression::Unary(_, value) => {
                let ty = self.expression(value, variables, class)?;
                if ty != "any" && !numeric::is_numeric(&ty) {
                    return Err(self.error(format!("unary operand must be numeric, got {ty}")));
                }
                ty
            }
            Expression::Binary(op, left, right) => {
                let left = self.expression(left, variables, class)?;
                let right = self.expression(right, variables, class)?;
                if left == "any" || right == "any" {
                    for ty in [&left, &right] {
                        if ty != "any" && !numeric::is_numeric(ty) {
                            return Err(self.error(format!(
                                "operator '{}' requires numeric operands, got {ty}",
                                op.symbol()
                            )));
                        }
                        if matches!(op, numeric::Op::FloorDivide | numeric::Op::Modulo)
                            && matches!(ty.as_str(), "f32" | "f64")
                        {
                            return Err(self.error(format!(
                                "operator '{}' requires integer operands",
                                op.symbol()
                            )));
                        }
                    }
                    if op.is_comparison() {
                        "bool".into()
                    } else if *op == numeric::Op::Power {
                        "f64".into()
                    } else {
                        "any".into()
                    }
                } else {
                    let result = numeric::result_type(*op, &left, &right).map_err(|message| {
                        self.error(format!(
                            "operator '{}' with {left} and {right}: {message}",
                            op.symbol()
                        ))
                    })?;
                    if op.is_comparison() {
                        "bool".into()
                    } else {
                        result.into()
                    }
                }
            }
            Expression::Variable(variable) => variables
                .get(&variable.id)
                .cloned()
                .unwrap_or_else(|| "any".into()),
            Expression::Keyword(_, value) => self.expression(value, variables, class)?,
            Expression::SelfRef => class.unwrap_or("any").to_owned(),
            Expression::ClassSelfRef => "class".into(),
            Expression::ClassRef(name) => {
                if !self.classes.contains_key(name) {
                    return Err(self.error(format!("unknown class '{name}'")));
                }
                "class".into()
            }
            Expression::FunctionValue(_) => "func".into(),
            Expression::ImplicitValue(owner, name, kind) => {
                if *kind == MethodKind::Mixin {
                    return Ok("any".into());
                }
                let info = self.classes.get(owner);
                let ty = if matches!(kind, MethodKind::Class | MethodKind::Hierarchy) {
                    info.and_then(|info| {
                        info.class_fields
                            .get(name)
                            .or_else(|| info.hierarchy_fields.get(name))
                            .cloned()
                            .or_else(|| {
                                (info.methods.contains_key(name)
                                    || info.class_methods.contains_key(name)
                                    || info.hierarchy_methods.contains_key(name))
                                .then(|| "func".into())
                            })
                    })
                } else {
                    info.and_then(|info| {
                        info.fields
                            .get(name)
                            .cloned()
                            .or_else(|| info.methods.contains_key(name).then(|| "func".into()))
                    })
                };
                ty.or_else(|| self.functions.contains_key(name).then(|| "func".into()))
                    .unwrap_or_else(|| "any".into())
            }
            Expression::ContextValue => "context".into(),
            Expression::Invoke(function, arguments) => {
                let callable = self.expression(function, variables, class)?;
                if !matches!(
                    callable.as_str(),
                    "func" | "class" | "type" | "callable" | "any"
                ) {
                    return Err(self.error(format!("{callable} is not callable")));
                }
                if let Expression::FunctionValue(name) = function.as_ref() {
                    if name == "std::file::open" {
                        let parameters = file_open_parameters();
                        check_call(
                            &parameters,
                            &argument_names(arguments),
                            "function 'std::file::open'",
                            "",
                        )
                        .map_err(|message| self.error(message))?;
                        let signature = Signature {
                            parameters: parameters
                                .into_iter()
                                .map(|parameter| {
                                    let ty = if parameter.callback {
                                        "callable"
                                    } else {
                                        "string"
                                    };
                                    (parameter, ty.into())
                                })
                                .collect(),
                            result: "any".into(),
                        };
                        self.arguments(arguments, &signature, variables, class)?;
                        return Ok("any".into());
                    }
                    if matches!(name.as_str(), "print" | "println") {
                        let spec = print_parameter(name);
                        check_call(
                            std::slice::from_ref(&spec),
                            &argument_names(arguments),
                            &format!("function '{name}'"),
                            "",
                        )
                        .map_err(|message| self.error(message))?;
                        self.arguments(
                            arguments,
                            &Signature {
                                parameters: vec![(spec, "any".into())],
                                result: "null_type".into(),
                            },
                            variables,
                            class,
                        )?;
                        return Ok("null_type".into());
                    }
                }
                for argument in arguments {
                    self.expression(argument, variables, class)?;
                }
                "any".into()
            }
            Expression::Construct(name, arguments) => {
                if let Some(info) = self.classes.get(name) {
                    if let Some(init) = info.methods.get("init") {
                        self.arguments(arguments, init, variables, class)?;
                    } else {
                        for argument in arguments {
                            self.expression(argument, variables, class)?;
                        }
                    }
                }
                name.clone()
            }
            Expression::Call(name, arguments) => {
                if let Some(signature) = self.functions.get(name) {
                    self.arguments(arguments, signature, variables, class)?;
                    signature.result.clone()
                } else if let Some(info) = self.classes.get(name) {
                    if arguments.iter().any(
                        |argument| matches!(argument, Expression::Keyword(name, _) if name == "$context"),
                    ) {
                        for argument in arguments {
                            self.expression(argument, variables, class)?;
                        }
                        "any".into()
                    } else if let Some(init) = info.methods.get("init") {
                        self.arguments(arguments, init, variables, class)?;
                        name.clone()
                    } else {
                        for argument in arguments {
                            self.expression(argument, variables, class)?;
                        }
                        name.clone()
                    }
                } else {
                    for argument in arguments {
                        self.expression(argument, variables, class)?;
                    }
                    "any".into()
                }
            }
            Expression::ImplicitCall(name, arguments) => {
                let field = class
                    .and_then(|class| self.classes.get(class))
                    .is_some_and(|info| info.fields.contains_key(name));
                let signature = class
                    .and_then(|name| self.classes.get(name))
                    .and_then(|info| info.methods.get(name))
                    .or_else(|| self.functions.get(name));
                if field || class.is_some_and(|class| self.varying_method(class, name, false)) {
                    for argument in arguments {
                        self.expression(argument, variables, class)?;
                    }
                    "any".into()
                } else if let Some(signature) = signature {
                    self.arguments(arguments, signature, variables, class)?;
                    signature.result.clone()
                } else {
                    "any".into()
                }
            }
            Expression::ImplicitClassCall(name, arguments) => {
                let field = class
                    .and_then(|class| self.classes.get(class))
                    .is_some_and(|info| {
                        info.class_fields.contains_key(name)
                            || info.hierarchy_fields.contains_key(name)
                    });
                let signature = class
                    .and_then(|name| self.classes.get(name))
                    .and_then(|info| {
                        info.class_methods
                            .get(name)
                            .or_else(|| info.hierarchy_methods.get(name))
                    })
                    .or_else(|| self.functions.get(name));
                if field || class.is_some_and(|class| self.varying_method(class, name, true)) {
                    for argument in arguments {
                        self.expression(argument, variables, class)?;
                    }
                    "any".into()
                } else if let Some(signature) = signature {
                    self.arguments(arguments, signature, variables, class)?;
                    signature.result.clone()
                } else {
                    "any".into()
                }
            }
            Expression::SuperMethod(class, kind, name, arguments) => {
                if matches!(kind, MethodKind::Mixin | MethodKind::Function) {
                    for argument in arguments {
                        self.expression(argument, variables, None)?;
                    }
                    "any".into()
                } else {
                    let signature = self
                        .classes
                        .get(class)
                        .and_then(|info| info.parent.as_ref())
                        .and_then(|parent| self.classes.get(parent))
                        .and_then(|info| match kind {
                            MethodKind::Instance => info.methods.get(name),
                            MethodKind::Class => info
                                .class_methods
                                .get(name)
                                .or_else(|| info.hierarchy_methods.get(name)),
                            MethodKind::Hierarchy => info.hierarchy_methods.get(name),
                            MethodKind::Function => None,
                            MethodKind::Mixin => None,
                        })
                        .ok_or_else(|| {
                            self.error(format!(
                                "undefined superclass method '{}'",
                                display_method_name(name)
                            ))
                        })?;
                    self.arguments(arguments, signature, variables, Some(class))?;
                    signature.result.clone()
                }
            }
            Expression::Member(receiver, name, _) => {
                if name == "NAN" {
                    if let Expression::TypeValue(ty) = receiver.as_ref() {
                        if matches!(ty.as_str(), "f32" | "f64") {
                            return Ok(ty.clone());
                        }
                    }
                }
                let class_side = match receiver.as_ref() {
                    Expression::ClassRef(class) => Some(class.as_str()),
                    Expression::ClassSelfRef => class,
                    _ => None,
                };
                if let Some(class_side) = class_side {
                    let info = self.classes.get(class_side);
                    info.and_then(|info| {
                        info.class_fields
                            .get(name)
                            .or_else(|| info.hierarchy_fields.get(name))
                            .cloned()
                            .or_else(|| {
                                (info.methods.contains_key(name)
                                    || info.class_methods.contains_key(name)
                                    || info.hierarchy_methods.contains_key(name))
                                .then(|| "func".into())
                            })
                    })
                    .unwrap_or_else(|| "any".into())
                } else {
                    let receiver = self.expression(receiver, variables, class)?;
                    if receiver == "progression" && name == "endless" {
                        return Ok("bool".into());
                    }
                    self.classes
                        .get(&receiver)
                        .and_then(|info| {
                            info.fields
                                .get(name)
                                .cloned()
                                .or_else(|| info.methods.contains_key(name).then(|| "func".into()))
                        })
                        .or_else(|| {
                            (is_builtin_exception_type(&receiver)
                                && self.is_subclass(&receiver, "std::exception")
                                && name == "message")
                                .then(|| "any".into())
                        })
                        .unwrap_or_else(|| "any".into())
                }
            }
            Expression::Method(receiver, name, arguments) => {
                if name == "new" {
                    if let Expression::TypeValue(ty) = receiver.as_ref() {
                        if is_builtin_exception_type(ty) {
                            let parameters = if matches!(
                                ty.as_str(),
                                "std::base_exception" | "std::signal" | "std::exit"
                            ) {
                                Vec::new()
                            } else {
                                vec![(
                                    ParameterSpec {
                                        name: "message".into(),
                                        default: None,
                                        keyword_only: false,
                                        variadic: false,
                                        mutable: false,
                                        callback: false,
                                        id: usize::MAX,
                                    },
                                    "any".into(),
                                )]
                            };
                            let signature = Signature {
                                parameters,
                                result: ty.clone(),
                            };
                            self.arguments(arguments, &signature, variables, class)?;
                            return Ok(ty.clone());
                        }
                    }
                }
                if matches!(receiver.as_ref(), Expression::TypeValue(ty) if ty == "progression")
                    && name == "new"
                {
                    for argument in arguments {
                        if let Expression::Keyword(name, value) = argument {
                            if name == "$context" {
                                let actual = self.expression(value, variables, class)?;
                                self.compatible("context", &actual)?;
                            }
                        }
                    }
                    let parameters =
                        ["start", "stop", "step", "endless"].map(|name| arguments::Parameter {
                            name,
                            keyword_only: false,
                            has_default: name != "start",
                            variadic: false,
                            callback: false,
                        });
                    let bound = arguments::bind(
                        &parameters,
                        arguments.iter().filter_map(|arg| match arg {
                            Expression::Keyword(name, _) if name == "$context" => None,
                            Expression::Keyword(name, value) => {
                                Some((Some(name.as_str()), value.as_ref()))
                            }
                            value => Some((None, value)),
                        }),
                    )
                    .map_err(|error| self.error(format!("progression.new: {error}")))?;
                    let mut common: Option<String> = None;
                    let mut unknown = false;
                    for (index, value) in bound.values.into_iter().enumerate() {
                        let Some(value) = value else { continue };
                        let ty = self.expression(value, variables, class)?;
                        let valid = if index == 3 {
                            ty == "bool" || ty == "any"
                        } else {
                            ty == "any"
                                || (index == 1 && ty == "null_type")
                                || matches!(
                                    ty.as_str(),
                                    "i8" | "i16" | "i32" | "i64" | "u8" | "u16" | "u32" | "u64"
                                )
                        };
                        if !valid {
                            return Err(self.error(format!(
                                "progression.new: invalid {} argument of type {ty}",
                                parameters[index].name
                            )));
                        }
                        if index < 3 && ty != "null_type" {
                            if ty == "any" {
                                unknown = true;
                            } else if !unknown {
                                common = Some(if let Some(previous) = &common {
                                    numeric::result_type(numeric::Op::Add, previous, &ty)
                                        .map_err(|error| {
                                            self.error(format!("progression.new: {error}"))
                                        })?
                                        .to_owned()
                                } else {
                                    ty
                                });
                            }
                        }
                    }
                    return Ok("progression".into());
                }
                if matches!(receiver.as_ref(), Expression::TypeValue(ty) if ty == "std::time::timestamp")
                    && matches!(
                        name.as_str(),
                        "new"
                            | "parse"
                            | "from_second"
                            | "from_millisecond"
                            | "from_microsecond"
                            | "from_nanosecond"
                            | "now"
                    )
                {
                    for argument in arguments {
                        if let Expression::Keyword(name, value) = argument {
                            if name == "$context" {
                                let actual = self.expression(value, variables, class)?;
                                self.compatible("context", &actual)?;
                            }
                        }
                    }
                    let names: &[&str] = match name.as_str() {
                        "new" => &["second", "nanosecond"],
                        "parse" => &["text"],
                        "from_second" => &["second"],
                        "from_millisecond" => &["millisecond"],
                        "from_microsecond" => &["microsecond"],
                        "from_nanosecond" => &["nanosecond"],
                        "now" => &[],
                        _ => unreachable!(),
                    };
                    let parameters: Vec<_> = names
                        .iter()
                        .map(|name| arguments::Parameter {
                            name,
                            keyword_only: false,
                            has_default: false,
                            variadic: false,
                            callback: false,
                        })
                        .collect();
                    let bound = arguments::bind(
                        &parameters,
                        arguments.iter().filter_map(|arg| match arg {
                            Expression::Keyword(name, _) if name == "$context" => None,
                            Expression::Keyword(name, value) => {
                                Some((Some(name.as_str()), value.as_ref()))
                            }
                            value => Some((None, value)),
                        }),
                    )
                    .map_err(|error| self.error(format!("timestamp.{name}: {error}")))?;
                    for value in bound.values.into_iter().flatten() {
                        let ty = self.expression(value, variables, class)?;
                        if name == "parse" {
                            if ty != "any" && ty != "string" {
                                return Err(self.error(format!(
                                    "timestamp.parse requires a string, got {ty}"
                                )));
                            }
                        } else if ty != "any"
                            && !matches!(
                                ty.as_str(),
                                "i8" | "i16" | "i32" | "i64" | "u8" | "u16" | "u32" | "u64"
                            )
                        {
                            return Err(self.error(format!(
                                "timestamp.{name} requires integer arguments, got {ty}"
                            )));
                        }
                    }
                    return Ok("std::time::timestamp".into());
                }
                let class_side = match receiver.as_ref() {
                    Expression::ClassRef(class) => Some(class.as_str()),
                    Expression::ClassSelfRef => class,
                    _ => None,
                };
                let receiver_type = if class_side.is_some() {
                    "class".to_owned()
                } else {
                    self.expression(receiver, variables, class)?
                };
                let iterator = if receiver_type == "string" {
                    matches!(name.as_str(), "each_char" | "each_grapheme")
                } else if receiver_type.starts_with("array<") {
                    matches!(name.as_str(), "each" | "each_index" | "each_with_index")
                } else if map_type(&receiver_type).is_some() {
                    matches!(
                        name.as_str(),
                        "each" | "each_pair" | "each_key" | "each_value" | "each_with_index"
                    )
                } else {
                    false
                };
                if iterator {
                    let parameters = [arguments::Parameter {
                        name: "callable",
                        keyword_only: false,
                        has_default: false,
                        variadic: false,
                        callback: true,
                    }];
                    arguments::bind(
                        &parameters,
                        arguments.iter().filter_map(|argument| match argument {
                            Expression::Keyword(name, _) if name == "$context" => None,
                            Expression::Keyword(name, value) => {
                                Some((Some(name.as_str()), value.as_ref()))
                            }
                            value => Some((None, value)),
                        }),
                    )
                    .map_err(|error| self.error(format!("{name}: {error}")))?;
                    let signature = Signature {
                        parameters: vec![(
                            ParameterSpec {
                                name: "callable".into(),
                                default: None,
                                keyword_only: false,
                                variadic: false,
                                mutable: false,
                                callback: true,
                                id: usize::MAX,
                            },
                            "callable".into(),
                        )],
                        result: receiver_type.clone(),
                    };
                    self.arguments(arguments, &signature, variables, class)?;
                    return Ok(receiver_type);
                }
                let signature = if let Some(class_side) = class_side {
                    self.classes.get(class_side).and_then(|info| {
                        info.class_methods
                            .get(name)
                            .or_else(|| info.hierarchy_methods.get(name))
                    })
                } else {
                    self.classes
                        .get(&receiver_type)
                        .and_then(|info| info.methods.get(name))
                };
                let varying = match (receiver.as_ref(), class_side) {
                    (Expression::ClassSelfRef, Some(class_side)) => {
                        self.varying_method(class_side, name, true)
                    }
                    (_, None) => self.varying_method(&receiver_type, name, false),
                    _ => false,
                };
                if varying {
                    for argument in arguments {
                        self.expression(argument, variables, class)?;
                    }
                    if matches!(name.as_str(), "$str" | "$repr") {
                        "string".into()
                    } else {
                        "any".into()
                    }
                } else if let Some(signature) = signature {
                    self.arguments(arguments, signature, variables, class)?;
                    signature.result.clone()
                } else {
                    for argument in arguments {
                        self.expression(argument, variables, class)?;
                        if let Expression::Keyword(name, value) = argument {
                            if name == "$context" {
                                let actual = self.expression(value, variables, class)?;
                                self.compatible("context", &actual)?;
                            }
                        }
                    }
                    let arguments: Vec<_> = arguments
                        .iter()
                        .filter(|argument| {
                            !matches!(argument, Expression::Keyword(name, _) if name == "$context")
                        })
                        .collect();
                    if matches!(name.as_str(), "$str" | "$repr") {
                        if !arguments.is_empty() {
                            return Err(self.error(format!(
                                "method '{}' takes no arguments",
                                display_method_name(name)
                            )));
                        }
                        "string".into()
                    } else if receiver_type.starts_with("array<") && name == "length" {
                        if !arguments.is_empty() {
                            return Err(self.error("method 'length' takes no arguments"));
                        }
                        "u64".into()
                    } else if let Some((kind, key, value)) = map_type(&receiver_type) {
                        match name.as_str() {
                            "length" => {
                                if !arguments.is_empty() {
                                    return Err(self.error("method 'length' takes no arguments"));
                                }
                                "u64".into()
                            }
                            "insert" if kind == "map_mut" => {
                                if arguments.len() != 2 {
                                    return Err(self.error(format!(
                                        "method 'insert' takes 2 arguments, got {}",
                                        arguments.len()
                                    )));
                                }
                                self.compatible(
                                    key,
                                    &self.expression(arguments[0], variables, class)?,
                                )?;
                                self.compatible(
                                    value,
                                    &self.expression(arguments[1], variables, class)?,
                                )?;
                                "any".into()
                            }
                            "remove" if kind == "map_mut" => {
                                if arguments.len() != 1 {
                                    return Err(self.error(format!(
                                        "method 'remove' takes 1 argument, got {}",
                                        arguments.len()
                                    )));
                                }
                                self.compatible(
                                    key,
                                    &self.expression(arguments[0], variables, class)?,
                                )?;
                                "any".into()
                            }
                            "insert" | "remove" => {
                                return Err(self.error(format!(
                                    "method '{name}' is only available on map_mut"
                                )));
                            }
                            _ => "any".into(),
                        }
                    } else if receiver_type == "string" && matches!(name.as_str(), "concat" | "fmt")
                    {
                        "string".into()
                    } else {
                        "any".into()
                    }
                }
            }
            Expression::Concat(receiver, arguments) => {
                self.expression(receiver, variables, class)?;
                for argument in arguments {
                    self.expression(argument, variables, class)?;
                }
                "string".into()
            }
            Expression::BuiltinPrint(value) | Expression::BuiltinWrite(value) => {
                self.expression(value, variables, class)?;
                literal_type(expression).into()
            }
            _ => literal_type(expression).into(),
        };
        Ok(result)
    }

    fn body(
        &self,
        body: &mut [Statement],
        variables: &mut HashMap<usize, String>,
        class: Option<&str>,
        return_type: Option<&str>,
        implicit_return: bool,
    ) -> Result<(), Error> {
        for id in super::basic::closure_bindings(body) {
            variables.entry(id).or_insert_with(|| "func".into());
        }
        if body.is_empty() && implicit_return {
            if let Some(expected) = return_type {
                self.compatible(expected, "null_type")?;
            }
        }
        let len = body.len();
        for (index, statement) in body.iter_mut().enumerate() {
            self.locate(statement);
            let is_last = implicit_return && index + 1 == len;
            let result = match statement {
                Statement::Assign {
                    variable,
                    value,
                    declaration,
                    mutable,
                    annotation,
                } => {
                    let actual = self.expression(value, variables, class)?;
                    if *declaration {
                        if let Some(expected) = annotation.as_deref() {
                            self.valid_type(expected)?;
                            self.compatible(expected, &actual)?;
                            variables.insert(*variable, expected.to_owned());
                        } else {
                            if contains_map_literal_type(&actual) {
                                return Err(self.error(
                                    "map literals require an explicit map type annotation",
                                ));
                            }
                            variables.insert(
                                *variable,
                                if *mutable {
                                    "any".into()
                                } else {
                                    actual.clone()
                                },
                            );
                        }
                    } else {
                        let expected = variables.get(variable).map(String::as_str).unwrap_or("any");
                        self.compatible(expected, &actual)?;
                        if expected != "any" {
                            *annotation = Some(expected.to_owned());
                        }
                    }
                    match variables.get(variable).map(String::as_str) {
                        Some(expected) if expected != "any" => expected.to_owned(),
                        _ => actual,
                    }
                }
                Statement::Print(value) => {
                    self.expression(value, variables, class)?;
                    "null_type".into()
                }
                Statement::Discard(value) => {
                    self.expression(value, variables, class)?;
                    "null_type".into()
                }
                Statement::Expression(value) => self.expression(value, variables, class)?,
                Statement::Return(value) => {
                    let actual = if let Some(value) = value {
                        self.expression(value, variables, class)?
                    } else {
                        "null_type".into()
                    };
                    if let Some(expected) = return_type {
                        self.compatible(expected, &actual)?;
                    } else if contains_map_literal_type(&actual) {
                        return Err(
                            self.error("map literals require an explicit map type annotation")
                        );
                    }
                    continue;
                }
                Statement::SetMember {
                    receiver,
                    name,
                    value,
                } => {
                    let class_side = match receiver {
                        Expression::ClassRef(class_name) => Some(class_name.clone()),
                        Expression::ClassSelfRef => class.map(str::to_owned),
                        _ => None,
                    };
                    let receiver_type = self.expression(receiver, variables, class)?;
                    if receiver_type == "context" {
                        return Err(self.error("context members are immutable"));
                    }
                    if receiver_type == "progression" {
                        return Err(self.error("progression properties are immutable"));
                    }
                    let actual = self.expression(value, variables, class)?;
                    let expected = if let Some(class_name) = class_side.as_deref() {
                        self.classes.get(class_name).and_then(|info| {
                            info.class_fields
                                .get(name)
                                .or_else(|| info.hierarchy_fields.get(name))
                        })
                    } else {
                        self.classes
                            .get(&receiver_type)
                            .and_then(|info| info.fields.get(name))
                    };
                    if let Some(expected) = expected {
                        self.compatible(expected, &actual)?;
                    }
                    expected
                        .filter(|ty| ty.as_str() != "any")
                        .cloned()
                        .unwrap_or(actual)
                }
                Statement::SetIndex {
                    receiver,
                    index,
                    value,
                } => {
                    let receiver_type = self.expression(receiver, variables, class)?;
                    let index_type = self.expression(index, variables, class)?;
                    let actual = self.expression(value, variables, class)?;
                    if receiver_type == "any" {
                        "any".into()
                    } else if let Some((kind, key, expected_value)) = map_type(&receiver_type) {
                        if !matches!(kind, "map_fixed_mut" | "map_mut") {
                            return Err(self
                                .error(format!("cannot assign through index of {receiver_type}")));
                        }
                        self.compatible(key, &index_type)?;
                        self.compatible(expected_value, &actual)?;
                        expected_value.to_owned()
                    } else {
                        return Err(self.error("invalid assignment target"));
                    }
                }
                Statement::Conditional {
                    condition,
                    then_body,
                    elifs,
                    else_body,
                } => {
                    let position = self.position.get();
                    self.expression(condition, variables, class)?;
                    self.body(then_body, variables, class, return_type, is_last)?;
                    for (condition, body) in elifs {
                        self.position.set(position);
                        self.expression(condition, variables, class)?;
                        self.body(body, variables, class, return_type, is_last)?;
                    }
                    self.position.set(position);
                    self.body(else_body, variables, class, return_type, is_last)?;
                    continue;
                }
                Statement::Loop { body } => {
                    self.body(body, variables, class, return_type, false)?;
                    "null_type".into()
                }
                Statement::Break | Statement::Continue => continue,
                Statement::PostfixIf {
                    statement,
                    condition,
                } => {
                    let position = self.position.get();
                    self.expression(condition, variables, class)?;
                    self.position.set(position);
                    self.body(
                        std::slice::from_mut(statement.as_mut()),
                        variables,
                        class,
                        return_type,
                        is_last,
                    )?;
                    if is_last {
                        self.position.set(position);
                        if let Some(expected) = return_type {
                            self.compatible(expected, "null_type")?;
                        }
                    }
                    continue;
                }
                Statement::Try {
                    body,
                    catches,
                    else_body,
                    finally_body,
                } => {
                    let position = self.position.get();
                    self.body(body, variables, class, return_type, false)?;
                    for clause in catches {
                        self.position.set(position);
                        self.validate_catch_selector(&clause.selector)?;
                        let selector_type = self.expression(&clause.selector, variables, class)?;
                        if selector_type != "any"
                            && selector_type != "type"
                            && selector_type != "class"
                            && !matches!(
                                selector_type.as_str(),
                                "array<class>" | "array<type>" | "array<any>"
                            )
                        {
                            return Err(self.error(format!(
                                "catch selector must be an exception type or array of types, got {selector_type}"
                            )));
                        }
                        if let Some(variable) = clause.variable {
                            variables.insert(
                                variable.id,
                                if self.catches_only_standard_exception(&clause.selector) {
                                    "std::exception".into()
                                } else {
                                    "any".into()
                                },
                            );
                        }
                        self.body(&mut clause.body, variables, class, return_type, false)?;
                        if let Some(variable) = clause.variable {
                            variables.remove(&variable.id);
                        }
                    }
                    self.position.set(position);
                    self.body(else_body, variables, class, return_type, false)?;
                    self.position.set(position);
                    self.body(finally_body, variables, class, return_type, false)?;
                    "any".into()
                }
                Statement::Raise(value) => {
                    let actual = self.expression(value, variables, class)?;
                    if actual != "any" && !self.is_subclass(&actual, "std::base_exception") {
                        return Err(
                            self.error(format!("raise requires an exception, got {actual}"))
                        );
                    }
                    continue;
                }
                Statement::Function { .. } | Statement::Class(_) | Statement::Mixin(_) => continue,
            };
            if is_last {
                if let Some(expected) = return_type {
                    self.compatible(expected, &result)?;
                } else if contains_map_literal_type(&result) {
                    return Err(self.error("map literals require an explicit map type annotation"));
                }
            }
        }
        Ok(())
    }
}

fn class_info(
    class: &Class,
    definitions: &HashMap<String, &Class>,
    mixins: &HashMap<String, &Mixin>,
    cache: &mut HashMap<String, ClassInfo>,
) -> ClassInfo {
    if let Some(info) = cache.get(&class.name) {
        return info.clone();
    }
    let mut info = class
        .parent
        .as_ref()
        .and_then(|parent| definitions.get(parent))
        .map(|parent| class_info(parent, definitions, mixins, cache))
        .unwrap_or_else(|| ClassInfo {
            parent: None,
            mixins: HashSet::new(),
            fields: HashMap::new(),
            methods: HashMap::new(),
            class_fields: HashMap::new(),
            hierarchy_fields: HashMap::new(),
            class_methods: HashMap::new(),
            hierarchy_methods: HashMap::new(),
        });
    info.parent = class.parent.clone();
    let mut parent = class.parent.as_deref();
    while let Some(name) = parent {
        if matches!(
            name,
            "std::exception"
                | "std::argument_error"
                | "std::arithmetic_error"
                | "std::index_error"
                | "std::io_error"
                | "std::key_error"
                | "std::parse_error"
                | "std::range_error"
                | "std::type_error"
                | "std::zero_division_error"
                | "std::overflow_error"
        ) {
            info.fields.insert("message".into(), "any".into());
            break;
        }
        parent = definitions
            .get(name)
            .and_then(|parent| parent.parent.as_deref())
            .or_else(|| builtin_exception_parent(name));
    }
    let mut seen = HashSet::new();
    info.mixins.extend(
        super::basic::included_mixins(mixins, &class.includes, &mut seen)
            .into_iter()
            .map(|mixin| mixin.name.clone()),
    );
    for field in &class.fields {
        let ty = field.annotation.clone().unwrap_or_else(|| {
            if field.mutable {
                "any".into()
            } else {
                field_literal_type(&field.default)
            }
        });
        info.fields.insert(field.name.clone(), ty);
    }
    for field in &class.class_fields {
        let ty = field.annotation.clone().unwrap_or_else(|| {
            if field.mutable {
                "any".into()
            } else {
                field_literal_type(&field.default)
            }
        });
        info.class_fields.insert(field.name.clone(), ty);
    }
    for field in &class.hierarchy_fields {
        let ty = field.annotation.clone().unwrap_or_else(|| {
            if field.mutable {
                "any".into()
            } else {
                field_literal_type(&field.default)
            }
        });
        info.hierarchy_fields.insert(field.name.clone(), ty);
    }
    let mut seen = HashSet::new();
    for mixin in super::basic::included_mixins(mixins, &class.includes, &mut seen)
        .into_iter()
        .rev()
    {
        for method in &mixin.methods {
            if let Statement::Function { name, .. } = method {
                info.methods.insert(name.clone(), signature(method));
            }
        }
    }
    let mut seen = HashSet::new();
    for mixin in super::basic::included_mixins(mixins, &class.class_includes, &mut seen)
        .into_iter()
        .rev()
    {
        for method in &mixin.methods {
            if let Statement::Function { name, .. } = method {
                info.class_methods.insert(name.clone(), signature(method));
            }
        }
    }
    for method in &class.methods {
        if let Statement::Function {
            name, method_kind, ..
        } = method
        {
            match method_kind {
                MethodKind::Instance => {
                    info.methods.insert(name.clone(), signature(method));
                }
                MethodKind::Class => {
                    info.class_methods.insert(name.clone(), signature(method));
                }
                MethodKind::Hierarchy => {
                    info.hierarchy_methods
                        .insert(name.clone(), signature(method));
                }
                MethodKind::Function | MethodKind::Mixin => {}
            }
        }
    }
    cache.insert(class.name.clone(), info.clone());
    info
}

fn check_function(
    checker: &Checker,
    statement: &mut Statement,
    class: Option<&str>,
) -> Result<(), Error> {
    checker.locate(statement);
    if let Statement::Function {
        name,
        parameters,
        parameter_types,
        parameter_specs,
        return_type,
        body,
        ..
    } = statement
    {
        let mut variables = HashMap::new();
        if matches!(name.as_str(), "$str" | "$repr") && *parameters != 0 {
            return Err(checker.error(format!(
                "special method '{}' takes no arguments",
                display_method_name(name)
            )));
        }
        for (index, ty) in parameter_types.iter().enumerate() {
            let ty = ty.as_deref().unwrap_or("any");
            checker.valid_type(ty)?;
            let spec = &parameter_specs[index];
            if let Some(default) = &spec.default {
                for id in super::basic::closure_bindings(&[Statement::Expression(default.clone())])
                {
                    variables.insert(id, "func".into());
                }
                let actual = checker.expression(default, &variables, class)?;
                checker.compatible(ty, &actual)?;
            }
            variables.insert(spec.id, ty.to_owned());
        }
        if let Some(ty) = return_type {
            checker.valid_type(ty)?;
            if matches!(name.as_str(), "$str" | "$repr") && ty != "string" && ty != "any" {
                return Err(checker.error(format!(
                    "special method '{}' must return string",
                    display_method_name(name)
                )));
            }
        }
        checker.body(body, &mut variables, class, return_type.as_deref(), true)?;
    }
    Ok(())
}

fn collect_positions(
    statements: &[Statement],
    positions: &mut impl Iterator<Item = (usize, usize)>,
    output: &mut HashMap<usize, (usize, usize)>,
) {
    // The parser records statements in preorder; their vectors stay fixed
    // while type checking, so their addresses identify them across passes.
    for statement in statements {
        output.insert(
            statement as *const Statement as usize,
            positions
                .next()
                .expect("each statement has a source position"),
        );
        match statement {
            Statement::Function {
                parameter_specs,
                body,
                ..
            } => {
                for spec in parameter_specs {
                    if let Some(default) = &spec.default {
                        collect_expression_positions(default, positions, output);
                    }
                }
                collect_positions(body, positions, output);
            }
            Statement::Class(class) => collect_positions(&class.methods, positions, output),
            Statement::Mixin(mixin) => collect_positions(&mixin.methods, positions, output),
            Statement::Assign { value, .. }
            | Statement::Print(value)
            | Statement::Discard(value)
            | Statement::Expression(value) => {
                collect_expression_positions(value, positions, output);
            }
            Statement::Return(Some(value)) => {
                collect_expression_positions(value, positions, output);
            }
            Statement::SetMember {
                receiver, value, ..
            } => {
                collect_expression_positions(receiver, positions, output);
                collect_expression_positions(value, positions, output);
            }
            Statement::SetIndex {
                receiver,
                index,
                value,
            } => {
                collect_expression_positions(receiver, positions, output);
                collect_expression_positions(index, positions, output);
                collect_expression_positions(value, positions, output);
            }
            Statement::Conditional {
                condition,
                then_body,
                elifs,
                else_body,
            } => {
                collect_expression_positions(condition, positions, output);
                collect_positions(then_body, positions, output);
                for (condition, body) in elifs {
                    collect_expression_positions(condition, positions, output);
                    collect_positions(body, positions, output);
                }
                collect_positions(else_body, positions, output);
            }
            Statement::Loop { body } => collect_positions(body, positions, output),
            Statement::PostfixIf {
                statement,
                condition,
            } => {
                collect_positions(std::slice::from_ref(statement.as_ref()), positions, output);
                collect_expression_positions(condition, positions, output);
            }
            Statement::Try {
                body,
                catches,
                else_body,
                finally_body,
            } => {
                collect_positions(body, positions, output);
                for clause in catches {
                    collect_expression_positions(&clause.selector, positions, output);
                    collect_positions(&clause.body, positions, output);
                }
                collect_positions(else_body, positions, output);
                collect_positions(finally_body, positions, output);
            }
            Statement::Raise(value) => {
                collect_expression_positions(value, positions, output);
            }
            Statement::Break | Statement::Continue => {}
            _ => {}
        }
    }
}

fn collect_expression_positions(
    expression: &Expression,
    positions: &mut impl Iterator<Item = (usize, usize)>,
    output: &mut HashMap<usize, (usize, usize)>,
) {
    let mut visit = |value: &Expression| collect_expression_positions(value, positions, output);
    match expression {
        Expression::Closure(closure) => {
            let closure = closure.borrow();
            for spec in &closure.parameter_specs {
                if let Some(default) = &spec.default {
                    collect_expression_positions(default, positions, output);
                }
            }
            collect_positions(&closure.body, positions, output);
        }
        Expression::Array(values)
        | Expression::Call(_, values)
        | Expression::SuperMethod(_, _, _, values)
        | Expression::ImplicitClassCall(_, values)
        | Expression::Construct(_, values)
        | Expression::ImplicitCall(_, values) => {
            for value in values {
                visit(value);
            }
        }
        Expression::Map(entries) => {
            for (key, value) in entries {
                visit(key);
                visit(value);
            }
        }
        Expression::Index(left, right) | Expression::Binary(_, left, right) => {
            visit(left);
            visit(right);
        }
        Expression::Concat(receiver, values)
        | Expression::Invoke(receiver, values)
        | Expression::Method(receiver, _, values) => {
            visit(receiver);
            for value in values {
                visit(value);
            }
        }
        Expression::BuiltinPrint(value)
        | Expression::BuiltinWrite(value)
        | Expression::Member(value, _, _)
        | Expression::Unary(_, value)
        | Expression::Cast(value, _)
        | Expression::Keyword(_, value) => visit(value),
        _ => {}
    }
}

pub(super) fn check(
    statements: &mut [Statement],
    positions: &[(usize, usize)],
) -> Result<(), Error> {
    let functions = statements
        .iter()
        .filter_map(|statement| match statement {
            Statement::Function { name, .. } => Some((name.clone(), signature(statement))),
            _ => None,
        })
        .collect();
    let mixin_definitions: HashMap<String, &Mixin> = statements
        .iter()
        .filter_map(|statement| match statement {
            Statement::Mixin(mixin) => Some((mixin.name.clone(), mixin)),
            _ => None,
        })
        .collect();
    let mixins = mixin_definitions.keys().cloned().collect();
    let class_definitions: HashMap<String, &Class> = statements
        .iter()
        .filter_map(|statement| match statement {
            Statement::Class(class) => Some((class.name.clone(), class)),
            _ => None,
        })
        .collect();
    let mut class_cache = HashMap::new();
    let classes = class_definitions
        .iter()
        .map(|(name, class)| {
            (
                name.clone(),
                class_info(
                    class,
                    &class_definitions,
                    &mixin_definitions,
                    &mut class_cache,
                ),
            )
        })
        .collect();
    let mut position_map = HashMap::new();
    let mut positions = positions.iter().copied();
    collect_positions(statements, &mut positions, &mut position_map);
    debug_assert!(positions.next().is_none());
    let checker = Checker {
        functions,
        classes,
        mixins,
        positions: position_map,
        position: Cell::new((1, 1)),
    };
    for statement in statements.iter_mut() {
        match statement {
            Statement::Function { .. } => check_function(&checker, statement, None)?,
            Statement::Class(class) => {
                for field in &class.fields {
                    checker.position.set(field.position);
                    if let Some(expected) = &field.annotation {
                        checker.valid_type(expected)?;
                        checker.compatible(expected, &field_literal_type(&field.default))?;
                    } else if contains_map_literal_type(&field_literal_type(&field.default)) {
                        return Err(
                            checker.error("map literals require an explicit map type annotation")
                        );
                    }
                }
                for field in class.class_fields.iter().chain(&class.hierarchy_fields) {
                    checker.position.set(field.position);
                    if let Some(expected) = &field.annotation {
                        checker.valid_type(expected)?;
                        checker.compatible(expected, &field_literal_type(&field.default))?;
                    } else if contains_map_literal_type(&field_literal_type(&field.default)) {
                        return Err(
                            checker.error("map literals require an explicit map type annotation")
                        );
                    }
                }
                for method in &mut class.methods {
                    check_function(&checker, method, Some(&class.name))?;
                }
            }
            Statement::Mixin(mixin) => {
                for field in &mixin.fields {
                    checker.position.set(field.position);
                    if let Some(expected) = &field.annotation {
                        checker.valid_type(expected)?;
                        checker.compatible(expected, &field_literal_type(&field.default))?;
                    } else if contains_map_literal_type(&field_literal_type(&field.default)) {
                        return Err(
                            checker.error("map literals require an explicit map type annotation")
                        );
                    }
                }
                for method in &mut mixin.methods {
                    check_function(&checker, method, None)?;
                }
            }
            _ => {}
        }
    }
    checker.body(statements, &mut HashMap::new(), None, None, false)
}
