use std::cell::Cell;
use std::collections::{HashMap, HashSet};

use super::basic::{display_method_name, Class, Error, Expression, MethodKind, Mixin, Statement};
use super::numeric;

#[derive(Clone)]
struct Signature {
    parameters: Vec<String>,
    result: String,
}

#[derive(Clone)]
struct ClassInfo {
    parent: Option<String>,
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
    positions: HashMap<usize, (usize, usize)>,
    position: Cell<(usize, usize)>,
}

fn signature(statement: &Statement) -> Signature {
    if let Statement::Function {
        name,
        parameter_types,
        return_type,
        ..
    } = statement
    {
        Signature {
            parameters: parameter_types
                .iter()
                .map(|ty| ty.as_deref().unwrap_or("any").to_owned())
                .collect(),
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
        Expression::Null | Expression::BuiltinPrint(_) => "null",
        _ => "any",
    }
}

fn field_literal_type(expression: &Expression) -> String {
    if let Expression::Array(values) = expression {
        let mut types = values.iter().map(field_literal_type);
        let first = types.next().unwrap_or_else(|| "any".into());
        let element = if types.all(|ty| ty == first) {
            first
        } else {
            "any".into()
        };
        format!("array<{element}>")
    } else {
        literal_type(expression).into()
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
        if matches!(
            name,
            "any"
                | "null"
                | "bool"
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
                | "class"
        ) || self.classes.contains_key(name)
        {
            Ok(())
        } else {
            Err(self.error(format!("unknown type '{name}'")))
        }
    }

    fn compatible(&self, expected: &str, actual: &str) -> Result<(), Error> {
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
            || self.is_subclass(actual, expected)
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
                .and_then(|info| info.parent.as_deref());
        }
        false
    }

    fn arguments(
        &self,
        arguments: &[Expression],
        signature: &Signature,
        variables: &HashMap<usize, String>,
        class: Option<&str>,
    ) -> Result<(), Error> {
        for (index, argument) in arguments.iter().enumerate() {
            let actual = self.expression(argument, variables, class)?;
            if let Some(expected) = signature.parameters.get(index) {
                self.compatible(expected, &actual)?;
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
            Expression::Index(receiver, index) => {
                let receiver = self.expression(receiver, variables, class)?;
                let index = self.expression(index, variables, class)?;
                if index != "any"
                    && !matches!(
                        index.as_str(),
                        "i8" | "i16" | "i32" | "i64" | "u8" | "u16" | "u32" | "u64"
                    )
                {
                    return Err(self.error(format!("array index must be an integer, got {index}")));
                }
                if receiver == "any" {
                    "any".into()
                } else if let Some(element) = receiver
                    .strip_prefix("array<")
                    .and_then(|s| s.strip_suffix('>'))
                {
                    element.to_owned()
                } else {
                    return Err(self.error(format!("cannot index {receiver}; expected array")));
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
                    if *op == numeric::Op::Power {
                        "f64".into()
                    } else {
                        "any".into()
                    }
                } else {
                    numeric::result_type(*op, &left, &right)
                        .map_err(|message| {
                            self.error(format!(
                                "operator '{}' with {left} and {right}: {message}",
                                op.symbol()
                            ))
                        })?
                        .into()
                }
            }
            Expression::Variable(variable) => variables
                .get(&variable.id)
                .cloned()
                .unwrap_or_else(|| "any".into()),
            Expression::SelfRef => class.unwrap_or("any").to_owned(),
            Expression::ClassSelfRef => "class".into(),
            Expression::ClassRef(_) => "class".into(),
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
                } else {
                    "any".into()
                }
            }
            Expression::ImplicitCall(name, arguments) => {
                let signature = class
                    .and_then(|name| self.classes.get(name))
                    .and_then(|info| info.methods.get(name))
                    .or_else(|| self.functions.get(name));
                if let Some(signature) = signature {
                    self.arguments(arguments, signature, variables, class)?;
                    signature.result.clone()
                } else {
                    "any".into()
                }
            }
            Expression::ImplicitClassCall(name, arguments) => {
                let signature = class
                    .and_then(|name| self.classes.get(name))
                    .and_then(|info| {
                        info.class_methods
                            .get(name)
                            .or_else(|| info.hierarchy_methods.get(name))
                    })
                    .or_else(|| self.functions.get(name));
                if let Some(signature) = signature {
                    self.arguments(arguments, signature, variables, class)?;
                    signature.result.clone()
                } else {
                    "any".into()
                }
            }
            Expression::SuperMethod(class, kind, name, arguments) => {
                if *kind == MethodKind::Mixin {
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
                    })
                    .cloned()
                    .unwrap_or_else(|| "any".into())
                } else {
                    let receiver = self.expression(receiver, variables, class)?;
                    self.classes
                        .get(&receiver)
                        .and_then(|info| info.fields.get(name))
                        .cloned()
                        .unwrap_or_else(|| "any".into())
                }
            }
            Expression::Method(receiver, name, arguments) => {
                let class_side = match receiver.as_ref() {
                    Expression::ClassRef(class) => Some(class.as_str()),
                    Expression::ClassSelfRef => class,
                    _ => None,
                };
                let signature = if let Some(class_side) = class_side {
                    self.classes.get(class_side).and_then(|info| {
                        info.class_methods
                            .get(name)
                            .or_else(|| info.hierarchy_methods.get(name))
                    })
                } else {
                    let receiver_type = self.expression(receiver, variables, class)?;
                    self.classes
                        .get(&receiver_type)
                        .and_then(|info| info.methods.get(name))
                };
                if let Some(signature) = signature {
                    self.arguments(arguments, signature, variables, class)?;
                    signature.result.clone()
                } else {
                    let receiver_type = if class_side.is_some() {
                        "class".to_owned()
                    } else {
                        self.expression(receiver, variables, class)?
                    };
                    for argument in arguments {
                        self.expression(argument, variables, class)?;
                    }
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
                    } else if receiver_type == "string" && name == "concat" {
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
            Expression::BuiltinPrint(value) => {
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
        if body.is_empty() && implicit_return {
            if let Some(expected) = return_type {
                self.compatible(expected, "null")?;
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
                    "null".into()
                }
                Statement::Expression(value) => self.expression(value, variables, class)?,
                Statement::Return(value) => {
                    let actual = if let Some(value) = value {
                        self.expression(value, variables, class)?
                    } else {
                        "null".into()
                    };
                    if let Some(expected) = return_type {
                        self.compatible(expected, &actual)?;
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
                Statement::Function { .. } | Statement::Class(_) | Statement::Mixin(_) => continue,
            };
            if is_last {
                if let Some(expected) = return_type {
                    self.compatible(expected, &result)?;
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
            fields: HashMap::new(),
            methods: HashMap::new(),
            class_fields: HashMap::new(),
            hierarchy_fields: HashMap::new(),
            class_methods: HashMap::new(),
            hierarchy_methods: HashMap::new(),
        });
    info.parent = class.parent.clone();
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
            variables.insert(index, ty.to_owned());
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
            Statement::Function { body, .. } => collect_positions(body, positions, output),
            Statement::Class(class) => collect_positions(&class.methods, positions, output),
            Statement::Mixin(mixin) => collect_positions(&mixin.methods, positions, output),
            Statement::Conditional {
                then_body,
                elifs,
                else_body,
                ..
            } => {
                collect_positions(then_body, positions, output);
                for (_, body) in elifs {
                    collect_positions(body, positions, output);
                }
                collect_positions(else_body, positions, output);
            }
            _ => {}
        }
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
                    }
                }
                for field in class.class_fields.iter().chain(&class.hierarchy_fields) {
                    checker.position.set(field.position);
                    if let Some(expected) = &field.annotation {
                        checker.valid_type(expected)?;
                        checker.compatible(expected, &field_literal_type(&field.default))?;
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
