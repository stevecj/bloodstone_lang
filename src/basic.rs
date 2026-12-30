use std::collections::{HashMap, HashSet};
use std::fmt;

use super::{arguments, numeric, typecheck};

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

/// Compile a Bloodstone source file into a Rust program.
///
/// The source is the executable's main module and must declare a
/// zero-argument `main` function returning `null`.
pub fn compile(source: &str) -> Result<String, Error> {
    let mut parser = Parser::new(source);
    let statements = parser.parse(true)?;
    let classes = class_map(&statements);
    let mixins = mixin_map(&statements);
    let mut output = String::new();
    if parser.uses_timestamp {
        output.push_str("// bloodstone: requires jiff 1.1.1\n");
    }
    if parser.uses_graphemes {
        output.push_str("// bloodstone: requires unicode-segmentation 1.12.0\n");
    }
    output.push_str("#[allow(dead_code)]\nmod arguments {\n");
    output.push_str(include_str!("arguments.rs"));
    output.push_str("\n}\n");
    output.push_str("mod numeric {\n");
    output.push_str(include_str!("numeric.rs"));
    output.push_str("\n}\n");
    let runtime = include_str!("runtime.rs")
        .replace(
            "#[cfg(bloodstone_timestamp)]",
            if parser.uses_timestamp {
                ""
            } else {
                "#[cfg(any())]"
            },
        )
        .replace(
            "#[cfg(bloodstone_graphemes)]",
            if parser.uses_graphemes {
                ""
            } else {
                "#[cfg(any())]"
            },
        );
    output.push_str(&runtime);
    output.push('\n');
    output.push_str("#[allow(dead_code)]\nfn _bloodstone_named_value(name: &str) -> BloodstoneValue {\n    match name {\n");
    for statement in &statements {
        match statement {
            Statement::Class(class) => output.push_str(&format!(
                "        {:?} => BloodstoneValue::ClassRef({:?}),\n",
                class.name, class.name
            )),
            Statement::Mixin(mixin) => output.push_str(&format!(
                "        {:?} => BloodstoneValue::Type({:?}.into()),\n",
                mixin.name, mixin.name
            )),
            _ => {}
        }
    }
    output.push_str("        _ => _bloodstone_function_value(name),\n    }\n}\n");
    output.push_str(
        r#"#[allow(dead_code)]
fn _bloodstone_implicit_type_value(context: std::rc::Rc<BloodstoneContext>, owner: &str, class_side: bool, mixin: bool, name: &str, builtin: bool) -> BloodstoneValue {
    let (owner, class_side): (&str, bool) = match context.scope {
        Some((scope, side)) if mixin => (scope, side),
        _ => (owner, class_side),
    };
    if _bloodstone_declared_member(owner, class_side, name) {
        _bloodstone_get_member(context.receiver.clone(), name)
    } else if builtin {
        BloodstoneValue::Type(name.to_owned())
    } else {
        _bloodstone_named_value(name)
    }
}
"#,
    );
    output.push_str(
        r#"fn _bloodstone_optional_exception_message(arguments: &[BloodstoneValue]) -> BloodstoneValue {
    arguments.iter().find_map(|argument| match argument {
        BloodstoneValue::Keyword("message", value) => Some((**value).clone()),
        BloodstoneValue::Keyword(..) => None,
        value => Some(value.clone()),
    }).unwrap_or(BloodstoneValue::Null)
}
fn _bloodstone_exception_message(arguments: &[BloodstoneValue]) -> BloodstoneValue {
    let message = _bloodstone_optional_exception_message(arguments);
    if arguments.len() != 1 {
        _bloodstone_arity("new", 1, arguments.len());
    }
    if let Some(BloodstoneValue::Keyword(name, _)) = arguments.first() {
        if *name != "message" {
            eprintln!("bloodstone: exception.new: unknown keyword '{name}'");
            std::process::exit(1);
        }
    }
    message
}
fn _bloodstone_new_exception(name: &str, arguments: Vec<BloodstoneValue>) -> BloodstoneValue {
    let mut fields = std::collections::HashMap::new();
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
        let message = _bloodstone_exception_message(&arguments);
        fields.insert("message", BloodstoneField {
            mutable: false,
            value: message,
            type_name: None,
        });
    } else {
        _bloodstone_arity("new", 0, arguments.len());
    }
    BloodstoneValue::Object(std::rc::Rc::new(std::cell::RefCell::new(BloodstoneObject {
        class: match name {
            "std::base_exception" => "std::base_exception",
            "std::exception" => "std::exception",
            "std::argument_error" => "std::argument_error",
            "std::arithmetic_error" => "std::arithmetic_error",
            "std::index_error" => "std::index_error",
            "std::io_error" => "std::io_error",
            "std::key_error" => "std::key_error",
            "std::parse_error" => "std::parse_error",
            "std::range_error" => "std::range_error",
            "std::type_error" => "std::type_error",
            "std::zero_division_error" => "std::zero_division_error",
            "std::overflow_error" => "std::overflow_error",
            "std::signal" => "std::signal",
            "std::exit" => "std::exit",
            _ => unreachable!("only built-in exception types use this constructor"),
        },
        fields,
    })))
}
fn _bloodstone_try_exception_message(value: BloodstoneValue) -> Option<String> {
    match value {
        value @ BloodstoneValue::Object(_) => {
            match _bloodstone_invoke(value, "$str", Vec::new()) {
                BloodstoneValue::String(text) => Some(text),
                _ => None,
            }
        }
        value => Some(value.text()),
    }
}
fn _bloodstone_exception_string(value: BloodstoneValue) -> String {
    let BloodstoneValue::Object(object) = value else {
        unreachable!("standard exceptions are objects")
    };
    let (class, message) = {
        let object = object.borrow();
        (
            object.class,
            object.fields.get("message").map(|field| field.value.clone())
                .unwrap_or(BloodstoneValue::Null),
        )
    };
    let converted = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        _bloodstone_try_exception_message(message)
    }));
    let message = match converted {
        Ok(Some(message)) => message,
        Ok(None) => "exception message object could not be converted".into(),
        Err(payload) if _bloodstone_take_raised(&*payload).is_some() => {
            "exception message object could not be converted".into()
        }
        Err(payload) => std::panic::resume_unwind(payload),
    };
    format!("{class}: {message}")
}
"#,
    );
    emit_dispatch(&mut output, &statements, &classes, &mixins);
    for statement in &statements {
        match statement {
            Statement::Function {
                name,
                body,
                parameter_types,
                parameter_specs,
                return_type,
                method_kind,
                ..
            } => {
                let function = format!("_bloodstone_function_{}", rust_identifier(name));
                emit_function(
                    &mut output,
                    &function,
                    parameter_specs,
                    parameter_types,
                    return_type.as_deref(),
                    body,
                    *method_kind,
                );
                emit_function_thunk(&mut output, &function, name, parameter_specs);
            }
            Statement::Class(class) => {
                for method in &class.methods {
                    if let Statement::Function {
                        name,
                        body,
                        parameter_types,
                        parameter_specs,
                        return_type,
                        method_kind,
                        ..
                    } = method
                    {
                        emit_function(
                            &mut output,
                            &method_rust_name(&class.name, *method_kind, name),
                            parameter_specs,
                            parameter_types,
                            return_type.as_deref(),
                            body,
                            *method_kind,
                        );
                        emit_function_thunk(
                            &mut output,
                            &method_rust_name(&class.name, *method_kind, name),
                            name,
                            parameter_specs,
                        );
                    }
                }
                emit_constructor(&mut output, class, &classes, &mixins);
            }
            Statement::Mixin(mixin) => {
                for method in &mixin.methods {
                    if let Statement::Function {
                        name,
                        body,
                        parameter_types,
                        parameter_specs,
                        return_type,
                        ..
                    } = method
                    {
                        emit_function(
                            &mut output,
                            &method_rust_name(&mixin.name, MethodKind::Mixin, name),
                            parameter_specs,
                            parameter_types,
                            return_type.as_deref(),
                            body,
                            MethodKind::Mixin,
                        );
                        emit_function_thunk(
                            &mut output,
                            &method_rust_name(&mixin.name, MethodKind::Mixin, name),
                            name,
                            parameter_specs,
                        );
                    }
                }
            }
            _ => {}
        }
    }
    output.push_str("fn main() {\n    let _bloodstone_panic_hook = std::panic::take_hook();\n    std::panic::set_hook(Box::new(move |info| {\n        if !info.payload().is::<BloodstonePanic>() {\n            _bloodstone_panic_hook(info);\n        }\n    }));\n");
    if statements
        .iter()
        .any(|statement| matches!(statement, Statement::Class(_)))
    {
        output.push_str("    _bloodstone_init_class_fields();\n");
    }
    output.push_str(
        r#"    let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        _bloodstone_function_main(_bloodstone_empty_context())
    }));
    if let Err(payload) = outcome {
        if let Some(exception) = _bloodstone_take_raised(&*payload) {
            eprintln!("bloodstone: uncaught exception: {}", exception.text());
            std::process::exit(1);
        }
        if _bloodstone_take_returned(&*payload).is_some() {
            eprintln!("bloodstone: uncaught return");
            std::process::exit(1);
        }
        std::panic::resume_unwind(payload);
    }
"#,
    );
    output.push_str("}\n");
    Ok(output)
}

fn rust_identifier(name: &str) -> String {
    let mut result = String::new();
    for character in name.chars() {
        match character {
            '_' => result.push_str("__"),
            '?' => result.push_str("_q"),
            '!' => result.push_str("_b"),
            _ => result.push(character),
        }
    }
    result
}

fn method_rust_name(class: &str, kind: MethodKind, method: &str) -> String {
    let method = match method.strip_prefix('$') {
        Some(method) => format!("special_{}", rust_identifier(method)),
        None => format!("ordinary_{}", rust_identifier(method)),
    };
    format!(
        "_bloodstone_method_{}_{}_{}_{method}",
        class.len(),
        rust_identifier(class),
        match kind {
            MethodKind::Function => "function",
            MethodKind::Instance => "instance",
            MethodKind::Class => "class",
            MethodKind::Hierarchy => "hierarchy",
            MethodKind::Mixin => "mixin",
        }
    )
}

fn context_kind(kind: MethodKind) -> &'static str {
    match kind {
        MethodKind::Function => "function",
        MethodKind::Instance => "instance",
        MethodKind::Class => "class",
        MethodKind::Hierarchy => "hierarchy",
        MethodKind::Mixin => "mixin",
    }
}

fn accepts_arity(required: usize, variadic: bool, actual: usize) -> bool {
    actual == required || (variadic && actual > required)
}

pub(crate) fn argument_names(arguments: &[Expression]) -> Vec<Option<String>> {
    arguments
        .iter()
        .filter(|argument| !matches!(argument, Expression::Keyword(name, _) if name == "$context"))
        .map(|argument| match argument {
            Expression::Keyword(name, _) => Some(name.clone()),
            _ => None,
        })
        .collect()
}

fn validate_arguments(specs: &[ParameterSpec], names: &[Option<String>]) -> Result<(), String> {
    let parameters: Vec<_> = specs
        .iter()
        .map(|spec| arguments::Parameter {
            name: &spec.name,
            keyword_only: spec.keyword_only,
            has_default: spec.default.is_some(),
            variadic: spec.variadic,
            callback: spec.callback,
        })
        .collect();
    arguments::bind(&parameters, names.iter().map(|name| (name.as_deref(), ()))).map(|_| ())
}

pub(crate) fn check_call(
    specs: &[ParameterSpec],
    names: &[Option<String>],
    subject: &str,
    argument_kind: &str,
) -> Result<(), String> {
    if specs
        .iter()
        .all(|spec| spec.default.is_none() && !spec.keyword_only)
        && names.iter().all(Option::is_none)
    {
        let variadic = specs.iter().any(|spec| spec.variadic);
        let expected = specs.len() - usize::from(variadic);
        if !accepts_arity(expected, variadic, names.len()) {
            return Err(format!(
                "{subject} expects {}{expected} {argument_kind}argument(s), got {}",
                if variadic { "at least " } else { "" },
                names.len()
            ));
        }
    }
    validate_arguments(specs, names).map_err(|error| format!("{subject}: {error}"))
}

pub(crate) fn print_parameter(name: &str) -> ParameterSpec {
    ParameterSpec {
        name: if name == "println" { "lines" } else { "values" }.into(),
        default: None,
        keyword_only: false,
        variadic: true,
        mutable: false,
        callback: false,
        id: 0,
    }
}

pub(crate) fn file_open_parameters() -> Vec<ParameterSpec> {
    vec![
        ParameterSpec {
            name: "path".into(),
            default: None,
            keyword_only: false,
            variadic: false,
            mutable: false,
            callback: false,
            id: 0,
        },
        ParameterSpec {
            name: "io_mode".into(),
            default: None,
            keyword_only: false,
            variadic: false,
            mutable: false,
            callback: false,
            id: 1,
        },
        ParameterSpec {
            name: "fn".into(),
            default: Some(Expression::Null),
            keyword_only: false,
            variadic: false,
            mutable: false,
            callback: true,
            id: 2,
        },
    ]
}

fn emit_argument_setup(output: &mut String, specs: &[ParameterSpec]) {
    if specs
        .iter()
        .all(|spec| spec.default.is_none() && !spec.keyword_only)
    {
        let variadic = specs.iter().any(|spec| spec.variadic);
        let required = specs.len() - usize::from(variadic);
        let arity = if variadic {
            "_bloodstone_min_arity"
        } else {
            "_bloodstone_arity"
        };
        output.push_str(&format!(
            "            if !arguments.iter().any(|value| matches!(value, BloodstoneValue::Keyword(..))) {{ {arity}(name, {required}, arguments.len()); }}\n"
        ));
    }
    let specs_rust = specs
        .iter()
        .map(|spec| format!(
            "arguments::Parameter {{ name: {:?}, keyword_only: {}, has_default: {}, variadic: {}, callback: {} }}",
            spec.name, spec.keyword_only, spec.default.is_some(), spec.variadic, spec.callback
        ))
        .collect::<Vec<_>>()
        .join(", ");
    let mutable = if specs.is_empty() { "" } else { "mut " };
    output.push_str(&format!(
        "            let {mutable}_bloodstone_bound = arguments::bind(&[{specs_rust}], arguments.into_iter().map(|value| match value {{ BloodstoneValue::Keyword(name, value) => (Some(name), *value), value => (None, value) }})).unwrap_or_else(|error| {{ eprintln!(\"bloodstone: {{name}}: {{error}}\"); std::process::exit(1) }});\n"
    ));
}

fn emit_call_arguments(output: &mut String, specs: &[ParameterSpec], receiver: bool) {
    for (index, spec) in specs.iter().enumerate() {
        if receiver || index > 0 {
            output.push_str(", ");
        }
        if spec.variadic {
            output.push_str(&format!(
                "Some(_bloodstone_variadic_argument(_bloodstone_bound.values[{index}].take(), std::mem::take(&mut _bloodstone_bound.rest)))"
            ));
        } else {
            output.push_str(&format!("_bloodstone_bound.values[{index}].take()"));
        }
    }
}

fn emit_function(
    output: &mut String,
    name: &str,
    parameter_specs: &[ParameterSpec],
    parameter_types: &[Option<String>],
    return_type: Option<&str>,
    body: &[Statement],
    _method_kind: MethodKind,
) {
    output.push_str(&format!(
        "#[allow(dead_code, non_snake_case, unreachable_code)]\nfn {name}("
    ));
    output.push_str("_bloodstone_context: std::rc::Rc<BloodstoneContext>");
    for (index, _) in parameter_types.iter().enumerate() {
        output.push_str(&format!(
            ", _bloodstone_arg_{index}: Option<BloodstoneValue>"
        ));
    }
    output.push_str(") -> BloodstoneValue {\n");
    output.push_str("    let _bloodstone_self = _bloodstone_context.receiver.clone();\n");
    output.push_str("    let _bloodstone_class_self = _bloodstone_self.clone();\n");
    emit_default_closure_bindings(output, parameter_specs);
    for (index, (annotation, spec)) in parameter_types.iter().zip(parameter_specs).enumerate() {
        let id = spec.id;
        let value = if let Some(default) = &spec.default {
            format!(
                "_bloodstone_arg_{index}.unwrap_or_else(|| {})",
                default.bloodstone_rust()
            )
        } else {
            format!("_bloodstone_arg_{index}.expect(\"argument bound\")")
        };
        output.push_str(&format!("    let _bloodstone_{id} = {value};\n"));
        if let Some(annotation) = annotation.as_deref().filter(|ty| *ty != "any") {
            output.push_str(&format!(
                "    let _bloodstone_{id} = _bloodstone_check_type(_bloodstone_{id}, {annotation:?});\n"
            ));
        }
        if spec.mutable {
            output.push_str(&format!(
                "    let _bloodstone_{id} = std::rc::Rc::new(std::cell::RefCell::new(_bloodstone_{id}));\n"
            ));
        }
    }
    emit_closure_bindings(output, body);
    if return_type.is_some_and(|ty| ty != "any") {
        output.push_str("    let _bloodstone_result = (|| -> BloodstoneValue {\n");
    }
    for (index, statement) in body.iter().enumerate() {
        emit_statement(output, statement, index + 1 == body.len(), false, false);
    }
    if body.is_empty() {
        output.push_str("    BloodstoneValue::Null\n");
    }
    if let Some(annotation) = return_type.filter(|ty| *ty != "any") {
        output.push_str(&format!(
            "    }})();\n    _bloodstone_check_type(_bloodstone_result, {annotation:?})\n"
        ));
    }
    output.push_str("}\n");
}

fn emit_function_thunk(output: &mut String, function: &str, name: &str, specs: &[ParameterSpec]) {
    output.push_str(&format!(
        "#[allow(dead_code, unused_variables, non_snake_case)]\nfn {function}_thunk(_bloodstone_context: std::rc::Rc<BloodstoneContext>, arguments: Vec<BloodstoneValue>) -> BloodstoneValue {{\n    let name = {name:?};\n"
    ));
    emit_argument_setup(output, specs);
    output.push_str(&format!("    {function}(_bloodstone_context"));
    emit_call_arguments(output, specs, true);
    output.push_str(")\n}\n");
}

fn emit_closure(closure: &Closure) -> String {
    let mut output = String::from("{\n");
    let context = if closure.captures_context {
        "_bloodstone_context.clone()"
    } else {
        "_bloodstone_empty_context()"
    };
    output.push_str(&format!("let _bloodstone_closure_context = {context};\n"));
    if let Some(binding) = closure.binding {
        output.push_str(&format!(
            "let _bloodstone_definition_cell = _bloodstone_{binding}.clone();\n"
        ));
    }
    for variable in &closure.captures {
        output.push_str(&format!(
            "let _bloodstone_{0} = _bloodstone_{0}.clone();\n",
            variable.id
        ));
    }
    output.push_str("let _bloodstone_closure = move |_bloodstone_context: std::rc::Rc<BloodstoneContext>, arguments: Vec<BloodstoneValue>| -> BloodstoneValue {\n");
    output.push_str(&format!("let name = {:?};\n", closure.name));
    emit_argument_setup(&mut output, &closure.parameter_specs);
    output.push_str("let _bloodstone_self = _bloodstone_context.receiver.clone();\nlet _bloodstone_class_self = _bloodstone_self.clone();\n");
    emit_default_closure_bindings(&mut output, &closure.parameter_specs);
    for (index, ((id, spec), annotation)) in closure
        .parameter_ids
        .iter()
        .zip(&closure.parameter_specs)
        .zip(&closure.parameter_types)
        .enumerate()
    {
        let value = if spec.variadic {
            format!("_bloodstone_variadic_argument(_bloodstone_bound.values[{index}].take(), std::mem::take(&mut _bloodstone_bound.rest))")
        } else if let Some(default) = &spec.default {
            format!(
                "_bloodstone_bound.values[{index}].take().unwrap_or_else(|| {})",
                default.bloodstone_rust()
            )
        } else {
            format!("_bloodstone_bound.values[{index}].take().expect(\"argument bound\")")
        };
        let value = if let Some(annotation) = annotation.as_deref().filter(|ty| *ty != "any") {
            format!("_bloodstone_check_type({value}, {annotation:?})")
        } else {
            value
        };
        let value = if spec.mutable {
            format!("std::rc::Rc::new(std::cell::RefCell::new({value}))")
        } else {
            value
        };
        output.push_str(&format!("let _bloodstone_{id} = {value};\n"));
    }
    emit_closure_bindings(&mut output, &closure.body);
    if closure.return_type.as_deref().is_some_and(|ty| ty != "any") {
        output.push_str("let _bloodstone_result = (|| -> BloodstoneValue {\n");
    }
    for (index, statement) in closure.body.iter().enumerate() {
        emit_statement(
            &mut output,
            statement,
            index + 1 == closure.body.len(),
            false,
            false,
        );
    }
    if closure.body.is_empty() {
        output.push_str("BloodstoneValue::Null\n");
    }
    if let Some(annotation) = closure.return_type.as_deref().filter(|ty| *ty != "any") {
        output.push_str(&format!(
            "}})();\n_bloodstone_check_type(_bloodstone_result, {annotation:?})\n"
        ));
    }
    output.push_str("};\nlet _bloodstone_function = BloodstoneValue::Function(std::rc::Rc::new(BloodstoneFunction { target: BloodstoneFunctionTarget::Closure(std::rc::Rc::new(_bloodstone_closure)), context: _bloodstone_closure_context }));\n");
    if closure.binding.is_some() {
        output.push_str(
            "*_bloodstone_definition_cell.borrow_mut() = _bloodstone_function.clone();\n",
        );
    }
    output.push_str("_bloodstone_function\n}");
    output
}

fn emit_closure_bindings(output: &mut String, body: &[Statement]) {
    for id in closure_bindings(body) {
        output.push_str(&format!("let _bloodstone_{id} = std::rc::Rc::new(std::cell::RefCell::new(BloodstoneValue::Null));\n"));
    }
}

fn emit_default_closure_bindings(output: &mut String, specs: &[ParameterSpec]) {
    for spec in specs {
        if let Some(default) = &spec.default {
            emit_closure_bindings(output, &[Statement::Expression(default.clone())]);
        }
    }
}

pub(super) fn closure_bindings(body: &[Statement]) -> Vec<usize> {
    fn expression(value: &Expression, bindings: &mut Vec<usize>) {
        match value {
            Expression::Closure(closure) => {
                if let Some(id) = closure.borrow().binding {
                    bindings.push(id);
                }
            }
            Expression::Array(values)
            | Expression::ParameterizedType(_, values)
            | Expression::Call(_, values)
            | Expression::SuperMethod(_, _, _, values)
            | Expression::ImplicitClassCall(_, values)
            | Expression::Construct(_, values)
            | Expression::ImplicitCall(_, values) => {
                for value in values {
                    expression(value, bindings);
                }
            }
            Expression::Map(entries) => {
                for (key, value) in entries {
                    expression(key, bindings);
                    expression(value, bindings);
                }
            }
            Expression::Index(left, right) | Expression::Binary(_, left, right) => {
                expression(left, bindings);
                expression(right, bindings);
            }
            Expression::Concat(receiver, values)
            | Expression::Invoke(receiver, values)
            | Expression::Method(receiver, _, values) => {
                expression(receiver, bindings);
                for value in values {
                    expression(value, bindings);
                }
            }
            Expression::BuiltinPrint(value)
            | Expression::BuiltinWrite(value)
            | Expression::Member(value, _, _)
            | Expression::Unary(_, value)
            | Expression::Cast(value, _)
            | Expression::Keyword(_, value) => expression(value, bindings),
            _ => {}
        }
    }
    fn statements(body: &[Statement], bindings: &mut Vec<usize>) {
        for statement in body {
            match statement {
                Statement::Assign { value, .. }
                | Statement::Print(value)
                | Statement::Discard(value)
                | Statement::Expression(value) => expression(value, bindings),
                Statement::Return(Some(value)) => expression(value, bindings),
                Statement::SetMember {
                    receiver, value, ..
                } => {
                    expression(receiver, bindings);
                    expression(value, bindings);
                }
                Statement::SetIndex {
                    receiver,
                    index,
                    value,
                } => {
                    expression(receiver, bindings);
                    expression(index, bindings);
                    expression(value, bindings);
                }
                Statement::Conditional {
                    condition,
                    then_body,
                    elifs,
                    else_body,
                } => {
                    expression(condition, bindings);
                    statements(then_body, bindings);
                    for (condition, body) in elifs {
                        expression(condition, bindings);
                        statements(body, bindings);
                    }
                    statements(else_body, bindings);
                }
                Statement::Try {
                    body,
                    catches,
                    else_body,
                    finally_body,
                } => {
                    statements(body, bindings);
                    for clause in catches {
                        expression(&clause.selector, bindings);
                        statements(&clause.body, bindings);
                    }
                    statements(else_body, bindings);
                    statements(finally_body, bindings);
                }
                Statement::Raise(value) => expression(value, bindings),
                Statement::PostfixIf {
                    statement,
                    condition,
                } => {
                    expression(condition, bindings);
                    statements(std::slice::from_ref(statement.as_ref()), bindings);
                }
                Statement::Loop { body } => statements(body, bindings),
                _ => {}
            }
        }
    }
    let mut bindings = Vec::new();
    statements(body, &mut bindings);
    bindings
}

fn class_map(statements: &[Statement]) -> HashMap<String, &Class> {
    statements
        .iter()
        .filter_map(|statement| match statement {
            Statement::Class(class) => Some((class.name.clone(), class)),
            _ => None,
        })
        .collect()
}

fn mixin_map(statements: &[Statement]) -> HashMap<String, &Mixin> {
    statements
        .iter()
        .filter_map(|statement| match statement {
            Statement::Mixin(mixin) => Some((mixin.name.clone(), mixin)),
            _ => None,
        })
        .collect()
}

fn is_builtin_type(name: &str) -> bool {
    matches!(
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
            | "exception"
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
    )
}

fn canonical_builtin_type(name: &str) -> &str {
    match name {
        "exception" => "std::exception",
        _ => name,
    }
}

fn is_builtin_collection_type(name: &str) -> bool {
    matches!(name, "array" | "map_fixed" | "map_fixed_mut" | "map_mut")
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

fn exception_base<'a>(classes: &HashMap<String, &'a Class>, name: &'a str) -> Option<&'a str> {
    let mut current = name;
    loop {
        if is_builtin_exception_type(current) {
            return Some(current);
        }
        current = classes.get(current)?.parent.as_deref()?;
    }
}

fn inherits_standard_exception(classes: &HashMap<String, &Class>, name: &str) -> bool {
    matches!(
        exception_base(classes, name),
        Some(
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
        )
    )
}

fn class_chain<'a>(classes: &'a HashMap<String, &'a Class>, name: &str) -> Vec<&'a Class> {
    let mut chain = Vec::new();
    let mut current = Some(name);
    while let Some(name) = current {
        let Some(class) = classes.get(name) else {
            break;
        };
        chain.push(*class);
        current = class.parent.as_deref();
    }
    chain
}

#[derive(Clone, Copy)]
struct MethodEntry<'a> {
    owner: &'a str,
    method: &'a Statement,
    kind: MethodKind,
}

fn append_mixin_chain<'a>(
    mixins: &'a HashMap<String, &'a Mixin>,
    name: &str,
    seen: &mut HashSet<String>,
    output: &mut Vec<&'a Mixin>,
) {
    if !seen.insert(name.to_owned()) {
        return;
    }
    let Some(mixin) = mixins.get(name) else {
        return;
    };
    output.push(mixin);
    for include in mixin.includes.iter().rev() {
        append_mixin_chain(mixins, &include.name, seen, output);
    }
}

pub(crate) fn included_mixins<'a>(
    mixins: &'a HashMap<String, &'a Mixin>,
    includes: &[MixinInclude],
    seen: &mut HashSet<String>,
) -> Vec<&'a Mixin> {
    let mut output = Vec::new();
    for include in includes.iter().rev() {
        append_mixin_chain(mixins, &include.name, seen, &mut output);
    }
    output
}

fn instance_method_chain<'a>(
    classes: &'a HashMap<String, &'a Class>,
    mixins: &'a HashMap<String, &'a Mixin>,
    class: &str,
) -> Vec<MethodEntry<'a>> {
    let mut output = Vec::new();
    let mut seen_mixins = HashSet::new();
    for owner in class_chain(classes, class) {
        output.extend(owner.methods.iter().filter_map(|method| {
            matches!(
                method,
                Statement::Function {
                    method_kind: MethodKind::Instance,
                    ..
                }
            )
            .then_some(MethodEntry {
                owner: &owner.name,
                method,
                kind: MethodKind::Instance,
            })
        }));
        for mixin in included_mixins(mixins, &owner.includes, &mut seen_mixins) {
            output.extend(mixin.methods.iter().map(|method| MethodEntry {
                owner: &mixin.name,
                method,
                kind: MethodKind::Mixin,
            }));
        }
    }
    output
}

fn class_side_method_chain<'a>(
    classes: &'a HashMap<String, &'a Class>,
    mixins: &'a HashMap<String, &'a Mixin>,
    class: &str,
) -> Vec<MethodEntry<'a>> {
    let mut output = Vec::new();
    let mut seen_mixins = HashSet::new();
    let chain = class_chain(classes, class);
    for owner in &chain {
        output.extend(owner.methods.iter().filter_map(|method| {
            matches!(
                method,
                Statement::Function {
                    method_kind: MethodKind::Class,
                    ..
                }
            )
            .then_some(MethodEntry {
                owner: &owner.name,
                method,
                kind: MethodKind::Class,
            })
        }));
        for mixin in included_mixins(mixins, &owner.class_includes, &mut seen_mixins) {
            output.extend(mixin.methods.iter().map(|method| MethodEntry {
                owner: &mixin.name,
                method,
                kind: MethodKind::Mixin,
            }));
        }
    }
    for owner in chain {
        output.extend(owner.methods.iter().filter_map(|method| {
            matches!(
                method,
                Statement::Function {
                    method_kind: MethodKind::Hierarchy,
                    ..
                }
            )
            .then_some(MethodEntry {
                owner: &owner.name,
                method,
                kind: MethodKind::Hierarchy,
            })
        }));
    }
    output
}

fn find_class_method<'a>(
    classes: &'a HashMap<String, &'a Class>,
    mixins: &'a HashMap<String, &'a Mixin>,
    class: &str,
    name: &str,
) -> Option<MethodEntry<'a>> {
    instance_method_chain(classes, mixins, class)
        .into_iter()
        .find(|entry| method_name(entry.method) == Some(name))
}

fn find_class_side_method<'a>(
    classes: &'a HashMap<String, &'a Class>,
    mixins: &'a HashMap<String, &'a Mixin>,
    class: &str,
    name: &str,
) -> Option<MethodEntry<'a>> {
    class_side_method_chain(classes, mixins, class)
        .into_iter()
        .find(|entry| method_name(entry.method) == Some(name))
}

fn method_name(method: &Statement) -> Option<&str> {
    match method {
        Statement::Function { name, .. } => Some(name),
        _ => None,
    }
}

pub(crate) fn display_method_name(name: &str) -> String {
    name.strip_prefix('$')
        .map(|method| format!("$.{method}"))
        .unwrap_or_else(|| name.to_owned())
}

fn find_class_field<'a>(
    classes: &'a HashMap<String, &'a Class>,
    class: &str,
    name: &str,
) -> Option<(&'a Class, &'a Member)> {
    class_chain(classes, class).into_iter().find_map(|owner| {
        owner
            .fields
            .iter()
            .find(|field| field.name == name)
            .map(|field| (owner, field))
    })
}

fn find_class_member<'a>(
    classes: &'a HashMap<String, &'a Class>,
    class: &str,
    name: &str,
) -> Option<(&'a Class, &'a Member)> {
    class_chain(classes, class).into_iter().find_map(|owner| {
        owner
            .class_fields
            .iter()
            .find(|field| field.name == name)
            .map(|field| (owner, field))
    })
}

fn find_hierarchy_member<'a>(
    classes: &'a HashMap<String, &'a Class>,
    class: &str,
    name: &str,
) -> Option<(&'a Class, &'a Member)> {
    class_chain(classes, class).into_iter().find_map(|owner| {
        owner
            .hierarchy_fields
            .iter()
            .find(|field| field.name == name)
            .map(|field| (owner, field))
    })
}

#[derive(Clone, Default)]
struct ResolvedFields {
    names: HashSet<String>,
    included_mixins: HashSet<String>,
    local_fields: Vec<Member>,
}

fn resolve_class_fields(
    class_name: &str,
    classes: &HashMap<String, &Class>,
    mixins: &HashMap<String, &Mixin>,
    class_side: bool,
    cache: &mut HashMap<(String, bool), ResolvedFields>,
) -> Result<ResolvedFields, Error> {
    let key = (class_name.to_owned(), class_side);
    if let Some(fields) = cache.get(&key) {
        return Ok(fields.clone());
    }
    let class = classes
        .get(class_name)
        .expect("class definitions are known");
    let mut fields = if let Some(parent) = class
        .parent
        .as_ref()
        .filter(|parent| classes.contains_key(parent.as_str()))
    {
        resolve_class_fields(parent, classes, mixins, class_side, cache)?
    } else {
        ResolvedFields::default()
    };
    let declared_fields = if class_side {
        &class.class_fields
    } else {
        &class.fields
    };
    fields
        .names
        .extend(declared_fields.iter().map(|field| field.name.clone()));
    let includes = if class_side {
        &class.class_includes
    } else {
        &class.includes
    };
    for mixin in included_mixins(mixins, includes, &mut fields.included_mixins) {
        for field in &mixin.fields {
            if !fields.names.insert(field.name.clone()) {
                return Err(Error {
                    line: field.position.0,
                    column: field.position.1,
                    message: format!(
                        "mixin member '{}' conflicts with a member of class '{class_name}'",
                        field.name
                    ),
                });
            }
            fields.local_fields.push(field.clone());
        }
    }
    cache.insert(key, fields.clone());
    Ok(fields)
}

fn validate_mixin_includes(
    classes: &HashMap<String, &Class>,
    mixins: &HashMap<String, &Mixin>,
) -> Result<(), Error> {
    for class in classes.values() {
        for include in class.includes.iter().chain(&class.class_includes) {
            if !mixins.contains_key(&include.name) {
                return Err(Error {
                    line: include.position.0,
                    column: include.position.1,
                    message: format!("undefined mixin '{}'", include.name),
                });
            }
        }
    }
    for mixin in mixins.values() {
        for include in &mixin.includes {
            if !mixins.contains_key(&include.name) {
                return Err(Error {
                    line: include.position.0,
                    column: include.position.1,
                    message: format!("undefined mixin '{}'", include.name),
                });
            }
        }
    }

    fn visit(
        name: &str,
        mixins: &HashMap<String, &Mixin>,
        visiting: &mut Vec<String>,
        visited: &mut HashSet<String>,
    ) -> Result<(), Error> {
        if visited.contains(name) {
            return Ok(());
        }
        visiting.push(name.to_owned());
        let mixin = mixins.get(name).expect("mixin includes are validated");
        for include in &mixin.includes {
            if visiting.contains(&include.name) {
                return Err(Error {
                    line: include.position.0,
                    column: include.position.1,
                    message: format!("mixin inclusion cycle involving '{}'", include.name),
                });
            }
            visit(&include.name, mixins, visiting, visited)?;
        }
        visiting.pop();
        visited.insert(name.to_owned());
        Ok(())
    }

    let mut visiting = Vec::new();
    let mut visited = HashSet::new();
    for name in mixins.keys() {
        visit(name, mixins, &mut visiting, &mut visited)?;
    }
    Ok(())
}

fn emit_constructor(
    output: &mut String,
    class: &Class,
    classes: &HashMap<String, &Class>,
    mixins: &HashMap<String, &Mixin>,
) {
    output.push_str(&format!("#[allow(dead_code, non_snake_case)]\nfn _bloodstone_construct_{}(arguments: Vec<BloodstoneValue>) -> BloodstoneValue {{\n", rust_identifier(&class.name)));
    let chain = class_chain(classes, &class.name);
    let inherits_standard = inherits_standard_exception(classes, &class.name);
    let has_initializer = find_class_method(classes, mixins, &class.name, "init").is_some();
    let fields = chain.iter().rev().flat_map(|owner| &owner.fields);
    if chain.iter().all(|owner| owner.fields.is_empty()) && !inherits_standard {
        output.push_str("    let fields = std::collections::HashMap::new();\n");
    } else {
        output.push_str("    let mut fields = std::collections::HashMap::new();\n");
    }
    for member in fields {
        let value = format!("BloodstoneValue::from({})", member.default.rust());
        let value = match member.annotation.as_deref().filter(|ty| *ty != "any") {
            Some(annotation) => {
                format!("_bloodstone_check_type({value}, {annotation:?})")
            }
            None => value,
        };
        output.push_str(&format!(
            "    fields.insert({:?}, BloodstoneField {{ mutable: {mutable}, value: {value}, type_name: {:?} }});\n",
            member.name,
            member.annotation.as_deref().filter(|ty| *ty != "any"),
            mutable = member.mutable,
        ));
    }
    if inherits_standard {
        let message = if has_initializer {
            "_bloodstone_optional_exception_message(&arguments)"
        } else {
            "_bloodstone_exception_message(&arguments)"
        };
        output.push_str(&format!(
            "    fields.insert(\"message\", BloodstoneField {{ mutable: false, value: {message}, type_name: None }});\n"
        ));
    }
    output.push_str(&format!("    let instance = BloodstoneValue::Object(std::rc::Rc::new(std::cell::RefCell::new(BloodstoneObject {{ class: {:?}, fields }})));\n", class.name));
    if has_initializer {
        output.push_str("    let _ = _bloodstone_invoke(instance.clone(), \"init\", arguments);\n");
    } else if !inherits_standard {
        output.push_str("    _bloodstone_arity(\"new\", 0, arguments.len());\n");
    }
    output.push_str("    instance\n}\n");
}

fn emit_member_lookup(
    output: &mut String,
    statements: &[Statement],
    classes: &HashMap<String, &Class>,
    mixins: &HashMap<String, &Mixin>,
) {
    output.push_str(
        r#"
#[allow(dead_code)]
fn _bloodstone_get_member(receiver: BloodstoneValue, name: &str) -> BloodstoneValue {
    if let BloodstoneValue::Super(context) = &receiver {
        return _bloodstone_context_super_member(context.clone(), name);
    }
    if let BloodstoneValue::Object(object) = &receiver {
        let object = object.borrow();
        if let Some(field) = object.fields.get(name) {
            return field.value.clone();
        }
        let class = object.class;
        drop(object);
        match (class, name) {
"#,
    );
    for class_name in statements.iter().filter_map(|statement| match statement {
        Statement::Class(class) => Some(class.name.as_str()),
        _ => None,
    }) {
        let mut names = HashSet::new();
        for entry in instance_method_chain(classes, mixins, class_name) {
            if let Some(name) = method_name(entry.method) {
                if names.insert(name) {
                    output.push_str(&format!(
                        "            ({class_name:?}, {name:?}) => return BloodstoneValue::Function(std::rc::Rc::new(BloodstoneFunction {{ target: BloodstoneFunctionTarget::Native({}_thunk), context: _bloodstone_context(receiver, {:?}, {:?}) }})),\n",
                        method_rust_name(entry.owner, entry.kind, name),
                        entry.owner,
                        context_kind(entry.kind)
                    ));
                }
            }
        }
    }
    output.push_str(
        r#"            _ => {}
        }
    }
    if let BloodstoneValue::ClassRef(class) = &receiver {
        if _bloodstone_class_field_slot(class, name).is_some() {
            return _bloodstone_get_class_field(class, name);
        }
        match (*class, name) {
"#,
    );
    for class_name in statements.iter().filter_map(|statement| match statement {
        Statement::Class(class) => Some(class.name.as_str()),
        _ => None,
    }) {
        let mut names = HashSet::new();
        for entry in instance_method_chain(classes, mixins, class_name) {
            if let Some(name) = method_name(entry.method) {
                if names.insert(name) {
                    output.push_str(&format!(
                        "            ({class_name:?}, {name:?}) => return BloodstoneValue::Function(std::rc::Rc::new(BloodstoneFunction {{ target: BloodstoneFunctionTarget::Native({}_thunk), context: _bloodstone_unbound_context({class_name:?}, {:?}, {:?}) }})),\n",
                        method_rust_name(entry.owner, entry.kind, name),
                        entry.owner,
                        context_kind(entry.kind)
                    ));
                }
            }
        }
        for entry in class_side_method_chain(classes, mixins, class_name) {
            if let Some(name) = method_name(entry.method) {
                if names.insert(name) {
                    output.push_str(&format!(
                        "            ({class_name:?}, {name:?}) => return BloodstoneValue::Function(std::rc::Rc::new(BloodstoneFunction {{ target: BloodstoneFunctionTarget::Native({}_thunk), context: _bloodstone_context(receiver, {:?}, {:?}) }})),\n",
                        method_rust_name(entry.owner, entry.kind, name),
                        entry.owner,
                        context_kind(entry.kind)
                    ));
                }
            }
        }
    }
    output.push_str(r#"            _ => {}
        }
    }
    let call: Option<fn(std::rc::Rc<BloodstoneContext>, Vec<BloodstoneValue>) -> BloodstoneValue> = _bloodstone_timestamp_method(&receiver, name).or_else(|| match (&receiver, name) {
        (BloodstoneValue::File(_), "print") => Some(_bloodstone_builtin_file_print),
        (BloodstoneValue::File(_), "println") => Some(_bloodstone_builtin_file_println),
        (BloodstoneValue::File(_), "write") => Some(_bloodstone_builtin_file_write),
        (BloodstoneValue::File(_), "close") => Some(_bloodstone_builtin_file_close),
        (BloodstoneValue::File(_), "open?") => Some(_bloodstone_builtin_file_opened),
        (BloodstoneValue::File(_), "closed?") => Some(_bloodstone_builtin_file_closed),
        (BloodstoneValue::String(_), "concat") => Some(_bloodstone_builtin_concat),
        (BloodstoneValue::String(_), "fmt") => Some(_bloodstone_builtin_fmt),
        (BloodstoneValue::String(_), "each_char") => Some(_bloodstone_builtin_each_char),
        (BloodstoneValue::String(_), "each_grapheme") => Some(_bloodstone_builtin_each_grapheme),
        (BloodstoneValue::Array(_) | BloodstoneValue::Map(_), "length") => Some(_bloodstone_builtin_length),
        (BloodstoneValue::Array(_) | BloodstoneValue::Map(_), "each") => Some(_bloodstone_builtin_each),
        (BloodstoneValue::Array(_) | BloodstoneValue::Map(_), "each_with_index") => Some(_bloodstone_builtin_each_with_index),
        (BloodstoneValue::Array(_), "each_index") => Some(_bloodstone_builtin_each_index),
        (BloodstoneValue::Map(_), "each_pair") => Some(_bloodstone_builtin_each_pair),
        (BloodstoneValue::Map(_), "each_key") => Some(_bloodstone_builtin_each_key),
        (BloodstoneValue::Map(_), "each_value") => Some(_bloodstone_builtin_each_value),
        (BloodstoneValue::Map(_), "insert") => Some(_bloodstone_builtin_insert),
        (BloodstoneValue::Map(_), "remove") => Some(_bloodstone_builtin_remove),
        (BloodstoneValue::ClassRef(_) | BloodstoneValue::Type(_), "new") => Some(_bloodstone_builtin_new),
        (_, "$str") => Some(_bloodstone_builtin_str),
        (_, "$repr") => Some(_bloodstone_builtin_repr),
        _ => None,
    });
    if let Some(call) = call {
        return BloodstoneValue::Function(std::rc::Rc::new(BloodstoneFunction {
            target: BloodstoneFunctionTarget::Native(call), context: _bloodstone_receiver_context(receiver)
        }));
    }
    receiver.get_field(name)
}
"#);
    output.push_str(
        "#[allow(dead_code)]\nfn _bloodstone_implicit_value(receiver: BloodstoneValue, owner: &str, class_side: bool, name: &str) -> BloodstoneValue {\n    match (owner, class_side, name) {\n",
    );
    for class_name in statements.iter().filter_map(|statement| match statement {
        Statement::Class(class) => Some(class.name.as_str()),
        _ => None,
    }) {
        for name in statements
            .iter()
            .filter_map(|statement| match statement {
                Statement::Function { name, .. } => Some(name.as_str()),
                _ => None,
            })
            .chain(["println", "print"])
        {
            let instance_member = find_class_field(classes, class_name, name).is_some()
                || find_class_method(classes, mixins, class_name, name).is_some();
            let class_member = find_class_member(classes, class_name, name).is_some()
                || find_hierarchy_member(classes, class_name, name).is_some()
                || find_class_method(classes, mixins, class_name, name).is_some()
                || find_class_side_method(classes, mixins, class_name, name).is_some();
            for (class_side, exists) in [(false, instance_member), (true, class_member)] {
                if !exists {
                    output.push_str(&format!(
                        "        ({class_name:?}, {class_side}, {name:?}) => _bloodstone_function_value({name:?}),\n"
                    ));
                }
            }
        }
    }
    output.push_str(r#"        _ => _bloodstone_get_member(receiver, name),
    }
}
#[allow(dead_code)]
fn _bloodstone_implicit_mixin_value(context: std::rc::Rc<BloodstoneContext>, name: &str) -> BloodstoneValue {
    match context.scope {
        Some((class, class_side)) => _bloodstone_implicit_value(context.receiver.clone(), class, class_side, name),
        None => _bloodstone_get_member(context.receiver.clone(), name),
    }
}
"#);
    output.push_str("#[allow(dead_code)]\nfn _bloodstone_mixin_scope(class: &'static str, class_side: bool, mixin: &str) -> &'static str {\n    match (class, class_side, mixin) {\n");
    for class_name in statements.iter().filter_map(|statement| match statement {
        Statement::Class(class) => Some(class.name.as_str()),
        _ => None,
    }) {
        for class_side in [false, true] {
            let mut seen = HashSet::new();
            for owner in class_chain(classes, class_name) {
                let includes = if class_side {
                    &owner.class_includes
                } else {
                    &owner.includes
                };
                for mixin in included_mixins(mixins, includes, &mut seen) {
                    output.push_str(&format!(
                        "        ({class_name:?}, {class_side}, {:?}) => {:?},\n",
                        mixin.name, owner.name
                    ));
                }
            }
        }
    }
    output.push_str("        _ => class,\n    }\n}\n");
    output.push_str("#[allow(dead_code)]\nfn _bloodstone_declared_member(class: &str, class_side: bool, name: &str) -> bool {\n    match (class, class_side, name) {\n");
    for class_name in statements.iter().filter_map(|statement| match statement {
        Statement::Class(class) => Some(class.name.as_str()),
        _ => None,
    }) {
        for class_side in [false, true] {
            let mut names = HashSet::new();
            let mut seen = HashSet::new();
            for owner in class_chain(classes, class_name) {
                if class_side {
                    names.extend(owner.class_fields.iter().map(|field| field.name.as_str()));
                    names.extend(
                        owner
                            .hierarchy_fields
                            .iter()
                            .map(|field| field.name.as_str()),
                    );
                } else {
                    names.extend(owner.fields.iter().map(|field| field.name.as_str()));
                }
                let includes = if class_side {
                    &owner.class_includes
                } else {
                    &owner.includes
                };
                for mixin in included_mixins(mixins, includes, &mut seen) {
                    names.extend(mixin.fields.iter().map(|field| field.name.as_str()));
                }
            }
            let methods: Vec<_> = if class_side {
                class_side_method_chain(classes, mixins, class_name)
                    .into_iter()
                    .chain(instance_method_chain(classes, mixins, class_name))
                    .collect()
            } else {
                instance_method_chain(classes, mixins, class_name)
            };
            names.extend(methods.iter().filter_map(|entry| method_name(entry.method)));
            if class_side {
                names.insert("new");
            }
            for name in names {
                output.push_str(&format!(
                    "        ({class_name:?}, {class_side}, {name:?}) => true,\n"
                ));
            }
        }
    }
    output.push_str("        _ => false,\n    }\n}\n");
}

fn emit_dispatch(
    output: &mut String,
    statements: &[Statement],
    classes: &HashMap<String, &Class>,
    mixins: &HashMap<String, &Mixin>,
) {
    emit_member_lookup(output, statements, classes, mixins);
    output.push_str("fn _bloodstone_is_a(actual: &str, expected: &str) -> bool {\n    if actual == expected { return true; }\n    match (actual, expected) {\n");
    for name in [
        "std::exception",
        "std::argument_error",
        "std::arithmetic_error",
        "std::index_error",
        "std::io_error",
        "std::key_error",
        "std::parse_error",
        "std::range_error",
        "std::type_error",
        "std::zero_division_error",
        "std::overflow_error",
        "std::signal",
        "std::exit",
    ] {
        let mut parent = builtin_exception_parent(name);
        while let Some(parent_name) = parent {
            output.push_str(&format!("        ({name:?}, {parent_name:?}) => true,\n"));
            parent = builtin_exception_parent(parent_name);
        }
    }
    for (name, _) in statements.iter().filter_map(|statement| match statement {
        Statement::Class(class) => Some((class.name.as_str(), class)),
        _ => None,
    }) {
        let mut seen_mixins = HashSet::new();
        for parent in class_chain(classes, name) {
            output.push_str(&format!("        ({name:?}, {:?}) => true,\n", parent.name));
            for mixin in included_mixins(mixins, &parent.includes, &mut seen_mixins) {
                output.push_str(&format!("        ({name:?}, {:?}) => true,\n", mixin.name));
            }
        }
        let mut parent = classes[name].parent.as_deref();
        while let Some(parent_name) = parent {
            if is_builtin_exception_type(parent_name) {
                output.push_str(&format!("        ({name:?}, {parent_name:?}) => true,\n"));
                parent = builtin_exception_parent(parent_name);
            } else if let Some(parent_class) = classes.get(parent_name) {
                parent = parent_class.parent.as_deref();
            } else {
                break;
            }
        }
    }
    output.push_str("        _ => false,\n    }\n}\n");
    output.push_str("#[allow(dead_code)]\nfn _bloodstone_function_value(name: &str) -> BloodstoneValue {\n    let call: fn(std::rc::Rc<BloodstoneContext>, Vec<BloodstoneValue>) -> BloodstoneValue = match name {\n        \"println\" => _bloodstone_builtin_println,\n        \"print\" => _bloodstone_builtin_print,\n        \"std::file::open\" => _bloodstone_builtin_file_open,\n");
    for statement in statements {
        if let Statement::Function { name, .. } = statement {
            output.push_str(&format!(
                "        {name:?} => _bloodstone_function_{}_thunk,\n",
                rust_identifier(name)
            ));
        }
    }
    output.push_str("        _ => {\n            eprintln!(\"bloodstone: undefined function or member '{name}'\");\n            std::process::exit(1);\n        }\n    };\n    BloodstoneValue::Function(std::rc::Rc::new(BloodstoneFunction { target: BloodstoneFunctionTarget::Native(call), context: _bloodstone_empty_context() }))\n}\n");
    output.push_str("#[allow(dead_code, unused_variables)]\nfn _bloodstone_call_function(name: &str, arguments: Vec<BloodstoneValue>) -> BloodstoneValue {\n    match name {\n");
    for statement in statements {
        if let Statement::Function { name, .. } = statement {
            output.push_str(&format!(
                "        {name:?} => _bloodstone_call_bound(_bloodstone_function_{}_thunk, _bloodstone_empty_context(), arguments),\n",
                rust_identifier(name)
            ));
        }
    }
    for statement in statements {
        if let Statement::Class(class) = statement {
            if !statements.iter().any(|statement| matches!(statement, Statement::Function { name, .. } if name == &class.name)) {
                output.push_str(&format!(
                    "        {:?} => _bloodstone_apply(BloodstoneValue::ClassRef({:?}), arguments),\n",
                    class.name, class.name
                ));
            }
        }
    }
    for (name, type_name) in [
        ("exception", "std::exception"),
        ("progression", "progression"),
    ] {
        if !statements.iter().any(|statement| matches!(statement, Statement::Function { name: function, .. } if function == name)) {
            output.push_str(&format!(
                "        {name:?} => _bloodstone_apply(BloodstoneValue::Type({type_name:?}.into()), arguments),\n"
            ));
        }
    }
    output.push_str("        _ => unreachable!(\"function checked at compile time\"),\n    }\n}\n");
    output.push_str(r#"
fn _bloodstone_display_method_name(name: &str) -> String {
    name.strip_prefix('$')
        .map(|method| format!("$.{method}"))
        .unwrap_or_else(|| name.to_owned())
}
fn _bloodstone_check_special_result(name: &str, value: BloodstoneValue) -> BloodstoneValue {
    if matches!(name, "$str" | "$repr") && !matches!(&value, BloodstoneValue::String(_)) {
        eprintln!(
            "bloodstone: {} must return a string, got {}",
            _bloodstone_display_method_name(name),
            value.kind()
        );
        std::process::exit(1);
    }
    value
}
fn _bloodstone_arity(name: &str, expected: usize, actual: usize) {
    if expected != actual {
        eprintln!(
            "bloodstone: method '{}' expects {expected} argument(s), got {actual}",
            _bloodstone_display_method_name(name)
        );
        std::process::exit(1);
    }
}
fn _bloodstone_min_arity(name: &str, expected: usize, actual: usize) {
    if actual < expected {
        eprintln!(
            "bloodstone: method '{}' expects at least {expected} argument(s), got {actual}",
            _bloodstone_display_method_name(name)
        );
        std::process::exit(1);
    }
}
#[allow(dead_code)]
fn _bloodstone_context_super_member(context: std::rc::Rc<BloodstoneContext>, name: &str) -> BloodstoneValue {
    match context.origin {
        Some((owner, "instance")) => _bloodstone_super_member(context.receiver.clone(), owner, name),
        Some((owner, "mixin")) => _bloodstone_mixin_super_member(context.receiver.clone(), owner, name),
        Some((owner, kind @ ("class" | "hierarchy"))) => _bloodstone_super_class_member(context.receiver.clone(), owner, kind, name),
        _ => {
            eprintln!("bloodstone: super is not bound");
            std::process::exit(1);
        }
    }
}
fn _bloodstone_invoke(receiver: BloodstoneValue, name: &str, arguments: Vec<BloodstoneValue>) -> BloodstoneValue {
    if let BloodstoneValue::Super(context) = receiver {
        return _bloodstone_apply(_bloodstone_context_super_member(context, name), arguments);
    }
    if matches!(&receiver, BloodstoneValue::ClassRef(_)) {
        return _bloodstone_invoke_class(receiver, name, arguments);
    }
    if let BloodstoneValue::Type(ty) = &receiver {
        if name == "new" {
            return _bloodstone_new_collection(ty, arguments);
        }
        if _bloodstone_timestamp_method(&receiver, name).is_some() {
            return _bloodstone_timestamp_construct(name, arguments);
        }
    }
    if let BloodstoneValue::Object(object) = &receiver {
        let object = object.borrow();
        let field = object.fields.get(name).map(|field| field.value.clone());
        let class = object.class;
        drop(object);
        if let Some(field) = field {
            return _bloodstone_apply(field, arguments);
        }
        match (class, name) {
"#);
    for class_name in statements.iter().filter_map(|statement| match statement {
        Statement::Class(class) => Some(class.name.as_str()),
        _ => None,
    }) {
        let mut method_names = Vec::new();
        for entry in instance_method_chain(classes, mixins, class_name) {
            if let Some(name) = method_name(entry.method) {
                if !method_names.contains(&name) {
                    method_names.push(name);
                }
            }
        }
        for name in method_names {
            if let Some(entry) = find_class_method(classes, mixins, class_name, name) {
                output.push_str(&format!("            ({class_name:?}, {name:?}) => {{\n"));
                output.push_str(&format!(
                    "                return _bloodstone_call_bound({}_thunk, _bloodstone_context(receiver, {:?}, {:?}), arguments);\n",
                    method_rust_name(entry.owner, entry.kind, name),
                    entry.owner,
                    context_kind(entry.kind)
                ));
                output.push_str("            }\n");
            }
        }
    }
    output.push_str(r##"            (_, "$str" | "$repr") => {
                _bloodstone_arity(name, 0, arguments.len());
                if name == "$str" && _bloodstone_is_a(class, "std::exception") {
                    return BloodstoneValue::String(_bloodstone_exception_string(receiver.clone()));
                }
                return BloodstoneValue::String(format!("#<{}>", class));
            }
            _ => {
                eprintln!(
                    "bloodstone: undefined method '{}' for {class}",
                    _bloodstone_display_method_name(name)
                );
                std::process::exit(1);
            }
        }
    }
    let iterator: Option<fn(std::rc::Rc<BloodstoneContext>, Vec<BloodstoneValue>) -> BloodstoneValue> = match (&receiver, name) {
        (BloodstoneValue::String(_), "each_char") => Some(_bloodstone_builtin_each_char),
        (BloodstoneValue::String(_), "each_grapheme") => Some(_bloodstone_builtin_each_grapheme),
        (BloodstoneValue::Array(_) | BloodstoneValue::Map(_), "each") => Some(_bloodstone_builtin_each),
        (BloodstoneValue::Array(_) | BloodstoneValue::Map(_), "each_with_index") => Some(_bloodstone_builtin_each_with_index),
        (BloodstoneValue::Array(_), "each_index") => Some(_bloodstone_builtin_each_index),
        (BloodstoneValue::Map(_), "each_pair") => Some(_bloodstone_builtin_each_pair),
        (BloodstoneValue::Map(_), "each_key") => Some(_bloodstone_builtin_each_key),
        (BloodstoneValue::Map(_), "each_value") => Some(_bloodstone_builtin_each_value),
        _ => None,
    };
    if let Some(iterator) = iterator {
        return _bloodstone_call_bound(iterator, _bloodstone_receiver_context(receiver), arguments);
    }
    if arguments.iter().any(|value| matches!(value, BloodstoneValue::Keyword(..))) {
        eprintln!("bloodstone: method '{name}' does not accept keyword arguments");
        std::process::exit(1);
    }
    match (receiver, name) {
        (BloodstoneValue::String(value), "concat") => BloodstoneValue::String(BloodstoneValue::String(value).concat(arguments)),
        (BloodstoneValue::Array(value), "length") => {
            _bloodstone_arity(name, 0, arguments.len());
            BloodstoneValue::U64(value.len() as u64)
        }
        (BloodstoneValue::Map(map), "length") => {
            _bloodstone_arity(name, 0, arguments.len());
            BloodstoneValue::U64(map.borrow().keys.len() as u64)
        }
        (value @ BloodstoneValue::Map(_), "insert") => {
            _bloodstone_arity(name, 2, arguments.len());
            let mut arguments = arguments.into_iter();
            _bloodstone_map_insert(
                value,
                arguments.next().expect("arity checked"),
                arguments.next().expect("arity checked"),
            )
        }
        (value @ BloodstoneValue::Map(_), "remove") => {
            _bloodstone_arity(name, 1, arguments.len());
            _bloodstone_map_remove(value, arguments.into_iter().next().expect("arity checked"))
        }
        (value, "$str") => {
            _bloodstone_arity(name, 0, arguments.len());
            BloodstoneValue::String(value.text())
        }
        (value, "$repr") => {
            _bloodstone_arity(name, 0, arguments.len());
            BloodstoneValue::String(value.repr())
        }
        (value, _) => {
            eprintln!(
                "bloodstone: undefined method '{}' for {}",
                _bloodstone_display_method_name(name),
                value.kind()
            );
            std::process::exit(1);
        }
    }
}
"##);
    output.push_str(r#"
#[allow(dead_code, unused_variables)]
fn _bloodstone_invoke_class(receiver: BloodstoneValue, name: &str, arguments: Vec<BloodstoneValue>) -> BloodstoneValue {
    let class = match &receiver {
        BloodstoneValue::ClassRef(class) => *class,
        _ => unreachable!("class method receiver must be a class reference"),
    };
    if _bloodstone_class_field_slot(class, name).is_some() {
        return _bloodstone_apply(_bloodstone_get_class_field(class, name), arguments);
    }
    match (class, name) {
"#);
    for class_name in statements.iter().filter_map(|statement| match statement {
        Statement::Class(class) => Some(class.name.as_str()),
        _ => None,
    }) {
        let mut names = HashSet::new();
        for entry in instance_method_chain(classes, mixins, class_name) {
            if let Some(name) = method_name(entry.method) {
                if names.insert(name) {
                    output.push_str(&format!(
                        "        ({class_name:?}, {name:?}) => return _bloodstone_call_bound({}_thunk, _bloodstone_empty_context(), arguments),\n",
                        method_rust_name(entry.owner, entry.kind, name),
                    ));
                }
            }
        }
    }
    for class_name in statements.iter().filter_map(|statement| match statement {
        Statement::Class(class) => Some(class.name.as_str()),
        _ => None,
    }) {
        let mut method_names = Vec::new();
        for entry in class_side_method_chain(classes, mixins, class_name) {
            if let Some(name) = method_name(entry.method) {
                if !method_names.contains(&name) {
                    method_names.push(name);
                }
            }
        }
        for name in method_names {
            if let Some(entry) = find_class_side_method(classes, mixins, class_name, name) {
                output.push_str(&format!("        ({class_name:?}, {name:?}) => {{\n"));
                output.push_str(&format!(
                    "            return _bloodstone_call_bound({}_thunk, _bloodstone_context(receiver, {:?}, {:?}), arguments);\n",
                    method_rust_name(entry.owner, entry.kind, name),
                    entry.owner,
                    context_kind(entry.kind)
                ));
                output.push_str("        }\n");
            }
        }
    }
    for class_name in statements.iter().filter_map(|statement| match statement {
        Statement::Class(class) => Some(class.name.as_str()),
        _ => None,
    }) {
        output.push_str(&format!(
            "        ({class_name:?}, \"new\") => return _bloodstone_construct_{}(arguments),\n",
            rust_identifier(class_name)
        ));
    }
    output.push_str(
        r##"        _ => {
            if matches!(name, "$str" | "$repr") {
                _bloodstone_arity(name, 0, arguments.len());
                return BloodstoneValue::String(format!("#<Class:{class}>"));
            }
            eprintln!(
                "bloodstone: undefined class method '{}' for {class}",
                _bloodstone_display_method_name(name)
            );
            std::process::exit(1);
        }
    }
}
"##,
    );
    output.push_str(r#"
#[allow(dead_code, unused_variables)]
fn _bloodstone_super_member(receiver: BloodstoneValue, defined_class: &str, name: &str) -> BloodstoneValue {
    match (defined_class, name) {
"#);
    for class in statements.iter().filter_map(|statement| match statement {
        Statement::Class(class) => Some(class),
        _ => None,
    }) {
        if let Some(parent) = &class.parent {
            let mut method_names = Vec::new();
            for entry in instance_method_chain(classes, mixins, parent) {
                if let Some(name) = method_name(entry.method) {
                    if !method_names.contains(&name) {
                        method_names.push(name);
                    }
                }
            }
            for name in method_names {
                if let Some(entry) = find_class_method(classes, mixins, parent, name) {
                    output.push_str(&format!("        ({:?}, {name:?}) => {{\n", class.name));
                    output.push_str(&format!(
                        "            _bloodstone_method_value({}_thunk, _bloodstone_context(receiver, {:?}, {:?}))\n",
                        method_rust_name(entry.owner, entry.kind, name),
                        entry.owner,
                        context_kind(entry.kind)
                    ));
                    output.push_str("        }\n");
                }
            }
        }
    }
    output.push_str(
        r#"        _ => {
            eprintln!(
                "bloodstone: undefined superclass method '{}' for {defined_class}",
                _bloodstone_display_method_name(name)
            );
            std::process::exit(1);
        }
    }
}
"#,
    );
    output.push_str(r#"
#[allow(dead_code, unused_variables)]
fn _bloodstone_super_class_member(receiver: BloodstoneValue, defined_class: &str, kind: &str, name: &str) -> BloodstoneValue {
    match (defined_class, kind, name) {
"#);
    for class in statements.iter().filter_map(|statement| match statement {
        Statement::Class(class) => Some(class),
        _ => None,
    }) {
        if let Some(parent) = &class.parent {
            for kind in [MethodKind::Class, MethodKind::Hierarchy] {
                let eligible: Vec<_> = class_side_method_chain(classes, mixins, parent)
                    .into_iter()
                    .filter(|entry| {
                        if kind == MethodKind::Class {
                            entry.kind != MethodKind::Hierarchy
                        } else {
                            entry.kind == MethodKind::Hierarchy
                        }
                    })
                    .collect();
                let mut method_names = Vec::new();
                for entry in &eligible {
                    if let Some(name) = method_name(entry.method) {
                        if !method_names.contains(&name) {
                            method_names.push(name);
                        }
                    }
                }
                for name in method_names {
                    if let Some(entry) = eligible
                        .iter()
                        .find(|entry| method_name(entry.method) == Some(name))
                    {
                        let kind_name = match kind {
                            MethodKind::Class => "class",
                            MethodKind::Hierarchy => "hierarchy",
                            _ => unreachable!(),
                        };
                        output.push_str(&format!(
                            "        ({:?}, {kind_name:?}, {name:?}) => {{\n",
                            class.name
                        ));
                        output.push_str(&format!(
                            "            _bloodstone_method_value({}_thunk, _bloodstone_context(receiver, {:?}, {:?}))\n",
                            method_rust_name(entry.owner, entry.kind, name),
                            entry.owner,
                            context_kind(entry.kind)
                        ));
                        output.push_str("        }\n");
                    }
                }
            }
        }
    }
    output.push_str(
        r#"        _ => {
            eprintln!(
                "bloodstone: undefined superclass class method '{}' for {defined_class}",
                _bloodstone_display_method_name(name)
            );
            std::process::exit(1);
        }
    }
}
"#,
    );
    output.push_str(r#"
#[allow(dead_code, unused_variables)]
fn _bloodstone_mixin_super_member(receiver: BloodstoneValue, mixin: &str, name: &str) -> BloodstoneValue {
    let (class, scope) = match &receiver {
        BloodstoneValue::Object(object) => (object.borrow().class, "instance"),
        BloodstoneValue::ClassRef(class) => (*class, "class"),
        _ => {
            eprintln!("bloodstone: super is not bound to an object or class");
            std::process::exit(1);
        },
    };
    match (class, scope, mixin, name) {
"#);
    for class_name in statements.iter().filter_map(|statement| match statement {
        Statement::Class(class) => Some(class.name.as_str()),
        _ => None,
    }) {
        for (scope, chain) in [
            (
                "instance",
                instance_method_chain(classes, mixins, class_name),
            ),
            (
                "class",
                class_side_method_chain(classes, mixins, class_name),
            ),
        ] {
            for (index, current) in chain.iter().enumerate() {
                if current.kind != MethodKind::Mixin {
                    continue;
                }
                let mut names = Vec::new();
                for entry in chain.iter().skip(index + 1) {
                    if let Some(name) = method_name(entry.method) {
                        if !names.contains(&name) {
                            names.push(name);
                        }
                    }
                }
                for name in names {
                    let Some(entry) = chain
                        .iter()
                        .skip(index + 1)
                        .find(|entry| method_name(entry.method) == Some(name))
                    else {
                        continue;
                    };
                    output.push_str(&format!(
                        "        ({class_name:?}, {scope:?}, {:?}, {name:?}) => {{\n",
                        current.owner
                    ));
                    output.push_str(&format!(
                        "            _bloodstone_method_value({}_thunk, _bloodstone_context(receiver, {:?}, {:?}))\n",
                        method_rust_name(entry.owner, entry.kind, name),
                        entry.owner,
                        context_kind(entry.kind)
                    ));
                    output.push_str("        }\n");
                }
            }
        }
    }
    output.push_str(
        r#"        _ => {
            eprintln!(
                "bloodstone: undefined superclass method '{}' after mixin '{mixin}' for {class}",
                _bloodstone_display_method_name(name)
            );
            std::process::exit(1);
        }
    }
}
"#,
    );
    output.push_str(r#"
thread_local! {
    static _BLOODSTONE_CLASS_FIELDS: std::cell::RefCell<std::collections::HashMap<&'static str, std::collections::HashMap<&'static str, BloodstoneField>>> =
        std::cell::RefCell::new(std::collections::HashMap::new());
    static _BLOODSTONE_HIERARCHY_FIELDS: std::cell::RefCell<std::collections::HashMap<&'static str, std::collections::HashMap<&'static str, BloodstoneField>>> =
        std::cell::RefCell::new(std::collections::HashMap::new());
}
#[allow(dead_code, unused_variables, unused_mut)]
fn _bloodstone_init_class_fields() {
    _BLOODSTONE_CLASS_FIELDS.with(|fields| {
        let mut fields = fields.borrow_mut();
"#);
    for class_name in statements.iter().filter_map(|statement| match statement {
        Statement::Class(class) => Some(class.name.as_str()),
        _ => None,
    }) {
        let mut field_names = Vec::new();
        for owner in class_chain(classes, class_name) {
            for field in &owner.class_fields {
                if !field_names.contains(&field.name.as_str()) {
                    field_names.push(field.name.as_str());
                }
            }
        }
        for field_name in field_names {
            let (_, field) =
                find_class_member(classes, class_name, field_name).expect("collected class member");
            let value = format!("BloodstoneValue::from({})", field.default.rust());
            let value = match field.annotation.as_deref().filter(|ty| *ty != "any") {
                Some(annotation) => {
                    format!("_bloodstone_check_type({value}, {annotation:?})")
                }
                None => value,
            };
            output.push_str(&format!(
                "        fields.entry({class_name:?}).or_default().insert({field_name:?}, BloodstoneField {{ mutable: {}, value: {value}, type_name: {:?} }});\n",
                field.mutable,
                field.annotation.as_deref().filter(|ty| *ty != "any"),
            ));
        }
    }
    output.push_str(
        r#"    });
    _BLOODSTONE_HIERARCHY_FIELDS.with(|fields| {
        let mut fields = fields.borrow_mut();
"#,
    );
    for class in statements.iter().filter_map(|statement| match statement {
        Statement::Class(class) => Some(class),
        _ => None,
    }) {
        for field in &class.hierarchy_fields {
            let value = format!("BloodstoneValue::from({})", field.default.rust());
            let value = match field.annotation.as_deref().filter(|ty| *ty != "any") {
                Some(annotation) => {
                    format!("_bloodstone_check_type({value}, {annotation:?})")
                }
                None => value,
            };
            output.push_str(&format!(
                "        fields.entry({:?}).or_default().insert({:?}, BloodstoneField {{ mutable: {}, value: {value}, type_name: {:?} }});\n",
                class.name,
                field.name,
                field.mutable,
                field.annotation.as_deref().filter(|ty| *ty != "any"),
            ));
        }
    }
    output.push_str(
        r#"    });
}
#[allow(dead_code, unused_variables)]
fn _bloodstone_class_field_slot(class: &str, name: &str) -> Option<(&'static str, bool)> {
    match (class, name) {
"#,
    );
    for class_name in statements.iter().filter_map(|statement| match statement {
        Statement::Class(class) => Some(class.name.as_str()),
        _ => None,
    }) {
        let mut names = Vec::new();
        for owner in class_chain(classes, class_name) {
            for field in owner.class_fields.iter().chain(&owner.hierarchy_fields) {
                if !names.contains(&field.name.as_str()) {
                    names.push(field.name.as_str());
                }
            }
        }
        for name in names {
            if let Some((owner, _)) = find_class_member(classes, class_name, name) {
                output.push_str(&format!(
                    "        ({class_name:?}, {name:?}) => Some(({class_name:?}, false)),\n"
                ));
                let _ = owner;
            } else if let Some((owner, _)) = find_hierarchy_member(classes, class_name, name) {
                output.push_str(&format!(
                    "        ({class_name:?}, {name:?}) => Some(({owner:?}, true)),\n",
                    owner = owner.name
                ));
            }
        }
    }
    output.push_str(r#"        _ => None,
    }
}
#[allow(dead_code, unused_variables)]
fn _bloodstone_get_class_field(class: &str, name: &str) -> BloodstoneValue {
    let (owner, hierarchy) = _bloodstone_class_field_slot(class, name)
        .unwrap_or_else(|| {
            eprintln!("bloodstone: undefined class member '{name}' for {class}");
            std::process::exit(1);
        });
    let value = if hierarchy {
        _BLOODSTONE_HIERARCHY_FIELDS.with(|fields| fields.borrow().get(owner).and_then(|members| members.get(name)).map(|field| field.value.clone()))
    } else {
        _BLOODSTONE_CLASS_FIELDS.with(|fields| fields.borrow().get(owner).and_then(|members| members.get(name)).map(|field| field.value.clone()))
    };
    value.unwrap_or_else(|| {
        eprintln!("bloodstone: undefined class member '{name}' for {class}");
        std::process::exit(1);
    })
}
#[allow(dead_code, unused_variables)]
fn _bloodstone_set_class_field(class: &str, name: &str, value: BloodstoneValue) -> BloodstoneValue {
    let (owner, hierarchy) = _bloodstone_class_field_slot(class, name)
        .unwrap_or_else(|| {
            eprintln!("bloodstone: undefined class member '{name}' for {class}");
            std::process::exit(1);
        });
    let update = |field: &mut BloodstoneField| {
        if !field.mutable {
            eprintln!("bloodstone: cannot assign to immutable class member '{name}'");
            std::process::exit(1);
        }
        let value = match field.type_name {
            Some(expected) => _bloodstone_check_type(value, expected),
            None => value,
        };
        field.value = value.clone();
        value
    };
    if hierarchy {
        _BLOODSTONE_HIERARCHY_FIELDS.with(|fields| {
            let mut fields = fields.borrow_mut();
            let field = fields.get_mut(owner).and_then(|members| members.get_mut(name)).unwrap_or_else(|| {
                eprintln!("bloodstone: undefined class member '{name}' for {class}");
                std::process::exit(1);
            });
            update(field)
        })
    } else {
        _BLOODSTONE_CLASS_FIELDS.with(|fields| {
            let mut fields = fields.borrow_mut();
            let field = fields.get_mut(owner).and_then(|members| members.get_mut(name)).unwrap_or_else(|| {
                eprintln!("bloodstone: undefined class member '{name}' for {class}");
                std::process::exit(1);
            });
            update(field)
        })
    }
}
"#);
    output.push_str(
        r#"
#[allow(dead_code, unused_variables)]
fn _bloodstone_implicit_defined_call_value(context: std::rc::Rc<BloodstoneContext>, name: &str) -> BloodstoneValue {
    if let Some((class, class_side)) = context.scope {
        if _bloodstone_declared_member(class, class_side, name) {
            return _bloodstone_get_member(context.receiver.clone(), name);
        }
    }
    _bloodstone_implicit_call_value(context.receiver.clone(), name)
}
#[allow(dead_code, unused_variables)]
fn _bloodstone_implicit_call_value(receiver: BloodstoneValue, name: &str) -> BloodstoneValue {
    if matches!(&receiver, BloodstoneValue::ClassRef(_)) {
        return _bloodstone_implicit_class_call_value(receiver, name);
    }
    let class = match &receiver {
        BloodstoneValue::Object(object) => {
            let object = object.borrow();
            let field = object.fields.get(name).map(|field| field.value.clone());
            let class = object.class;
            drop(object);
            if let Some(field) = field {
                return field;
            }
            class
        },
        _ => {
            return _bloodstone_function_value(name);
        },
    };
    match (class, name) {
"#,
    );
    for class_name in statements.iter().filter_map(|statement| match statement {
        Statement::Class(class) => Some(class.name.as_str()),
        _ => None,
    }) {
        let mut method_names = Vec::new();
        for entry in instance_method_chain(classes, mixins, class_name) {
            if let Some(name) = method_name(entry.method) {
                if !method_names.contains(&name) {
                    method_names.push(name);
                }
            }
        }
        for name in method_names {
            output.push_str(&format!("        ({class_name:?}, {name:?}) => return _bloodstone_get_member(receiver, name),\n"));
        }
    }
    output.push_str("        _ => {}\n    }\n    match name {\n        \"println\" | \"print\" => _bloodstone_function_value(name),\n");
    for statement in statements {
        if let Statement::Function { name, .. } = statement {
            output.push_str(&format!(
                "        {name:?} => _bloodstone_function_value({name:?}),\n"
            ));
        }
    }
    emit_implicit_constructor_values(output, statements);
    output.push_str(
        r#"        _ => {
            eprintln!("bloodstone: undefined function or method '{name}'");
            std::process::exit(1);
        }
    }
}
"#,
    );
    output.push_str(
        r#"
#[allow(dead_code, unused_variables)]
fn _bloodstone_implicit_class_call_value(receiver: BloodstoneValue, name: &str) -> BloodstoneValue {
    let class = match &receiver {
        BloodstoneValue::ClassRef(class) => *class,
        _ => return _bloodstone_implicit_call_value(receiver, name),
    };
    if _bloodstone_class_field_slot(class, name).is_some() {
        return _bloodstone_get_class_field(class, name);
    }
    match (class, name) {
"#,
    );
    for class_name in statements.iter().filter_map(|statement| match statement {
        Statement::Class(class) => Some(class.name.as_str()),
        _ => None,
    }) {
        let mut method_names = Vec::new();
        for entry in instance_method_chain(classes, mixins, class_name) {
            if let Some(name) = method_name(entry.method) {
                if !method_names.contains(&name) {
                    method_names.push(name);
                }
            }
        }
        for entry in class_side_method_chain(classes, mixins, class_name) {
            if let Some(name) = method_name(entry.method) {
                if !method_names.contains(&name) {
                    method_names.push(name);
                }
            }
        }
        for name in method_names {
            output.push_str(&format!(
                "        ({class_name:?}, {name:?}) => return _bloodstone_get_member(receiver, name),\n"
            ));
        }
    }
    output.push_str("        _ => {}\n    }\n    match name {\n        \"println\" | \"print\" => _bloodstone_function_value(name),\n");
    for statement in statements {
        if let Statement::Function {
            name,
            method_kind: MethodKind::Function,
            ..
        } = statement
        {
            output.push_str(&format!(
                "        {name:?} => _bloodstone_function_value({name:?}),\n"
            ));
        }
    }
    emit_implicit_constructor_values(output, statements);
    output.push_str(
        r#"        _ => {
            eprintln!("bloodstone: undefined function or class method '{name}'");
            std::process::exit(1);
        }
    }
}
"#,
    );
}

fn emit_implicit_constructor_values(output: &mut String, statements: &[Statement]) {
    let functions: HashSet<_> = statements
        .iter()
        .filter_map(|statement| match statement {
            Statement::Function { name, .. } => Some(name.as_str()),
            _ => None,
        })
        .collect();
    for statement in statements {
        if let Statement::Class(class) = statement {
            if !functions.contains(class.name.as_str()) {
                output.push_str(&format!(
                    "        {:?} => BloodstoneValue::ClassRef({:?}),\n",
                    class.name, class.name
                ));
            }
        }
    }
    for name in [
        "std::base_exception",
        "std::exception",
        "std::argument_error",
        "std::arithmetic_error",
        "std::index_error",
        "std::io_error",
        "std::key_error",
        "std::parse_error",
        "std::range_error",
        "std::type_error",
        "std::zero_division_error",
        "std::overflow_error",
        "std::signal",
        "std::exit",
        "progression",
    ] {
        if !functions.contains(name) {
            output.push_str(&format!(
                "        {name:?} => BloodstoneValue::Type({name:?}.into()),\n"
            ));
        }
    }
}

fn emit_block_body(body: &[Statement], inside_try: bool, inside_loop: bool) -> String {
    if body.is_empty() {
        return "BloodstoneValue::Null".into();
    }
    let mut output = String::new();
    for (index, statement) in body.iter().enumerate() {
        emit_statement(
            &mut output,
            statement,
            index + 1 == body.len(),
            inside_try,
            inside_loop,
        );
    }
    output
}

fn emit_try_expression(
    body: &[Statement],
    catches: &[CatchClause],
    else_body: &[Statement],
    finally_body: &[Statement],
    inside_try: bool,
    inside_loop: bool,
) -> String {
    let mut output = String::from("{\n    let _bloodstone_try_outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {\n        let _bloodstone_try_result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {\n");
    output.push_str(&emit_block_body(body, true, inside_loop));
    output.push_str(
        "\n        }));\n        match _bloodstone_try_result {\n            Ok(value) => {\n",
    );
    if else_body.is_empty() {
        output.push_str("                value\n");
    } else {
        output.push_str("                let _ = value;\n");
        output.push_str(&emit_block_body(else_body, true, inside_loop));
        output.push('\n');
    }
    output.push_str("            }\n            Err(_bloodstone_payload) => {\n                if let Some(_bloodstone_exception) = _bloodstone_take_raised(&*_bloodstone_payload) {\n");
    for (index, clause) in catches.iter().enumerate() {
        output.push_str(if index == 0 {
            "                    if "
        } else {
            "                    else if "
        });
        output.push_str(&format!(
            "_bloodstone_exception_matches(&_bloodstone_exception, &{}) {{\n",
            clause.selector.bloodstone_rust()
        ));
        if let Some(variable) = clause.variable {
            output.push_str(&format!(
                "                        let _bloodstone_{} = _bloodstone_exception.clone();\n",
                variable.id
            ));
        }
        output.push_str(&emit_block_body(&clause.body, true, inside_loop));
        output.push('\n');
        output.push_str("                    }\n");
    }
    if catches.is_empty() {
        output.push_str("                    _bloodstone_restore_raised(_bloodstone_exception);\n                    std::panic::resume_unwind(_bloodstone_payload)\n");
    } else {
        output.push_str("                    else {\n                        _bloodstone_restore_raised(_bloodstone_exception);\n                        std::panic::resume_unwind(_bloodstone_payload)\n                    }\n");
    }
    output.push_str("                } else {\n                    std::panic::resume_unwind(_bloodstone_payload)\n                }\n            }\n        }\n    }));\n");
    output.push_str("    let _bloodstone_finally_outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {\n");
    output.push_str(&emit_block_body(finally_body, true, inside_loop));
    output.push_str("\n    }));\n    match _bloodstone_finally_outcome {\n        Ok(_) => match _bloodstone_try_outcome {\n            Ok(value) => value,\n            Err(_bloodstone_payload) => {\n                if let Some(_bloodstone_returned) = _bloodstone_take_returned(&*_bloodstone_payload) {\n");
    if inside_try || inside_loop {
        output.push_str("                    _bloodstone_return(_bloodstone_returned)\n");
    } else {
        output.push_str("                    return _bloodstone_returned;\n");
    }
    output.push_str("                }\n                std::panic::resume_unwind(_bloodstone_payload)\n            }\n        },\n        Err(_bloodstone_payload) => {\n            if let Some(_bloodstone_returned) = _bloodstone_take_returned(&*_bloodstone_payload) {\n");
    if inside_try || inside_loop {
        output.push_str("                _bloodstone_return(_bloodstone_returned)\n");
    } else {
        output.push_str("                return _bloodstone_returned;\n");
    }
    output.push_str("            }\n            std::panic::resume_unwind(_bloodstone_payload)\n        }\n    }\n}");
    output
}

fn emit_statement(
    output: &mut String,
    statement: &Statement,
    is_last: bool,
    inside_try: bool,
    inside_loop: bool,
) {
    match statement {
        Statement::Assign {
            variable,
            value,
            declaration,
            mutable,
            annotation,
        } => {
            let value = match annotation.as_deref().filter(|ty| *ty != "any") {
                Some(annotation) => format!(
                    "_bloodstone_check_type({}, {annotation:?})",
                    value.bloodstone_rust()
                ),
                None => value.bloodstone_rust(),
            };
            if *declaration {
                let value = if *mutable {
                    format!("std::rc::Rc::new(std::cell::RefCell::new({value}))")
                } else {
                    value
                };
                output.push_str(&format!("    let _bloodstone_{variable} = {value};\n"));
                if is_last {
                    if *mutable {
                        output.push_str(&format!("    {{ let value = _bloodstone_{variable}.borrow().clone(); value }}\n"));
                    } else {
                        output.push_str(&format!("    _bloodstone_{variable}.clone()\n"));
                    }
                }
            } else if *mutable {
                output.push_str(&format!("    {{ let value = {value}; *_bloodstone_{variable}.borrow_mut() = value; }}\n"));
                if is_last {
                    output.push_str(&format!(
                        "    {{ let value = _bloodstone_{variable}.borrow().clone(); value }}\n"
                    ));
                }
            } else {
                unreachable!("immutable rebindings are rejected by the parser")
            }
        }
        Statement::Print(value) => {
            emit_print(output, value);
            if is_last {
                output.push_str("    BloodstoneValue::Null\n");
            }
        }
        Statement::Discard(value) => {
            output.push_str(&format!("    let _ = {};\n", value.bloodstone_rust()));
            if is_last {
                output.push_str("    BloodstoneValue::Null\n");
            }
        }
        Statement::Expression(value) => {
            if is_last {
                output.push_str(&format!("    {}\n", value.bloodstone_rust()));
            } else {
                output.push_str(&format!("    let _ = {};\n", value.rust()));
            }
        }
        Statement::Return(value) if inside_try || inside_loop => {
            let value = value
                .as_ref()
                .map(Expression::bloodstone_rust)
                .unwrap_or_else(|| "BloodstoneValue::Null".into());
            output.push_str(&format!("    _bloodstone_return({value});\n"));
        }
        Statement::Return(value) => match value {
            Some(value) => output.push_str(&format!("    return {};\n", value.bloodstone_rust())),
            None => output.push_str("    return BloodstoneValue::Null;\n"),
        },
        Statement::SetMember {
            receiver,
            name,
            value,
        } => {
            let expr = format!(
                "({}).set_field({name:?}, {})",
                receiver.rust(),
                value.bloodstone_rust()
            );
            if is_last {
                output.push_str(&format!("    {expr}\n"));
            } else {
                output.push_str(&format!("    let _ = {expr};\n"));
            }
        }
        Statement::SetIndex {
            receiver,
            index,
            value,
        } => {
            let expr = format!(
                "_bloodstone_map_set({}, {}, {})",
                receiver.bloodstone_rust(),
                index.bloodstone_rust(),
                value.bloodstone_rust()
            );
            if is_last {
                output.push_str(&format!("    {expr}\n"));
            } else {
                output.push_str(&format!("    let _ = {expr};\n"));
            }
        }
        Statement::Conditional {
            condition,
            then_body,
            elifs,
            else_body,
        } => {
            let emit_branch = |body: &[Statement]| {
                let mut branch = String::from("{\n");
                if body.is_empty() {
                    branch.push_str("    BloodstoneValue::Null\n");
                } else {
                    let mut emitted = String::new();
                    for (index, statement) in body.iter().enumerate() {
                        emit_statement(
                            &mut emitted,
                            statement,
                            index + 1 == body.len(),
                            inside_try,
                            inside_loop,
                        );
                    }
                    branch.push_str(&emitted);
                }
                branch.push('}');
                branch
            };
            let mut expression = format!("{{ if {} ", condition.truthy_rust());
            expression.push_str(&emit_branch(then_body));
            for (condition, body) in elifs {
                expression.push_str(&format!(" else if {} ", condition.truthy_rust()));
                expression.push_str(&emit_branch(body));
            }
            expression.push_str(" else ");
            expression.push_str(&emit_branch(else_body));
            expression.push('}');
            if is_last {
                output.push_str(&format!("    {expression}\n"));
            } else {
                output.push_str(&format!("    let _ = {expression};\n"));
            }
        }
        Statement::Try {
            body,
            catches,
            else_body,
            finally_body,
        } => {
            let expression = emit_try_expression(
                body,
                catches,
                else_body,
                finally_body,
                inside_try,
                inside_loop,
            );
            if is_last {
                output.push_str(&format!("    {expression}\n"));
            } else {
                output.push_str(&format!("    let _ = {expression};\n"));
            }
        }
        Statement::Loop { body } => {
            let mut expression = String::from(
                "loop {\n    let _bloodstone_loop_outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {\n",
            );
            expression.push_str(&emit_block_body(body, inside_try, true));
            expression.push_str(
                "\n    }));\n    match _bloodstone_loop_outcome {\n        Ok(_) => (),\n        Err(_bloodstone_payload) => match _bloodstone_take_loop_control(&*_bloodstone_payload) {\n            Some(BloodstoneLoopControl::Break) => break,\n            Some(BloodstoneLoopControl::Continue) => continue,\n            None => {\n                if let Some(_bloodstone_returned) = _bloodstone_take_returned(&*_bloodstone_payload) {\n",
            );
            if inside_try || inside_loop {
                expression
                    .push_str("                    _bloodstone_return(_bloodstone_returned)\n");
            } else {
                expression.push_str("                    return _bloodstone_returned;\n");
            }
            expression.push_str(
                "                }\n                std::panic::resume_unwind(_bloodstone_payload)\n            }\n        },\n    }\n}",
            );
            if is_last {
                output.push_str(&format!("    {expression}\n    BloodstoneValue::Null\n"));
            } else {
                output.push_str(&format!("    let _ = {expression};\n"));
            }
        }
        Statement::Break => {
            output.push_str("    _bloodstone_loop_control(BloodstoneLoopControl::Break);\n");
        }
        Statement::Continue => {
            output.push_str("    _bloodstone_loop_control(BloodstoneLoopControl::Continue);\n");
        }
        Statement::PostfixIf {
            statement,
            condition,
        } => {
            let mut branch = String::from("{\n");
            let mut emitted = String::new();
            emit_statement(&mut emitted, statement, true, inside_try, inside_loop);
            branch.push_str(&emitted);
            branch.push('}');
            let expression = format!(
                "{{ if {} {branch} else {{ BloodstoneValue::Null }} }}",
                condition.truthy_rust()
            );
            if is_last {
                output.push_str(&format!("    {expression}\n"));
            } else {
                output.push_str(&format!("    let _ = {expression};\n"));
            }
        }
        Statement::Raise(value) => {
            output.push_str(&format!(
                "    _bloodstone_raise({});\n",
                value.bloodstone_rust()
            ));
            if is_last {
                output.push_str("    BloodstoneValue::Null\n");
            }
        }
        Statement::Function { .. } | Statement::Class(_) | Statement::Mixin(_) => {
            unreachable!("nested definitions are rejected by the parser")
        }
    }
    if is_last && matches!(statement, Statement::Return(_)) {
        output.push_str("    BloodstoneValue::Null\n");
    }
}

fn emit_print(output: &mut String, value: &Expression) {
    if matches!(value, Expression::Variable(_)) {
        output.push_str(&format!(
            "    println!(\"{{}}\", ({}).text());\n",
            value.rust()
        ));
        return;
    }
    let (format, value) = match value.value_type() {
        ValueType::Float => ("{:?}", value.rust()),
        ValueType::Dynamic => ("{}", format!("({}).text()", value.rust())),
        ValueType::Class => ("{}", format!("({}).text()", value.rust())),
        _ => ("{}", value.rust()),
    };
    output.push_str(&format!("    println!(\"{format}\", {value});\n"));
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Statement {
    Assign {
        variable: usize,
        value: Expression,
        declaration: bool,
        mutable: bool,
        annotation: Option<String>,
    },
    Print(Expression),
    Discard(Expression),
    Expression(Expression),
    Return(Option<Expression>),
    Function {
        name: String,
        position: (usize, usize),
        parameters: usize,
        parameter_specs: Vec<ParameterSpec>,
        parameter_types: Vec<Option<String>>,
        return_type: Option<String>,
        body: Vec<Statement>,
        method_kind: MethodKind,
    },
    Class(Class),
    Mixin(Mixin),
    SetMember {
        receiver: Expression,
        name: String,
        value: Expression,
    },
    SetIndex {
        receiver: Expression,
        index: Expression,
        value: Expression,
    },
    Conditional {
        condition: Expression,
        then_body: Vec<Statement>,
        elifs: Vec<(Expression, Vec<Statement>)>,
        else_body: Vec<Statement>,
    },
    Try {
        body: Vec<Statement>,
        catches: Vec<CatchClause>,
        else_body: Vec<Statement>,
        finally_body: Vec<Statement>,
    },
    Raise(Expression),
    PostfixIf {
        statement: Box<Statement>,
        condition: Expression,
    },
    Loop {
        body: Vec<Statement>,
    },
    Break,
    Continue,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct CatchClause {
    pub(crate) selector: Expression,
    pub(crate) variable: Option<Variable>,
    pub(crate) body: Vec<Statement>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ParameterSpec {
    pub(crate) name: String,
    pub(crate) default: Option<Expression>,
    pub(crate) keyword_only: bool,
    pub(crate) variadic: bool,
    pub(crate) mutable: bool,
    pub(crate) callback: bool,
    pub(crate) id: usize,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Closure {
    pub(crate) name: String,
    pub(crate) binding: Option<usize>,
    pub(crate) parameter_specs: Vec<ParameterSpec>,
    pub(crate) parameter_types: Vec<Option<String>>,
    pub(crate) parameter_ids: Vec<usize>,
    pub(crate) return_type: Option<String>,
    pub(crate) body: Vec<Statement>,
    pub(crate) captures: Vec<Variable>,
    pub(crate) captures_context: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MethodKind {
    Function,
    Instance,
    Class,
    Hierarchy,
    Mixin,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Class {
    pub(crate) name: String,
    pub(crate) parent: Option<String>,
    position: (usize, usize),
    pub(crate) fields: Vec<Member>,
    pub(crate) class_fields: Vec<Member>,
    pub(crate) hierarchy_fields: Vec<Member>,
    pub(crate) methods: Vec<Statement>,
    pub(crate) includes: Vec<MixinInclude>,
    pub(crate) class_includes: Vec<MixinInclude>,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Mixin {
    pub(crate) name: String,
    position: (usize, usize),
    pub(crate) fields: Vec<Member>,
    pub(crate) methods: Vec<Statement>,
    pub(crate) includes: Vec<MixinInclude>,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct MixinInclude {
    pub(crate) name: String,
    pub(crate) position: (usize, usize),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Member {
    pub(crate) name: String,
    pub(crate) default: Expression,
    pub(crate) mutable: bool,
    pub(crate) annotation: Option<String>,
    pub(crate) position: (usize, usize),
}

#[derive(Debug, PartialEq, Eq)]
enum ConditionalDelimiter {
    Elif,
    Else,
    End,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TryDelimiter {
    Catch,
    Else,
    Finally,
    End,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ValueType {
    String,
    Integer,
    Float,
    Bool,
    Dynamic,
    FunctionCell,
    Class,
}

impl fmt::Display for ValueType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::String => write!(f, "string"),
            Self::Integer => write!(f, "integer"),
            Self::Float => write!(f, "float"),
            Self::Bool => write!(f, "bool"),
            Self::Dynamic => write!(f, "value"),
            Self::FunctionCell => write!(f, "value"),
            Self::Class => write!(f, "class"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Variable {
    pub(crate) id: usize,
    value_type: ValueType,
    mutable: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum IntegerType {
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
    pub(crate) fn suffix(self) -> &'static str {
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

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct IntegerLiteral {
    value: i128,
    pub(crate) integer_type: IntegerType,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct FloatLiteral {
    value: String,
    pub(crate) suffix: &'static str,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Expression {
    String(String),
    Integer(IntegerLiteral),
    Float(FloatLiteral),
    Bool(bool),
    Array(Vec<Expression>),
    TypeValue(String),
    NamedValue(String),
    ImplicitTypeValue(String, String, MethodKind, bool),
    ParameterizedType(String, Vec<Expression>),
    Map(Vec<(Expression, Expression)>),
    Index(Box<Expression>, Box<Expression>),
    Variable(Variable),
    Concat(Box<Expression>, Vec<Expression>),
    Call(String, Vec<Expression>),
    FunctionValue(String),
    Closure(std::rc::Rc<std::cell::RefCell<Closure>>),
    ImplicitValue(String, String, MethodKind),
    Invoke(Box<Expression>, Vec<Expression>),
    ContextValue,
    BuiltinPrint(Box<Expression>),
    BuiltinWrite(Box<Expression>),
    Null,
    SelfRef,
    ClassSelfRef,
    SuperRef(String, MethodKind),
    SuperMethod(String, MethodKind, String, Vec<Expression>),
    ImplicitClassCall(String, Vec<Expression>),
    ClassRef(String),
    Construct(String, Vec<Expression>),
    Member(Box<Expression>, String, bool),
    Method(Box<Expression>, String, Vec<Expression>),
    ImplicitCall(String, Vec<Expression>),
    Unary(bool, Box<Expression>),
    Binary(numeric::Op, Box<Expression>, Box<Expression>),
    Cast(Box<Expression>, String),
    Keyword(String, Box<Expression>),
}

impl Expression {
    fn truthy_rust(&self) -> String {
        match self {
            Self::Bool(value) => value.to_string(),
            Self::Null => "false".into(),
            Self::String(_) | Self::Integer(_) | Self::Float(_) => "true".into(),
            Self::Variable(variable) => {
                let read = if variable.mutable || variable.value_type == ValueType::FunctionCell {
                    ".borrow()"
                } else {
                    ""
                };
                format!("_bloodstone_truthy(&_bloodstone_{}{read})", variable.id)
            }
            Self::SelfRef => "_bloodstone_truthy(&_bloodstone_self)".into(),
            _ => format!("_bloodstone_truthy(&{})", self.bloodstone_rust()),
        }
    }

    fn bloodstone_rust(&self) -> String {
        match self {
            Self::Variable(..)
            | Self::Call(..)
            | Self::FunctionValue(..)
            | Self::Closure(..)
            | Self::ImplicitValue(..)
            | Self::Invoke(..)
            | Self::ContextValue
            | Self::BuiltinPrint(..)
            | Self::BuiltinWrite(..)
            | Self::Null
            | Self::SelfRef
            | Self::SuperRef(..)
            | Self::ClassSelfRef
            | Self::ClassRef(..)
            | Self::ImplicitClassCall(..)
            | Self::SuperMethod(..)
            | Self::Construct(..)
            | Self::Member(..)
            | Self::Method(..)
            | Self::ImplicitCall(..)
            | Self::Unary(..)
            | Self::Binary(..)
            | Self::Cast(..)
            | Self::Keyword(..) => self.rust(),
            Self::Array(..)
            | Self::Map(..)
            | Self::Index(..)
            | Self::TypeValue(..)
            | Self::NamedValue(..)
            | Self::ImplicitTypeValue(..)
            | Self::ParameterizedType(..) => self.rust(),
            _ => format!("BloodstoneValue::from({})", self.rust()),
        }
    }

    fn arguments_rust(arguments: &[Self]) -> String {
        arguments
            .iter()
            .map(|arg| arg.bloodstone_rust())
            .collect::<Vec<_>>()
            .join(", ")
    }

    fn value_type(&self) -> ValueType {
        match self {
            Self::String(_) | Self::Concat(..) => ValueType::String,
            Self::Integer(_) => ValueType::Integer,
            Self::Float(_) => ValueType::Float,
            Self::Bool(_) => ValueType::Bool,
            Self::Call(..)
            | Self::FunctionValue(..)
            | Self::Closure(..)
            | Self::ImplicitValue(..)
            | Self::Invoke(..)
            | Self::ContextValue
            | Self::BuiltinPrint(..)
            | Self::BuiltinWrite(..)
            | Self::Null
            | Self::SelfRef
            | Self::SuperRef(..)
            | Self::SuperMethod(..)
            | Self::Construct(..)
            | Self::Member(..)
            | Self::Method(..)
            | Self::ImplicitCall(..)
            | Self::ImplicitClassCall(..)
            | Self::Unary(..)
            | Self::Binary(..)
            | Self::Cast(..)
            | Self::Keyword(..) => ValueType::Dynamic,
            Self::Array(..)
            | Self::Map(..)
            | Self::Index(..)
            | Self::TypeValue(..)
            | Self::NamedValue(..)
            | Self::ImplicitTypeValue(..)
            | Self::ParameterizedType(..) => ValueType::Dynamic,
            Self::ClassRef(..) | Self::ClassSelfRef => ValueType::Class,
            Self::Variable(variable) if variable.value_type == ValueType::FunctionCell => {
                ValueType::Dynamic
            }
            Self::Variable(variable) => variable.value_type,
        }
    }

    fn to_string_rust(&self) -> String {
        if matches!(self, Self::Variable(_)) {
            return format!("({}).text()", self.rust());
        }
        match self.value_type() {
            ValueType::Float => format!("format!(\"{{:?}}\", {})", self.rust()),
            ValueType::Dynamic => format!("({}).text()", self.rust()),
            ValueType::Bool => format!("{}.to_string()", self.rust()),
            ValueType::Class => format!("({}).text()", self.rust()),
            _ => format!("({}).to_string()", self.rust()),
        }
    }

    fn rust(&self) -> String {
        match self {
            // Debug formatting produces a correctly escaped Rust string literal.
            Self::String(value) => format!("String::from({value:?})"),
            Self::Integer(value) => format!("{}{}", value.value, value.integer_type.suffix()),
            Self::Float(value) => match value.value.as_str() {
                "inf" => format!("{}::INFINITY", value.suffix),
                "-inf" => format!("{}::NEG_INFINITY", value.suffix),
                "NaN" => format!("{}::NAN", value.suffix),
                _ => format!("{}{}", value.value, value.suffix),
            },
            Self::Bool(value) => value.to_string(),
            Self::TypeValue(name) => format!("BloodstoneValue::Type({name:?}.into())"),
            Self::NamedValue(name) => format!("_bloodstone_named_value({name:?})"),
            Self::ImplicitTypeValue(owner, name, kind, builtin) => format!(
                "_bloodstone_implicit_type_value(_bloodstone_context.clone(), {owner:?}, {}, {}, {name:?}, {builtin})",
                matches!(kind, MethodKind::Class | MethodKind::Hierarchy),
                *kind == MethodKind::Mixin
            ),
            Self::ParameterizedType(name, arguments) => format!(
                "_bloodstone_parameterized_type({name:?}, vec![{}])",
                Self::arguments_rust(arguments)
            ),
            Self::Array(values) => format!(
                "BloodstoneValue::Array(vec![{}].into())",
                Self::arguments_rust(values)
            ),
            Self::Map(entries) => format!(
                "_bloodstone_map_literal(vec![{}])",
                entries
                    .iter()
                    .map(|(key, value)| format!(
                        "({}, {})",
                        key.bloodstone_rust(),
                        value.bloodstone_rust()
                    ))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            Self::Index(receiver, index) => format!(
                "_bloodstone_index({}, {})",
                receiver.bloodstone_rust(),
                index.bloodstone_rust()
            ),
            Self::Unary(negative, value) => {
                format!("_bloodstone_unary({}, {negative})", value.bloodstone_rust())
            }
            Self::Binary(op, left, right) => format!(
                "_bloodstone_binary({}, {}, numeric::Op::{op:?})",
                left.bloodstone_rust(),
                right.bloodstone_rust()
            ),
            Self::Cast(value, target) => {
                format!("_bloodstone_cast({}, {target:?})", value.bloodstone_rust())
            }
            Self::Keyword(name, value) => format!(
                "BloodstoneValue::Keyword({name:?}, Box::new({}))",
                value.bloodstone_rust()
            ),
            Self::Variable(variable) => {
                if variable.mutable || variable.value_type == ValueType::FunctionCell {
                    format!(
                        "{{ let value = _bloodstone_{}.borrow().clone(); value }}",
                        variable.id
                    )
                } else {
                    format!("_bloodstone_{}.clone()", variable.id)
                }
            }
            Self::FunctionValue(name) => format!("_bloodstone_function_value({name:?})"),
            Self::Closure(closure) => emit_closure(&closure.borrow()),
            Self::ImplicitValue(owner, name, kind) => {
                if *kind == MethodKind::Mixin {
                    format!(
                        "_bloodstone_implicit_mixin_value(_bloodstone_context.clone(), {name:?})"
                    )
                } else {
                    format!(
                        "_bloodstone_implicit_value(_bloodstone_context.receiver.clone(), {owner:?}, {}, {name:?})",
                        matches!(kind, MethodKind::Class | MethodKind::Hierarchy)
                    )
                }
            }
            Self::Invoke(function, arguments) => format!(
                "_bloodstone_apply({}, vec![{}])",
                function.bloodstone_rust(),
                Self::arguments_rust(arguments)
            ),
            Self::ContextValue => "BloodstoneValue::Context(_bloodstone_context.clone())".into(),
            Self::Null => "BloodstoneValue::Null".into(),
            Self::SelfRef => "_bloodstone_self.clone()".into(),
            Self::ClassSelfRef => "_bloodstone_class_self.clone()".into(),
            Self::SuperRef(..) => "if _bloodstone_context.origin.is_some() { BloodstoneValue::Super(_bloodstone_context.clone()) } else { BloodstoneValue::Null }".into(),
            Self::SuperMethod(_, _, name, arguments) => {
                let arguments = Self::arguments_rust(arguments);
                let call = format!(
                    "_bloodstone_apply(_bloodstone_context_super_member(_bloodstone_context.clone(), {name:?}), vec![{arguments}])"
                );
                if matches!(name.as_str(), "$str" | "$repr") {
                    format!("_bloodstone_check_special_result({name:?}, {call})")
                } else {
                    call
                }
            }
            Self::ImplicitClassCall(name, arguments) => {
                let arguments = Self::arguments_rust(arguments);
                format!(
                    "_bloodstone_apply(_bloodstone_implicit_defined_call_value(_bloodstone_context.clone(), {name:?}), vec![{arguments}])"
                )
            }
            Self::ClassRef(name) => format!("BloodstoneValue::ClassRef({name:?})"),
            Self::Construct(name, arguments) => {
                let arguments = Self::arguments_rust(arguments);
                format!("_bloodstone_construct_{}(vec![{arguments}])", rust_identifier(name))
            }
            Self::Member(receiver, name, _) => {
                format!("_bloodstone_get_member({}, {name:?})", receiver.bloodstone_rust())
            }
            Self::Method(receiver, name, arguments) => {
                let arguments = Self::arguments_rust(arguments);
                let call = format!(
                    "_bloodstone_apply(_bloodstone_get_member({}, {name:?}), vec![{arguments}])",
                    receiver.bloodstone_rust()
                );
                if matches!(name.as_str(), "$str" | "$repr") {
                    format!("_bloodstone_check_special_result({name:?}, {call})")
                } else {
                    call
                }
            }
            Self::ImplicitCall(name, arguments) => {
                let arguments = Self::arguments_rust(arguments);
                format!("_bloodstone_apply(_bloodstone_implicit_defined_call_value(_bloodstone_context.clone(), {name:?}), vec![{arguments}])")
            }
            Self::Call(name, arguments) => {
                let arguments = Self::arguments_rust(arguments);
                format!("_bloodstone_call_function({name:?}, vec![{arguments}])")
            }
            Self::BuiltinPrint(value) => {
                let mut output = String::from("{\n");
                emit_print(&mut output, value);
                output.push_str("    BloodstoneValue::Null\n}");
                output
            }
            Self::BuiltinWrite(value) => format!(
                "_bloodstone_builtin_print(_bloodstone_empty_context(), vec![{}])",
                value.bloodstone_rust()
            ),
            Self::Concat(receiver, arguments) => {
                if arguments.is_empty() {
                    return receiver.rust();
                }
                let receiver_rust = if matches!(receiver.as_ref(), Self::Variable(_)) {
                    format!("({}).text()", receiver.rust())
                } else {
                    receiver.rust()
                };
                let mut output = format!("{{ let mut _bloodstone_result = {receiver_rust}; ");
                for argument in arguments {
                    let value = match argument.value_type() {
                        ValueType::String if matches!(argument, Self::Variable(_)) => {
                            format!("({}).text()", argument.rust())
                        }
                        ValueType::String => argument.rust(),
                        ValueType::Integer | ValueType::Float | ValueType::Bool => {
                            argument.to_string_rust()
                        }
                        ValueType::Dynamic | ValueType::FunctionCell => {
                            format!("({}).text()", argument.rust())
                        }
                        ValueType::Class => format!("({}).text()", argument.rust()),
                    };
                    output.push_str(&format!("_bloodstone_result.push_str(&{value}); "));
                }
                output.push_str("_bloodstone_result }");
                output
            }
        }
    }
}

type ScopedCall = (String, String, Vec<Option<String>>, usize, usize);

struct ClosureFrame {
    boundary: usize,
    captures: HashMap<usize, Variable>,
    captures_context: bool,
}

struct Parser<'a> {
    source: &'a str,
    offset: usize,
    line: usize,
    column: usize,
    variables: HashMap<String, Variable>,
    mutable_variables: HashSet<String>,
    functions: HashMap<String, Vec<ParameterSpec>>,
    function_values: Vec<(String, usize, usize)>,
    implicit_values: Vec<(String, String, MethodKind, usize, usize)>,
    calls: Vec<(String, Vec<Option<String>>, usize, usize)>,
    in_function: bool,
    current_method_kind: Option<MethodKind>,
    current_class: Option<String>,
    current_mixin: Option<String>,
    member_uses: Vec<(String, String, usize, usize)>,
    member_writes: Vec<(String, String, usize, usize)>,
    mixin_member_uses: Vec<(String, String, usize, usize)>,
    mixin_implicit_values: Vec<(String, String, usize, usize)>,
    mixin_member_writes: Vec<(String, String, usize, usize)>,
    mixin_super_calls: Vec<ScopedCall>,
    class_member_uses: Vec<(String, String, usize, usize)>,
    class_member_writes: Vec<(String, String, usize, usize)>,
    constructors: Vec<(String, Vec<Option<String>>, usize, usize)>,
    class_names: HashSet<String>,
    mixin_names: HashSet<String>,
    implicit_calls: Vec<ScopedCall>,
    statement_positions: Vec<(usize, usize)>,
    grouping_depth: usize,
    loop_depth: usize,
    next_variable_id: usize,
    closure_frames: Vec<ClosureFrame>,
    uses_timestamp: bool,
    uses_graphemes: bool,
}

fn invalid_member_name(name: &str) -> bool {
    matches!(
        name,
        "class"
            | "def"
            | "end"
            | "include"
            | "metaclass"
            | "mixin"
            | "return"
            | "loop"
            | "break"
            | "continue"
            | "self"
            | "super"
            | "null"
            | "true"
            | "false"
            | "var"
            | "if"
            | "elif"
            | "else"
            | "try"
            | "catch"
            | "finally"
            | "raise"
            | "as"
    )
}

fn is_literal(expression: &Expression) -> bool {
    match expression {
        Expression::Array(values) => values.iter().all(is_literal),
        Expression::Map(entries) => entries
            .iter()
            .all(|(key, value)| is_literal(key) && is_literal(value)),
        Expression::String(_)
        | Expression::Integer(_)
        | Expression::Float(_)
        | Expression::Bool(_)
        | Expression::FunctionValue(_)
        | Expression::Null => true,
        _ => false,
    }
}

impl<'a> Parser<'a> {
    fn new(source: &'a str) -> Self {
        Self {
            source,
            offset: 0,
            line: 1,
            column: 1,
            variables: HashMap::new(),
            mutable_variables: HashSet::new(),
            functions: HashMap::new(),
            function_values: Vec::new(),
            implicit_values: Vec::new(),
            calls: Vec::new(),
            in_function: false,
            current_method_kind: None,
            current_class: None,
            current_mixin: None,
            member_uses: Vec::new(),
            member_writes: Vec::new(),
            mixin_member_uses: Vec::new(),
            mixin_implicit_values: Vec::new(),
            mixin_member_writes: Vec::new(),
            mixin_super_calls: Vec::new(),
            class_member_uses: Vec::new(),
            class_member_writes: Vec::new(),
            constructors: Vec::new(),
            class_names: HashSet::new(),
            mixin_names: HashSet::new(),
            implicit_calls: Vec::new(),
            statement_positions: Vec::new(),
            grouping_depth: 0,
            loop_depth: 0,
            next_variable_id: 0,
            closure_frames: Vec::new(),
            uses_timestamp: false,
            uses_graphemes: false,
        }
    }

    fn capture_variable(&mut self, variable: Variable) {
        for frame in &mut self.closure_frames {
            if variable.id < frame.boundary {
                frame.captures.insert(variable.id, variable);
            }
        }
    }

    fn capture_context(&mut self) {
        for frame in &mut self.closure_frames {
            frame.captures_context = true;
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
        } else if ch != '\r' || self.peek() != Some('\n') {
            self.column += 1;
        }
        Some(ch)
    }

    fn skip_comment(&mut self) {
        while !matches!(self.peek(), None | Some('\n')) {
            self.advance();
        }
    }

    fn skip_enclosed_comment(&mut self) -> Result<(), Error> {
        let (line, column) = (self.line, self.column);
        self.advance();
        self.advance();
        loop {
            let remaining = &self.source[self.offset..];
            if let Some(after_close) = remaining.strip_prefix("#/") {
                let trailing = after_close.split('\n').next().unwrap();
                if trailing.chars().all(char::is_whitespace) {
                    self.advance();
                    self.advance();
                    while !matches!(self.peek(), None | Some('\n')) {
                        self.advance();
                    }
                    return Ok(());
                }
            }
            if self.advance().is_none() {
                return Err(Error {
                    line,
                    column,
                    message: "unterminated enclosed comment".into(),
                });
            }
        }
    }

    fn skip_inline_space(&mut self) -> Result<(), Error> {
        loop {
            match self.peek() {
                Some(' ' | '\t' | '\r') => {
                    self.advance();
                }
                Some('#') => self.skip_comment(),
                Some('/') if self.source[self.offset..].starts_with("/#") => {
                    self.skip_enclosed_comment()?;
                }
                _ => break,
            }
        }
        Ok(())
    }

    fn skip_space(&mut self) -> Result<(), Error> {
        loop {
            self.skip_inline_space()?;
            if self.peek() == Some('\n') {
                self.advance();
            } else {
                break;
            }
        }
        Ok(())
    }

    fn skip_expression_space(&mut self) -> Result<(), Error> {
        if self.grouping_depth > 0 {
            self.skip_space()
        } else {
            self.skip_inline_space()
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

    fn parse(&mut self, executable: bool) -> Result<Vec<Statement>, Error> {
        let mut statements = self.block(false, false)?;
        if executable {
            let entrypoint = statements.iter_mut().find(
                |statement| matches!(statement, Statement::Function { name, .. } if name == "main"),
            );
            let Some(Statement::Function {
                parameters,
                return_type,
                position,
                ..
            }) = entrypoint
            else {
                return Err(Error {
                    line: 1,
                    column: 1,
                    message: "executable requires a top-level 'main' function".into(),
                });
            };
            if *parameters != 0 {
                return Err(Error {
                    line: position.0,
                    column: position.1,
                    message: "entrypoint 'main' must take no arguments".into(),
                });
            }
            if return_type.as_deref().is_some_and(|ty| ty != "null_type") {
                return Err(Error {
                    line: position.0,
                    column: position.1,
                    message: "entrypoint 'main' must return null".into(),
                });
            }
            *return_type = Some("null_type".into());
        }
        let mut mixin_fields = HashMap::new();
        {
            let classes = class_map(&statements);
            let mixins = mixin_map(&statements);
            let class_definitions: Vec<&Class> = classes.values().copied().collect();
            for class in &class_definitions {
                if let Some(parent) = &class.parent {
                    if is_builtin_type(parent) && !is_builtin_exception_type(parent) {
                        return Err(Error {
                            line: class.position.0,
                            column: class.position.1,
                            message: format!(
                                "class '{}' cannot inherit from built-in type '{parent}'",
                                class.name
                            ),
                        });
                    }
                    if !classes.contains_key(parent) && !is_builtin_exception_type(parent) {
                        return Err(Error {
                            line: class.position.0,
                            column: class.position.1,
                            message: format!(
                                "undefined parent class '{parent}' for '{}'",
                                class.name
                            ),
                        });
                    }
                }
            }
            for class in &class_definitions {
                let mut seen = HashSet::new();
                let mut current = Some(class.name.as_str());
                while let Some(name) = current {
                    if !seen.insert(name) {
                        return Err(Error {
                            line: class.position.0,
                            column: class.position.1,
                            message: format!("inheritance cycle involving class '{name}'"),
                        });
                    }
                    current = classes
                        .get(name)
                        .and_then(|definition| definition.parent.as_deref());
                }
            }
            validate_mixin_includes(&classes, &mixins)?;
            let mut cache = HashMap::new();
            for class in &class_definitions {
                let fields =
                    resolve_class_fields(&class.name, &classes, &mixins, false, &mut cache)?;
                let class_fields =
                    resolve_class_fields(&class.name, &classes, &mixins, true, &mut cache)?;
                mixin_fields.insert(
                    class.name.clone(),
                    (fields.local_fields, class_fields.local_fields),
                );
            }
        }
        for statement in &mut statements {
            if let Statement::Class(class) = statement {
                if let Some((fields, class_fields)) = mixin_fields.remove(&class.name) {
                    class.fields.extend(fields);
                    class.class_fields.extend(class_fields);
                }
            }
        }
        let classes = class_map(&statements);
        let mixins = mixin_map(&statements);
        for class in classes.values() {
            if find_class_method(&classes, &mixins, &class.name, "new").is_some()
                || find_class_side_method(&classes, &mixins, &class.name, "new").is_some()
                || find_class_member(&classes, &class.name, "new").is_some()
                || find_hierarchy_member(&classes, &class.name, "new").is_some()
            {
                return Err(Error {
                    line: class.position.0,
                    column: class.position.1,
                    message: format!(
                        "member 'new' conflicts with constructor of '{}'",
                        class.name
                    ),
                });
            }
            for owner in class_chain(&classes, &class.name) {
                for field in &owner.fields {
                    if find_class_method(&classes, &mixins, &class.name, &field.name).is_some() {
                        return Err(Error {
                            line: field.position.0,
                            column: field.position.1,
                            message: format!(
                                "member '{}' conflicts with a method of '{}'",
                                field.name, class.name
                            ),
                        });
                    }
                }
                for field in &owner.class_fields {
                    if find_hierarchy_member(&classes, &class.name, &field.name).is_some() {
                        return Err(Error {
                            line: field.position.0,
                            column: field.position.1,
                            message: format!(
                                "class member '{}' conflicts with a hierarchy member of '{}'",
                                field.name, class.name
                            ),
                        });
                    }
                }
            }
            let class_side_chain = class_side_method_chain(&classes, &mixins, &class.name);
            for entry in instance_method_chain(&classes, &mixins, &class.name) {
                if let Some(name) = method_name(entry.method) {
                    if find_class_side_method(&classes, &mixins, &class.name, name).is_some()
                        || find_class_member(&classes, &class.name, name).is_some()
                        || find_hierarchy_member(&classes, &class.name, name).is_some()
                    {
                        return Err(Error {
                            line: class.position.0,
                            column: class.position.1,
                            message: format!(
                                "instance method '{name}' conflicts with a class member of '{}'",
                                class.name
                            ),
                        });
                    }
                }
            }
            for entry in &class_side_chain {
                if let Some(name) = method_name(entry.method) {
                    if find_class_member(&classes, &class.name, name).is_some()
                        || find_hierarchy_member(&classes, &class.name, name).is_some()
                        || (entry.kind == MethodKind::Hierarchy
                            && class_side_chain.iter().any(|other| {
                                other.kind != MethodKind::Hierarchy
                                    && method_name(other.method) == Some(name)
                            }))
                    {
                        return Err(Error {
                            line: class.position.0,
                            column: class.position.1,
                            message: format!(
                                "class method '{name}' conflicts with a class member of '{}'",
                                class.name
                            ),
                        });
                    }
                }
            }
        }
        for (class, name, line, column) in &self.member_uses {
            let definition = classes
                .get(class.as_str())
                .expect("method belongs to a class");
            if find_class_field(&classes, &definition.name, name).is_none()
                && find_class_method(&classes, &mixins, &definition.name, name).is_none()
                && !(name == "message" && inherits_standard_exception(&classes, &definition.name))
            {
                return Err(Error {
                    line: *line,
                    column: *column,
                    message: format!("undefined member '{name}' for {class}"),
                });
            }
        }
        for (class, name, line, column) in &self.member_writes {
            let definition = classes
                .get(class.as_str())
                .expect("method belongs to a class");
            if !find_class_field(&classes, &definition.name, name)
                .is_some_and(|(_, field)| field.mutable)
            {
                return Err(Error {
                    line: *line,
                    column: *column,
                    message: format!("cannot assign to immutable member '{name}' of {class}"),
                });
            }
        }
        for (class, name, line, column) in &self.class_member_uses {
            if find_class_member(&classes, class, name).is_none()
                && find_hierarchy_member(&classes, class, name).is_none()
                && find_class_method(&classes, &mixins, class, name).is_none()
                && find_class_side_method(&classes, &mixins, class, name).is_none()
                && name != "new"
            {
                return Err(Error {
                    line: *line,
                    column: *column,
                    message: format!("undefined class member '{name}' for {class}"),
                });
            }
        }
        for (class, name, kind, line, column) in &self.implicit_values {
            let member = if matches!(kind, MethodKind::Class | MethodKind::Hierarchy) {
                find_class_member(&classes, class, name).is_some()
                    || find_hierarchy_member(&classes, class, name).is_some()
                    || find_class_method(&classes, &mixins, class, name).is_some()
                    || find_class_side_method(&classes, &mixins, class, name).is_some()
            } else {
                find_class_field(&classes, class, name).is_some()
                    || find_class_method(&classes, &mixins, class, name).is_some()
            };
            if !member
                && !(name == "message" && inherits_standard_exception(&classes, class))
                && !matches!(name.as_str(), "println" | "print")
                && !self.functions.contains_key(name)
                && !classes.contains_key(name.as_str())
                && !mixins.contains_key(name.as_str())
            {
                return Err(Error {
                    line: *line,
                    column: *column,
                    message: format!("undefined member '{name}' for {class}"),
                });
            }
        }
        for (class, name, line, column) in &self.class_member_writes {
            let member = find_class_member(&classes, class, name)
                .or_else(|| find_hierarchy_member(&classes, class, name));
            if !member.is_some_and(|(_, field)| field.mutable) {
                return Err(Error {
                    line: *line,
                    column: *column,
                    message: format!("cannot assign to immutable class member '{name}' of {class}"),
                });
            }
        }
        for class in classes.values() {
            for (class_side, includes) in [
                (false, class.includes.as_slice()),
                (true, class.class_includes.as_slice()),
            ] {
                let mut seen = HashSet::new();
                for mixin in included_mixins(&mixins, includes, &mut seen) {
                    for (owner, name, line, column) in &self.mixin_implicit_values {
                        if owner != &mixin.name
                            || matches!(name.as_str(), "println" | "print")
                            || self.functions.contains_key(name)
                            || classes.contains_key(name.as_str())
                            || mixins.contains_key(name.as_str())
                        {
                            continue;
                        }
                        let member_exists = if class_side {
                            find_class_member(&classes, &class.name, name).is_some()
                                || find_hierarchy_member(&classes, &class.name, name).is_some()
                                || find_class_method(&classes, &mixins, &class.name, name).is_some()
                                || find_class_side_method(&classes, &mixins, &class.name, name)
                                    .is_some()
                        } else {
                            find_class_field(&classes, &class.name, name).is_some()
                                || find_class_method(&classes, &mixins, &class.name, name).is_some()
                        };
                        if !member_exists {
                            return Err(Error {
                                line: *line,
                                column: *column,
                                message: format!(
                                    "undefined member '{name}' for mixin '{}' included in class '{}'",
                                    mixin.name, class.name
                                ),
                            });
                        }
                    }
                    for (owner, name, line, column) in &self.mixin_member_uses {
                        if owner != &mixin.name {
                            continue;
                        }
                        let member_exists = if class_side {
                            find_class_member(&classes, &class.name, name).is_some()
                                || find_hierarchy_member(&classes, &class.name, name).is_some()
                                || find_class_method(&classes, &mixins, &class.name, name).is_some()
                                || find_class_side_method(&classes, &mixins, &class.name, name)
                                    .is_some()
                        } else {
                            find_class_field(&classes, &class.name, name).is_some()
                                || find_class_method(&classes, &mixins, &class.name, name).is_some()
                        };
                        if !member_exists {
                            return Err(Error {
                                line: *line,
                                column: *column,
                                message: format!(
                                    "undefined member '{name}' for mixin '{}' included in class '{}'",
                                    mixin.name, class.name
                                ),
                            });
                        }
                    }
                    for (owner, name, line, column) in &self.mixin_member_writes {
                        if owner != &mixin.name {
                            continue;
                        }
                        let member = if class_side {
                            find_class_member(&classes, &class.name, name)
                                .or_else(|| find_hierarchy_member(&classes, &class.name, name))
                                .map(|(_, field)| field)
                        } else {
                            find_class_field(&classes, &class.name, name).map(|(_, field)| field)
                        };
                        if !member.is_some_and(|field| field.mutable) {
                            return Err(Error {
                                line: *line,
                                column: *column,
                                message: format!(
                                    "cannot assign to immutable member '{name}' used by mixin '{}' in class '{}'",
                                    mixin.name, class.name
                                ),
                            });
                        }
                    }
                }
            }
        }
        for class in classes.values() {
            for (scope, includes) in [
                ("instance", class.includes.as_slice()),
                ("class", class.class_includes.as_slice()),
            ] {
                let mut seen = HashSet::new();
                for mixin in included_mixins(&mixins, includes, &mut seen) {
                    let chain = if scope == "instance" {
                        instance_method_chain(&classes, &mixins, &class.name)
                    } else {
                        class_side_method_chain(&classes, &mixins, &class.name)
                    };
                    let Some(index) = chain.iter().position(|entry| {
                        entry.kind == MethodKind::Mixin && entry.owner == mixin.name
                    }) else {
                        continue;
                    };
                    for (owner, name, names, line, column) in &self.mixin_super_calls {
                        if owner != &mixin.name {
                            continue;
                        }
                        let target = chain
                            .iter()
                            .skip(index + 1)
                            .find(|entry| method_name(entry.method) == Some(name));
                        let Some(target) = target else {
                            return Err(Error {
                                line: *line,
                                column: *column,
                                message: format!(
                                    "undefined superclass method '{name}' after mixin '{}'",
                                    mixin.name
                                ),
                            });
                        };
                        let Statement::Function {
                            parameter_specs, ..
                        } = target.method
                        else {
                            unreachable!();
                        };
                        check_call(
                            parameter_specs,
                            names,
                            &format!("superclass method '{name}'"),
                            "",
                        )
                        .map_err(|message| Error {
                            line: *line,
                            column: *column,
                            message,
                        })?;
                    }
                }
            }
        }
        let direct_constructors = self.calls.iter().filter(|(name, names, _, _)| {
            !self.functions.contains_key(name)
                && classes.contains_key(name.as_str())
                && !names.iter().any(|name| name.as_deref() == Some("$context"))
        });
        for (name, names, line, column) in self.constructors.iter().chain(direct_constructors) {
            let class = classes.get(name.as_str()).ok_or_else(|| Error {
                line: *line,
                column: *column,
                message: format!("undefined class '{name}'"),
            })?;
            let specs = find_class_method(&classes, &mixins, &class.name, "init")
                .and_then(|entry| match entry.method {
                    Statement::Function {
                        parameter_specs, ..
                    } => Some(parameter_specs.clone()),
                    _ => None,
                })
                .unwrap_or_else(|| {
                    if inherits_standard_exception(&classes, &class.name) {
                        vec![ParameterSpec {
                            name: "message".into(),
                            default: None,
                            keyword_only: false,
                            variadic: false,
                            mutable: false,
                            callback: false,
                            id: usize::MAX,
                        }]
                    } else {
                        Vec::new()
                    }
                });
            check_call(&specs, names, &format!("class '{name}'"), "constructor ").map_err(
                |message| Error {
                    line: *line,
                    column: *column,
                    message,
                },
            )?;
        }
        for (class, name, names, line, column) in &self.implicit_calls {
            let definition = classes
                .get(class.as_str())
                .expect("method belongs to a class");
            if find_class_field(&classes, &definition.name, name).is_some() {
                continue;
            }
            if find_class_method(&classes, &mixins, &definition.name, name).is_none()
                && !self.functions.contains_key(name)
                && (classes.contains_key(name.as_str())
                    || is_builtin_exception_type(name)
                    || matches!(name.as_str(), "exception" | "progression"))
            {
                continue;
            }
            let specs = find_class_method(&classes, &mixins, &definition.name, name)
                .and_then(|entry| match entry.method {
                    Statement::Function {
                        parameter_specs, ..
                    } => Some(parameter_specs.as_slice()),
                    _ => None,
                })
                .or_else(|| self.functions.get(name).map(Vec::as_slice))
                .ok_or_else(|| Error {
                    line: *line,
                    column: *column,
                    message: format!("undefined function or method '{name}'"),
                })?;
            let overridden = classes.values().any(|candidate| {
                candidate.name != definition.name
                    && class_chain(&classes, &candidate.name)
                        .iter()
                        .any(|ancestor| ancestor.name == definition.name)
                    && find_class_method(&classes, &mixins, &candidate.name, name).is_some_and(
                        |entry| {
                            matches!(entry.method, Statement::Function { parameter_specs, .. }
                                if parameter_specs.as_slice() != specs)
                        },
                    )
            });
            if !overridden {
                check_call(specs, names, &format!("function or method '{name}'"), "").map_err(
                    |message| Error {
                        line: *line,
                        column: *column,
                        message,
                    },
                )?;
            }
        }
        for (name, names, line, column) in &self.calls {
            let Some(specs) = self.functions.get(name) else {
                if classes.contains_key(name.as_str())
                    || is_builtin_exception_type(name)
                    || matches!(name.as_str(), "exception" | "progression")
                {
                    continue;
                }
                return Err(Error {
                    line: *line,
                    column: *column,
                    message: format!("undefined function '{name}'"),
                });
            };
            let names: Vec<_> = names
                .iter()
                .filter(|name| name.as_deref() != Some("$context"))
                .cloned()
                .collect();
            check_call(specs, &names, &format!("function '{name}'"), "").map_err(|message| {
                Error {
                    line: *line,
                    column: *column,
                    message,
                }
            })?;
        }
        for (name, line, column) in &self.function_values {
            if !matches!(name.as_str(), "println" | "print") && !self.functions.contains_key(name) {
                return Err(Error {
                    line: *line,
                    column: *column,
                    message: format!("undefined variable '{name}'"),
                });
            }
        }
        typecheck::check(&mut statements, &self.statement_positions)?;
        Ok(statements)
    }

    fn block(&mut self, in_function: bool, braced: bool) -> Result<Vec<Statement>, Error> {
        let mut statements = Vec::new();
        loop {
            self.skip_space()?;
            while self.peek() == Some(';') {
                self.advance();
                self.skip_space()?;
            }
            if self.peek().is_none() {
                return if in_function {
                    Err(self.error(if braced {
                        "expected '}' to close function"
                    } else {
                        "expected 'end' to close function"
                    }))
                } else {
                    Ok(statements)
                };
            }
            if braced && self.peek() == Some('}') {
                self.advance();
                return Ok(statements);
            }
            if self.at_keyword("end") {
                if !in_function || braced {
                    return Err(self.error("unexpected 'end'"));
                }
                for _ in 0..3 {
                    self.advance();
                }
                return Ok(statements);
            }

            statements.push(self.statement()?);
            self.skip_inline_space()?;
            if !matches!(self.peek(), None | Some('\n' | ';'))
                && !(braced && self.peek() == Some('}'))
            {
                return Err(self.error("expected a newline or ';' after the statement"));
            }
        }
    }

    fn at_keyword(&self, keyword: &str) -> bool {
        self.source[self.offset..]
            .strip_prefix(keyword)
            .is_some_and(|rest| {
                rest.starts_with("!=")
                    || !matches!(rest.chars().next(), Some(c) if c.is_ascii_alphanumeric() || matches!(c, '_' | '?' | '!'))
            })
    }

    fn conditional_separator(&mut self) -> Result<(), Error> {
        self.skip_inline_space()?;
        if self.peek() == Some('\n') {
            self.advance();
            Ok(())
        } else if self.peek() == Some(';') {
            self.advance();
            self.skip_inline_space()?;
            Ok(())
        } else {
            Err(self.error("expected a newline or ';' after conditional header"))
        }
    }

    fn loop_body(&mut self) -> Result<Vec<Statement>, Error> {
        let mut statements = Vec::new();
        loop {
            self.skip_space()?;
            while self.peek() == Some(';') {
                self.advance();
                self.skip_space()?;
            }
            if self.at_keyword("end") {
                for _ in 0..3 {
                    self.advance();
                }
                return Ok(statements);
            }
            if self.peek().is_none() {
                return Err(self.error("expected 'end' to close loop"));
            }
            statements.push(self.statement()?);
            self.skip_inline_space()?;
            if !matches!(self.peek(), None | Some('\n' | ';')) {
                return Err(self.error("expected a newline or ';' after the statement"));
            }
        }
    }

    fn loop_statement(&mut self) -> Result<Statement, Error> {
        self.skip_inline_space()?;
        if self.peek() == Some('\n') {
            self.advance();
        } else if self.peek() == Some(';') {
            self.advance();
            self.skip_inline_space()?;
        } else {
            return Err(self.error("expected a newline or ';' after loop header"));
        }
        self.loop_depth += 1;
        let body = self.loop_body();
        self.loop_depth -= 1;
        Ok(Statement::Loop { body: body? })
    }

    fn conditional_block(&mut self) -> Result<(Vec<Statement>, ConditionalDelimiter), Error> {
        let mut statements = Vec::new();
        loop {
            self.skip_space()?;
            while self.peek() == Some(';') {
                self.advance();
                self.skip_space()?;
            }
            if self.at_keyword("elif") {
                return Ok((statements, ConditionalDelimiter::Elif));
            }
            if self.at_keyword("else") {
                return Ok((statements, ConditionalDelimiter::Else));
            }
            if self.at_keyword("end") {
                return Ok((statements, ConditionalDelimiter::End));
            }
            if self.peek().is_none() {
                return Err(self.error("expected 'end' to close conditional"));
            }
            statements.push(self.statement()?);
            self.skip_inline_space()?;
            if !matches!(self.peek(), None | Some('\n' | ';')) {
                return Err(self.error("expected a newline or ';' after the statement"));
            }
        }
    }

    fn conditional(&mut self) -> Result<Statement, Error> {
        self.skip_inline_space()?;
        let condition = self.expression()?;
        self.conditional_separator()?;

        let (then_body, delimiter) = self.conditional_block()?;
        let mut elifs = Vec::new();
        let mut delimiter = delimiter;
        let mut else_body = Vec::new();

        while matches!(delimiter, ConditionalDelimiter::Elif) {
            for _ in 0..4 {
                self.advance();
            }
            self.skip_inline_space()?;
            let elif_condition = self.expression()?;
            self.conditional_separator()?;
            let (body, next_delimiter) = self.conditional_block()?;
            elifs.push((elif_condition, body));
            delimiter = next_delimiter;
        }

        if matches!(delimiter, ConditionalDelimiter::Else) {
            for _ in 0..4 {
                self.advance();
            }
            self.conditional_separator()?;
            let (body, next_delimiter) = self.conditional_block()?;
            else_body = body;
            delimiter = next_delimiter;
        }

        if !matches!(delimiter, ConditionalDelimiter::End) {
            return Err(self.error("expected 'end' to close conditional"));
        }
        for _ in 0..3 {
            self.advance();
        }
        Ok(Statement::Conditional {
            condition,
            then_body,
            elifs,
            else_body,
        })
    }

    fn try_block(&mut self) -> Result<(Vec<Statement>, TryDelimiter), Error> {
        let mut statements = Vec::new();
        loop {
            self.skip_space()?;
            while self.peek() == Some(';') {
                self.advance();
                self.skip_space()?;
            }
            if self.at_keyword("catch") {
                return Ok((statements, TryDelimiter::Catch));
            }
            if self.at_keyword("else") {
                return Ok((statements, TryDelimiter::Else));
            }
            if self.at_keyword("finally") {
                return Ok((statements, TryDelimiter::Finally));
            }
            if self.at_keyword("end") {
                return Ok((statements, TryDelimiter::End));
            }
            if self.peek().is_none() {
                return Err(self.error("expected 'end' to close try statement"));
            }
            statements.push(self.statement()?);
            self.skip_inline_space()?;
            if !matches!(self.peek(), None | Some('\n' | ';')) {
                return Err(self.error("expected a newline or ';' after the statement"));
            }
        }
    }

    fn try_statement(&mut self) -> Result<Statement, Error> {
        self.conditional_separator()?;
        let (body, mut delimiter) = self.try_block()?;
        let mut catches = Vec::new();
        let mut else_body = Vec::new();
        let mut finally_body = Vec::new();
        let mut has_finally = false;

        while matches!(delimiter, TryDelimiter::Catch) {
            for _ in 0..5 {
                self.advance();
            }
            self.skip_inline_space()?;
            let selector = self.postfix()?;
            self.skip_inline_space()?;
            let variable = if self.at_keyword("as") {
                self.advance();
                self.advance();
                self.skip_inline_space()?;
                let name = self.identifier()?.to_owned();
                if matches!(
                    name.as_str(),
                    "null" | "self" | "super" | "true" | "false" | "var"
                ) {
                    return Err(self.error(format!("cannot declare catch variable '{name}'")));
                }
                let variable = Variable {
                    id: self.next_variable_id,
                    value_type: ValueType::Dynamic,
                    mutable: false,
                };
                self.next_variable_id += 1;
                let previous_variable = self.variables.insert(name.clone(), variable);
                let was_mutable = self.mutable_variables.remove(&name);
                self.conditional_separator()?;
                let (catch_body, next_delimiter) = self.try_block()?;
                catches.push(CatchClause {
                    selector,
                    variable: Some(variable),
                    body: catch_body,
                });
                if let Some(previous) = previous_variable {
                    self.variables.insert(name.clone(), previous);
                } else {
                    self.variables.remove(&name);
                }
                if was_mutable {
                    self.mutable_variables.insert(name);
                }
                delimiter = next_delimiter;
                continue;
            } else {
                self.conditional_separator()?;
                None
            };
            let (catch_body, next_delimiter) = self.try_block()?;
            catches.push(CatchClause {
                selector,
                variable,
                body: catch_body,
            });
            delimiter = next_delimiter;
        }

        if matches!(delimiter, TryDelimiter::Else) {
            if catches.is_empty() {
                return Err(self.error("'else' requires at least one catch clause"));
            }
            for _ in 0..4 {
                self.advance();
            }
            self.conditional_separator()?;
            let (body, next_delimiter) = self.try_block()?;
            else_body = body;
            delimiter = next_delimiter;
        }

        if matches!(delimiter, TryDelimiter::Finally) {
            has_finally = true;
            for _ in 0..7 {
                self.advance();
            }
            self.conditional_separator()?;
            let (body, next_delimiter) = self.try_block()?;
            finally_body = body;
            delimiter = next_delimiter;
        }

        if !matches!(delimiter, TryDelimiter::End) {
            return Err(self.error("expected 'end' to close try statement"));
        }
        if catches.is_empty() && !has_finally {
            return Err(self.error("try statement requires a catch or finally clause"));
        }
        for _ in 0..3 {
            self.advance();
        }
        Ok(Statement::Try {
            body,
            catches,
            else_body,
            finally_body,
        })
    }

    fn statement(&mut self) -> Result<Statement, Error> {
        let position = (self.line, self.column);
        let position_index = self.statement_positions.len();
        self.statement_positions.push(position);
        let variables = self.variables.clone();
        let mutable_variables = self.mutable_variables.clone();
        let statement = self.statement_core()?;
        self.skip_inline_space()?;
        if !self.at_keyword("if") {
            return Ok(statement);
        }
        if !self.in_function {
            return Err(self.error("postfix 'if' is only allowed inside a function"));
        }

        let after_variables = std::mem::replace(&mut self.variables, variables);
        let after_mutable_variables =
            std::mem::replace(&mut self.mutable_variables, mutable_variables);
        let condition = (|| {
            self.advance();
            self.advance();
            self.skip_inline_space()?;
            self.expression()
        })();
        self.variables = after_variables;
        self.mutable_variables = after_mutable_variables;
        let condition = condition?;
        self.statement_positions
            .insert(position_index + 1, position);
        Ok(Statement::PostfixIf {
            statement: Box::new(statement),
            condition,
        })
    }

    fn statement_core(&mut self) -> Result<Statement, Error> {
        if !self.in_function
            && !self.at_keyword("def")
            && !self.at_keyword("class")
            && !self.at_keyword("mixin")
        {
            return Err(self.error(
                "module scope only allows function, class, and mixin declarations; executable statements must be inside a function",
            ));
        }
        if self.at_keyword("if") {
            for _ in 0..2 {
                self.advance();
            }
            return self.conditional();
        }
        if self.at_keyword("loop") {
            for _ in 0..4 {
                self.advance();
            }
            return self.loop_statement();
        }
        if self.at_keyword("break") {
            for _ in 0..5 {
                self.advance();
            }
            if self.loop_depth == 0 {
                return Err(self.error("'break' is only allowed inside a loop"));
            }
            return Ok(Statement::Break);
        }
        if self.at_keyword("continue") {
            for _ in 0..8 {
                self.advance();
            }
            if self.loop_depth == 0 {
                return Err(self.error("'continue' is only allowed inside a loop"));
            }
            return Ok(Statement::Continue);
        }
        if self.at_keyword("try") {
            for _ in 0..3 {
                self.advance();
            }
            return self.try_statement();
        }
        if self.at_keyword("raise") {
            for _ in 0..5 {
                self.advance();
            }
            self.skip_inline_space()?;
            return Ok(Statement::Raise(self.expression()?));
        }
        if self.at_keyword("class") {
            if self.in_function {
                return Err(self.error("nested class definitions are not supported"));
            }
            for _ in 0..5 {
                self.advance();
            }
            return self.class();
        }
        if self.at_keyword("mixin") {
            if self.in_function || self.current_class.is_some() {
                return Err(self.error("nested mixin definitions are not supported"));
            }
            for _ in 0..5 {
                self.advance();
            }
            return self.mixin();
        }
        if self.at_keyword("def") {
            for _ in 0..3 {
                self.advance();
            }
            if self.in_function {
                let (_, value) = self.closure()?;
                return Ok(Statement::Expression(value));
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
            self.skip_inline_space()?;
            let value = if matches!(self.peek(), None | Some('\n' | ';' | '}')) {
                None
            } else {
                Some(self.expression()?)
            };
            return Ok(Statement::Return(value));
        }
        if self.source[self.offset..].starts_with("$_") {
            self.advance();
            self.advance();
            self.skip_inline_space()?;
            self.expect('=')?;
            self.skip_space()?;
            return Ok(Statement::Discard(self.expression()?));
        }
        if self.at_keyword("var") {
            for _ in 0..3 {
                self.advance();
            }
            self.skip_inline_space()?;
            let name = self.identifier()?.to_owned();
            if matches!(
                name.as_str(),
                "null"
                    | "self"
                    | "super"
                    | "include"
                    | "metaclass"
                    | "mixin"
                    | "true"
                    | "false"
                    | "var"
                    | "if"
                    | "elif"
                    | "else"
                    | "loop"
                    | "break"
                    | "continue"
            ) {
                return Err(self.error(format!("cannot declare variable '{name}'")));
            }
            if self.variables.contains_key(&name) {
                return Err(self.error(format!("variable '{name}' is already defined")));
            }
            self.skip_inline_space()?;
            let annotation = self.type_annotation()?;
            self.expect('=')?;
            self.skip_space()?;
            let value = self.expression()?;
            let variable = Variable {
                id: self.next_variable_id,
                value_type: ValueType::Dynamic,
                mutable: true,
            };
            self.next_variable_id += 1;
            self.variables.insert(name.clone(), variable);
            self.mutable_variables.insert(name);
            return Ok(Statement::Assign {
                variable: variable.id,
                value,
                declaration: true,
                mutable: true,
                annotation,
            });
        }
        if matches!(self.peek(), Some(c) if c.is_ascii_alphabetic() || c == '_') {
            let position = (self.offset, self.line, self.column);
            let name = self.identifier()?;
            self.skip_space()?;
            if self.peek() == Some('=')
                || (self.peek() == Some(':') && !self.source[self.offset..].starts_with("::"))
            {
                if matches!(
                    name,
                    "null"
                        | "self"
                        | "super"
                        | "include"
                        | "metaclass"
                        | "mixin"
                        | "true"
                        | "false"
                        | "if"
                        | "elif"
                        | "else"
                        | "loop"
                        | "break"
                        | "continue"
                ) {
                    return Err(self.error(format!("cannot assign to '{name}'")));
                }
                let annotation = self.type_annotation()?;
                self.expect('=')?;
                self.skip_space()?;
                let value = self.expression()?;
                let (variable, declaration) = if let Some(variable) = self.variables.get_mut(name) {
                    if annotation.is_some() {
                        return Err(Error {
                            line: position.1,
                            column: position.2,
                            message: "type annotations are only allowed on declarations".into(),
                        });
                    }
                    if !self.mutable_variables.contains(name) {
                        return Err(Error {
                            line: position.1,
                            column: position.2,
                            message: format!(
                                "cannot reassign immutable variable '{name}'; declare it with 'var'"
                            ),
                        });
                    }
                    variable.value_type = ValueType::Dynamic;
                    let variable = *variable;
                    self.capture_variable(variable);
                    (variable, false)
                } else {
                    let variable = Variable {
                        id: self.next_variable_id,
                        value_type: if annotation.as_deref() == Some("any") {
                            ValueType::Dynamic
                        } else {
                            value.value_type()
                        },
                        mutable: false,
                    };
                    self.next_variable_id += 1;
                    self.variables.insert(name.to_owned(), variable);
                    (variable, true)
                };
                return Ok(Statement::Assign {
                    variable: variable.id,
                    value,
                    declaration,
                    mutable: variable.mutable,
                    annotation,
                });
            }
            (self.offset, self.line, self.column) = position;
        }
        let position = (self.line, self.column);
        let expression = self.expression()?;
        if self.peek() == Some('=') {
            if let Expression::Member(receiver, name, via_at) = expression {
                if self.in_function
                    && self.current_mixin.is_none()
                    && matches!(*receiver, Expression::SelfRef)
                    && !via_at
                {
                    return Err(
                        self.error(format!("use '@{name}' to assign to an instance member"))
                    );
                }
                let class_receiver = match receiver.as_ref() {
                    Expression::ClassRef(class) => Some(class.clone()),
                    Expression::ClassSelfRef => self.current_class.clone(),
                    _ => None,
                };
                self.advance();
                self.skip_space()?;
                let value = self.expression()?;
                if let Some(class) = class_receiver {
                    self.class_member_writes
                        .push((class, name.clone(), position.0, position.1));
                }
                if self.in_function && matches!(*receiver, Expression::SelfRef) {
                    if let Some(class) = &self.current_class {
                        self.member_writes.push((
                            class.clone(),
                            name.clone(),
                            position.0,
                            position.1,
                        ));
                    } else if let Some(mixin) = &self.current_mixin {
                        self.mixin_member_writes.push((
                            mixin.clone(),
                            name.clone(),
                            position.0,
                            position.1,
                        ));
                    }
                }
                return Ok(Statement::SetMember {
                    receiver: *receiver,
                    name,
                    value,
                });
            }
            if let Expression::Index(receiver, index) = expression {
                self.advance();
                self.skip_space()?;
                let value = self.expression()?;
                return Ok(Statement::SetIndex {
                    receiver: *receiver,
                    index: *index,
                    value,
                });
            }
            return Err(self.error("invalid assignment target"));
        }
        if let Expression::BuiltinPrint(value) = expression {
            Ok(Statement::Print(*value))
        } else {
            Ok(Statement::Expression(expression))
        }
    }

    fn class(&mut self) -> Result<Statement, Error> {
        self.skip_inline_space()?;
        let position = (self.line, self.column);
        let name = self.identifier()?.to_owned();
        if !matches!(name.chars().next(), Some('A'..='Z')) {
            return Err(self.error("class names must start with an uppercase ASCII letter"));
        }
        if self.mixin_names.contains(&name) || !self.class_names.insert(name.clone()) {
            return Err(self.error(format!("class '{name}' is already defined")));
        }
        self.skip_inline_space()?;
        let parent = if self.peek() == Some('<') {
            self.advance();
            self.skip_inline_space()?;
            Some(if self.source[self.offset..].starts_with("std::") {
                self.standard_type_name()?
            } else {
                canonical_builtin_type(self.identifier()?).to_owned()
            })
        } else {
            None
        };
        self.skip_inline_space()?;
        if !matches!(self.peek(), Some('\n' | ';')) {
            return Err(self.error("expected a newline or ';' after class header"));
        }
        self.current_class = Some(name.clone());
        let mut fields: Vec<Member> = Vec::new();
        let mut class_fields = Vec::new();
        let mut hierarchy_fields = Vec::new();
        let mut methods = Vec::new();
        let mut includes = Vec::new();
        let mut class_includes = Vec::new();
        let mut has_metaclass_block = false;
        loop {
            self.skip_space()?;
            while self.peek() == Some(';') {
                self.advance();
                self.skip_space()?;
            }
            if self.peek().is_none() {
                return Err(self.error("expected 'end' to close class"));
            }
            if self.at_keyword("end") {
                for _ in 0..3 {
                    self.advance();
                }
                break;
            }
            if self.at_keyword("metaclass") {
                if has_metaclass_block {
                    return Err(self.error("a class can only define one metaclass block"));
                }
                has_metaclass_block = true;
                self.metaclass_body(
                    &mut class_fields,
                    &mut hierarchy_fields,
                    &mut methods,
                    &mut class_includes,
                )?;
                continue;
            }
            if self.at_keyword("include") {
                includes.push(self.mixin_include()?);
                self.require_line_end("class include")?;
                continue;
            }
            if self.at_keyword("def") {
                self.statement_positions.push((self.line, self.column));
                for _ in 0..3 {
                    self.advance();
                }
                let old_kind = self.current_method_kind.replace(MethodKind::Instance);
                let method_result = self.function();
                self.current_method_kind = old_kind;
                let method = method_result?;
                if let Statement::Function {
                    name, method_kind, ..
                } = &method
                {
                    if methods.iter().any(|item| matches!(item, Statement::Function { name: existing, method_kind: existing_kind, .. } if existing == name && existing_kind == method_kind)) {
                                return Err(self.error(format!("method '{}' is already defined", display_method_name(name))));
                    }
                }
                methods.push(method);
            } else {
                let mutable = if self.at_keyword("var") {
                    for _ in 0..3 {
                        self.advance();
                    }
                    self.skip_inline_space()?;
                    true
                } else {
                    false
                };
                let position = (self.line, self.column);
                let field = self.identifier()?.to_owned();
                if matches!(
                    field.as_str(),
                    "class"
                        | "def"
                        | "end"
                        | "include"
                        | "metaclass"
                        | "mixin"
                        | "return"
                        | "self"
                        | "super"
                        | "null"
                        | "true"
                        | "false"
                        | "var"
                        | "if"
                        | "elif"
                        | "else"
                ) {
                    return Err(self.error(format!("invalid member name '{field}'")));
                }
                if fields.iter().any(|existing| existing.name == field) {
                    return Err(self.error(format!("member '{field}' is already defined")));
                }
                self.skip_inline_space()?;
                let annotation = self.type_annotation()?;
                self.expect('=')?;
                self.skip_space()?;
                let value = self.primary()?;
                if !is_literal(&value) {
                    return Err(self.error("class member defaults must be literals"));
                }
                fields.push(Member {
                    name: field,
                    default: value,
                    mutable,
                    annotation,
                    position,
                });
            }
            self.skip_inline_space()?;
            if !matches!(self.peek(), Some('\n' | ';')) {
                return Err(self.error("expected a newline or ';' after class member"));
            }
        }
        self.current_class = None;
        Ok(Statement::Class(Class {
            name,
            parent,
            position,
            fields,
            class_fields,
            hierarchy_fields,
            methods,
            includes,
            class_includes,
        }))
    }

    fn mixin(&mut self) -> Result<Statement, Error> {
        self.skip_inline_space()?;
        let position = (self.line, self.column);
        let name = self.identifier()?.to_owned();
        if !matches!(name.chars().next(), Some('A'..='Z')) {
            return Err(self.error("mixin names must start with an uppercase ASCII letter"));
        }
        if self.class_names.contains(&name) || !self.mixin_names.insert(name.clone()) {
            return Err(self.error(format!("mixin '{name}' is already defined")));
        }
        self.skip_inline_space()?;
        if !matches!(self.peek(), Some('\n' | ';')) {
            return Err(self.error("expected a newline or ';' after mixin header"));
        }
        self.current_mixin = Some(name.clone());
        let mut fields = Vec::new();
        let mut methods = Vec::new();
        let mut includes = Vec::new();
        loop {
            self.skip_space()?;
            while self.peek() == Some(';') {
                self.advance();
                self.skip_space()?;
            }
            if self.peek().is_none() {
                return Err(self.error("expected 'end' to close mixin"));
            }
            if self.at_keyword("end") {
                for _ in 0..3 {
                    self.advance();
                }
                break;
            }
            if self.at_keyword("include") {
                includes.push(self.mixin_include()?);
                self.require_line_end("mixin include")?;
                continue;
            }
            if self.at_keyword("def") {
                self.statement_positions.push((self.line, self.column));
                for _ in 0..3 {
                    self.advance();
                }
                let old_kind = self.current_method_kind.replace(MethodKind::Mixin);
                let method_result = self.function();
                self.current_method_kind = old_kind;
                let method = method_result?;
                if let Statement::Function { name, .. } = &method {
                    if methods
                        .iter()
                        .any(|item| matches!(item, Statement::Function { name: existing, .. } if existing == name))
                    {
                        return Err(self.error(format!("method '{name}' is already defined")));
                    }
                }
                methods.push(method);
                continue;
            }

            let mutable = if self.at_keyword("var") {
                for _ in 0..3 {
                    self.advance();
                }
                self.skip_inline_space()?;
                true
            } else {
                false
            };
            let field_position = (self.line, self.column);
            let field = self.identifier()?.to_owned();
            if invalid_member_name(&field) {
                return Err(self.error(format!("invalid member name '{field}'")));
            }
            if fields
                .iter()
                .any(|existing: &Member| existing.name == field)
            {
                return Err(self.error(format!("member '{field}' is already defined")));
            }
            self.skip_inline_space()?;
            let annotation = self.type_annotation()?;
            self.expect('=')?;
            self.skip_space()?;
            let value = self.primary()?;
            if !is_literal(&value) {
                return Err(self.error("mixin member defaults must be literals"));
            }
            fields.push(Member {
                name: field,
                default: value,
                mutable,
                annotation,
                position: field_position,
            });
            self.require_line_end("mixin member")?;
        }
        self.current_mixin = None;
        Ok(Statement::Mixin(Mixin {
            name,
            position,
            fields,
            methods,
            includes,
        }))
    }

    fn mixin_include(&mut self) -> Result<MixinInclude, Error> {
        let position = (self.line, self.column);
        for _ in 0..7 {
            self.advance();
        }
        self.skip_inline_space()?;
        let name = self.identifier()?.to_owned();
        if !matches!(name.chars().next(), Some('A'..='Z')) {
            return Err(self.error("mixin names must start with an uppercase ASCII letter"));
        }
        Ok(MixinInclude { name, position })
    }

    fn require_line_end(&mut self, context: &str) -> Result<(), Error> {
        self.skip_inline_space()?;
        if matches!(self.peek(), Some('\n' | ';')) {
            Ok(())
        } else {
            Err(self.error(format!("expected a newline or ';' after {context}")))
        }
    }

    fn metaclass_body(
        &mut self,
        class_fields: &mut Vec<Member>,
        hierarchy_fields: &mut Vec<Member>,
        methods: &mut Vec<Statement>,
        includes: &mut Vec<MixinInclude>,
    ) -> Result<(), Error> {
        for _ in 0..9 {
            self.advance();
        }
        self.skip_inline_space()?;
        if !matches!(self.peek(), Some('\n' | ';')) {
            return Err(self.error("expected a newline or ';' after 'metaclass'"));
        }
        loop {
            self.skip_space()?;
            while self.peek() == Some(';') {
                self.advance();
                self.skip_space()?;
            }
            if self.peek().is_none() {
                return Err(self.error("expected 'end' to close metaclass block"));
            }
            if self.at_keyword("end") {
                for _ in 0..3 {
                    self.advance();
                }
                return Ok(());
            }
            if self.at_keyword("include") {
                includes.push(self.mixin_include()?);
                self.require_line_end("metaclass include")?;
                continue;
            }
            if self.at_keyword("def") {
                self.statement_positions.push((self.line, self.column));
                for _ in 0..3 {
                    self.advance();
                }
                let old_kind = self.current_method_kind.replace(MethodKind::Class);
                let method_result = self.function();
                self.current_method_kind = old_kind;
                let method = method_result?;
                if let Statement::Function {
                    name, method_kind, ..
                } = &method
                {
                    if methods.iter().any(|item| matches!(item, Statement::Function { name: existing, method_kind: existing_kind, .. } if existing == name && existing_kind == method_kind)) {
                        return Err(self.error(format!("method '{name}' is already defined")));
                    }
                }
                methods.push(method);
            } else {
                let mutable = if self.at_keyword("var") {
                    for _ in 0..3 {
                        self.advance();
                    }
                    self.skip_inline_space()?;
                    true
                } else {
                    false
                };
                let position = (self.line, self.column);
                let hierarchy = if self.at_keyword("class") {
                    for _ in 0..5 {
                        self.advance();
                    }
                    self.skip_inline_space()?;
                    self.expect('.')?;
                    self.skip_inline_space()?;
                    if !self.at_keyword("class") {
                        return Err(self.error("expected 'class' after 'class.'"));
                    }
                    for _ in 0..5 {
                        self.advance();
                    }
                    self.skip_inline_space()?;
                    self.expect('.')?;
                    self.skip_inline_space()?;
                    true
                } else {
                    false
                };
                if !hierarchy && self.at_keyword("self") {
                    for _ in 0..4 {
                        self.advance();
                    }
                    self.skip_inline_space()?;
                    self.expect('.')?;
                    self.skip_inline_space()?;
                }
                let field = self.identifier()?.to_owned();
                if matches!(
                    field.as_str(),
                    "class"
                        | "def"
                        | "end"
                        | "include"
                        | "metaclass"
                        | "mixin"
                        | "return"
                        | "self"
                        | "super"
                        | "loop"
                        | "break"
                        | "continue"
                        | "null"
                        | "true"
                        | "false"
                        | "var"
                        | "if"
                        | "elif"
                        | "else"
                ) {
                    return Err(self.error(format!("invalid member name '{field}'")));
                }
                let fields = if hierarchy {
                    &mut *hierarchy_fields
                } else {
                    &mut *class_fields
                };
                if fields.iter().any(|existing| existing.name == field) {
                    return Err(self.error(format!("member '{field}' is already defined")));
                }
                self.skip_inline_space()?;
                let annotation = self.type_annotation()?;
                self.expect('=')?;
                self.skip_space()?;
                let value = self.primary()?;
                if !is_literal(&value) {
                    return Err(self.error("class member defaults must be literals"));
                }
                fields.push(Member {
                    name: field,
                    default: value,
                    mutable,
                    annotation,
                    position,
                });
            }
            self.skip_inline_space()?;
            if !matches!(self.peek(), Some('\n' | ';')) {
                return Err(self.error("expected a newline or ';' after metaclass member"));
            }
        }
    }

    fn function(&mut self) -> Result<Statement, Error> {
        let nested = self.in_function;
        if !nested {
            self.next_variable_id = 0;
        }
        let position = *self
            .statement_positions
            .last()
            .expect("function declaration has a source position");
        self.skip_inline_space()?;
        let mut method_kind = self.current_method_kind.unwrap_or(MethodKind::Function);
        let mut name = if nested && self.source[self.offset..].starts_with("$_") {
            self.advance();
            self.advance();
            "$_".to_owned()
        } else if self.peek() == Some('$') {
            if self.current_class.is_none() && self.current_mixin.is_none() {
                return Err(self.error("special methods must be defined inside a class or mixin"));
            }
            self.advance();
            self.skip_inline_space()?;
            self.expect('.')?;
            self.skip_inline_space()?;
            format!("${}", self.identifier()?)
        } else {
            self.identifier()?.to_owned()
        };
        if name == "class" && self.peek() == Some('.') {
            if self.current_class.is_none() {
                return Err(self.error("class-side methods must be defined inside a class"));
            }
            self.advance();
            self.skip_inline_space()?;
            name = self.identifier()?.to_owned();
            method_kind = MethodKind::Class;
            if name == "class" && self.peek() == Some('.') {
                self.advance();
                self.skip_inline_space()?;
                name = self.identifier()?.to_owned();
                method_kind = MethodKind::Hierarchy;
            }
        }
        if matches!(
            name.as_str(),
            "def"
                | "end"
                | "return"
                | "class"
                | "include"
                | "metaclass"
                | "mixin"
                | "var"
                | "null"
                | "self"
                | "super"
                | "loop"
                | "break"
                | "continue"
        ) || (matches!(name.as_str(), "println" | "print")
            && self.current_class.is_none()
            && self.current_mixin.is_none())
        {
            return Err(self.error(format!("cannot define function '{name}'")));
        }
        if !nested
            && self.current_class.is_none()
            && self.current_mixin.is_none()
            && self.functions.contains_key(&name)
        {
            return Err(self.error(format!("function '{name}' is already defined")));
        }
        let outer_variables = std::mem::take(&mut self.variables);
        let outer_mutable_variables = std::mem::take(&mut self.mutable_variables);
        if nested {
            self.variables = outer_variables.clone();
            self.mutable_variables = outer_mutable_variables.clone();
        }
        let outer_method_kind = self.current_method_kind.replace(method_kind);
        self.in_function = true;
        self.skip_inline_space()?;
        let parenthesized = self.peek() == Some('(');
        if parenthesized {
            self.advance();
            self.grouping_depth += 1;
            self.skip_space()?;
        }
        let mut parameters = HashMap::new();
        let mut parameter_types = Vec::new();
        let mut parameter_specs = Vec::new();
        let mut variadic = false;
        let mut keyword_only = false;
        let mut optional_positional = false;
        let mut callback_seen = false;
        let mut positional_callback_seen = false;
        let has_parameters = if parenthesized {
            self.peek() != Some(')')
        } else {
            !matches!(self.peek(), None | Some('\n' | ';' | '-' | '{'))
        };
        if has_parameters {
            loop {
                let mutable = if self.at_keyword("var") {
                    for _ in 0..3 {
                        self.advance();
                    }
                    self.skip_inline_space()?;
                    true
                } else {
                    false
                };
                let mut is_variadic = false;
                if self.peek() == Some('*') {
                    if keyword_only {
                        return Err(self.error(
                            "variadic parameter must be last before keyword-only parameters",
                        ));
                    }
                    self.advance();
                    self.skip_inline_space()?;
                    if self.peek() == Some(',') {
                        if mutable {
                            return Err(self.error("solitary '*' cannot be mutable"));
                        }
                        keyword_only = true;
                        self.advance();
                        if parenthesized {
                            self.skip_space()?;
                        } else {
                            self.skip_inline_space()?;
                        }
                        if matches!(self.peek(), None | Some(')' | '\n' | ';')) {
                            return Err(self.error("solitary '*' must be followed by a parameter"));
                        }
                        continue;
                    }
                    is_variadic = true;
                    variadic = true;
                }
                let callback = if self.peek() == Some('&') {
                    if is_variadic {
                        return Err(self.error("a variadic parameter cannot be a callback"));
                    }
                    self.advance();
                    self.skip_inline_space()?;
                    if callback_seen {
                        return Err(self.error("only one callback parameter is allowed"));
                    }
                    callback_seen = true;
                    if !keyword_only {
                        positional_callback_seen = true;
                    }
                    true
                } else {
                    false
                };
                if positional_callback_seen && !keyword_only && !callback && !is_variadic {
                    return Err(
                        self.error("a positional callback must be the last positional parameter")
                    );
                }
                let param = self.identifier()?.to_owned();
                if matches!(
                    param.as_str(),
                    "def"
                        | "end"
                        | "return"
                        | "class"
                        | "metaclass"
                        | "self"
                        | "super"
                        | "null"
                        | "true"
                        | "false"
                        | "var"
                        | "if"
                        | "elif"
                        | "else"
                        | "loop"
                        | "break"
                        | "continue"
                ) {
                    return Err(self.error(format!("invalid parameter name '{param}'")));
                }
                self.skip_inline_space()?;
                let annotation = self.type_annotation()?;
                if callback
                    && annotation
                        .as_deref()
                        .is_some_and(|ty| !matches!(ty, "func" | "callable"))
                {
                    return Err(self.error("callback parameters must have type callable or func"));
                }
                let annotation = if callback {
                    Some(annotation.unwrap_or_else(|| "callable".to_owned()))
                } else {
                    annotation
                };
                parameter_types.push(if is_variadic && !(mutable && annotation.is_none()) {
                    Some(format!("array<{}>", annotation.as_deref().unwrap_or("any")))
                } else {
                    annotation
                });
                let default = if self.peek() == Some('=') {
                    if is_variadic {
                        return Err(self.error("variadic parameter cannot have a default"));
                    }
                    self.advance();
                    self.skip_expression_space()?;
                    Some(self.expression()?)
                } else {
                    None
                };
                if keyword_only && default.is_none() {
                    let message = if variadic {
                        "variadic parameter must be last unless followed by keyword-only parameters with defaults"
                    } else {
                        "keyword-only parameters must have defaults"
                    };
                    return Err(self.error(message));
                }
                if !keyword_only && !is_variadic {
                    if default.is_none() && optional_positional {
                        return Err(self.error("required parameter follows a default parameter"));
                    }
                    optional_positional |= default.is_some();
                }
                let id = self.next_variable_id;
                self.next_variable_id += 1;
                parameter_specs.push(ParameterSpec {
                    name: param.clone(),
                    default,
                    keyword_only,
                    variadic: is_variadic,
                    mutable,
                    callback,
                    id,
                });
                if is_variadic {
                    keyword_only = true;
                }
                let variable = Variable {
                    id,
                    value_type: ValueType::Dynamic,
                    mutable,
                };
                if parameters.insert(param.clone(), variable).is_some() {
                    return Err(self.error(format!("duplicate parameter '{param}'")));
                }
                self.variables.insert(param.clone(), variable);
                self.mutable_variables.remove(&param);
                if mutable {
                    self.mutable_variables.insert(param);
                }
                if parenthesized {
                    self.skip_space()?;
                } else {
                    self.skip_inline_space()?;
                }
                if self.peek() != Some(',') {
                    break;
                }
                self.advance();
                if parenthesized {
                    self.skip_space()?;
                    if self.peek() == Some(')') {
                        break;
                    }
                } else {
                    self.skip_inline_space()?;
                }
            }
        }
        if parenthesized {
            self.expect(')')?;
            self.grouping_depth -= 1;
            self.skip_inline_space()?;
        }
        let return_type = if self.peek() == Some('-') {
            self.advance();
            self.expect('>')?;
            self.skip_inline_space()?;
            let name = self.type_name()?;
            self.skip_inline_space()?;
            Some(name)
        } else {
            None
        };
        let braced = self.peek() == Some('{');
        if braced {
            self.advance();
        } else if !matches!(self.peek(), Some('\n' | ';')) {
            return Err(self.error("expected a newline or ';' after function header"));
        }
        let count = parameters.len();
        if !nested && method_kind == MethodKind::Function {
            self.functions.insert(name.clone(), parameter_specs.clone());
        }
        let outer_loop_depth = std::mem::replace(&mut self.loop_depth, 0);
        let body = self.block(true, braced);
        self.loop_depth = outer_loop_depth;
        let body = body?;
        self.in_function = nested;
        self.current_method_kind = outer_method_kind;
        self.variables = outer_variables;
        self.mutable_variables = outer_mutable_variables;
        Ok(Statement::Function {
            name,
            position,
            parameters: count,
            parameter_specs,
            parameter_types,
            return_type,
            body,
            method_kind,
        })
    }

    fn closure(&mut self) -> Result<(String, Expression), Error> {
        let position = (self.offset, self.line, self.column);
        self.skip_inline_space()?;
        let prospective_name = if self.source[self.offset..].starts_with("$_") {
            "$_".to_owned()
        } else {
            self.identifier()?.to_owned()
        };
        (self.offset, self.line, self.column) = position;
        let binding = if prospective_name == "$_" {
            None
        } else {
            if self.variables.contains_key(&prospective_name) {
                return Err(self.error(format!("variable '{prospective_name}' is already defined")));
            }
            let id = self.next_variable_id;
            self.next_variable_id += 1;
            self.variables.insert(
                prospective_name,
                Variable {
                    id,
                    value_type: ValueType::FunctionCell,
                    mutable: false,
                },
            );
            Some(id)
        };
        let boundary = self.next_variable_id;
        self.closure_frames.push(ClosureFrame {
            boundary,
            captures: HashMap::new(),
            captures_context: false,
        });
        let grouping_depth = std::mem::replace(&mut self.grouping_depth, 0);
        let function = self.function()?;
        self.grouping_depth = grouping_depth;
        let frame = self.closure_frames.pop().expect("closure frame");
        let Statement::Function {
            name,
            parameter_specs,
            parameter_types,
            return_type,
            body,
            ..
        } = function
        else {
            unreachable!()
        };
        let parameter_ids = parameter_specs.iter().map(|spec| spec.id).collect();
        let mut captures: Vec<_> = frame.captures.into_values().collect();
        captures.sort_by_key(|variable| variable.id);
        let closure = Closure {
            name: name.clone(),
            binding,
            parameter_specs,
            parameter_types,
            parameter_ids,
            return_type,
            body,
            captures,
            captures_context: frame.captures_context,
        };
        Ok((
            name,
            Expression::Closure(std::rc::Rc::new(std::cell::RefCell::new(closure))),
        ))
    }

    fn type_annotation(&mut self) -> Result<Option<String>, Error> {
        self.skip_inline_space()?;
        if self.peek() != Some(':') {
            return Ok(None);
        }
        self.advance();
        self.skip_inline_space()?;
        let name = self.type_name()?;
        self.skip_inline_space()?;
        Ok(Some(name))
    }

    fn type_name(&mut self) -> Result<String, Error> {
        let name = if self.source[self.offset..].starts_with("std::") {
            self.standard_type_name()?
        } else if self.peek() == Some('$') {
            let name = self.builtin_name()?;
            if !is_builtin_type(name) && !is_builtin_collection_type(name) {
                return Err(self.error(format!("undefined built-in type '{name}'")));
            }
            canonical_builtin_type(name).to_owned()
        } else {
            canonical_builtin_type(self.identifier()?).to_owned()
        };
        self.skip_inline_space()?;
        if self.peek() == Some('<') {
            self.advance();
            self.skip_inline_space()?;
            let mut arguments = vec![self.type_name()?];
            self.skip_inline_space()?;
            while self.peek() == Some(',') {
                self.advance();
                self.skip_inline_space()?;
                arguments.push(self.type_name()?);
                self.skip_inline_space()?;
            }
            self.expect('>')?;
            self.skip_inline_space()?;
            Ok(format!("{name}<{}>", arguments.join(", ")))
        } else {
            Ok(name)
        }
    }

    fn standard_type_name(&mut self) -> Result<String, Error> {
        let name = self.standard_name()?;
        if !matches!(
            name.as_str(),
            "std::time::timestamp"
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
        ) {
            return Err(self.error(format!("unknown standard type '{name}'")));
        }
        if name == "std::time::timestamp" {
            self.uses_timestamp = true;
        }
        Ok(name)
    }

    fn standard_name(&mut self) -> Result<String, Error> {
        let mut parts = vec![self.identifier()?.to_owned()];
        while self.source[self.offset..].starts_with("::") {
            self.advance();
            self.advance();
            parts.push(self.identifier()?.to_owned());
        }
        Ok(parts.join("::"))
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
        if matches!(self.peek(), Some('?' | '!')) && !self.source[self.offset..].starts_with("!=") {
            self.advance();
        }
        Ok(&self.source[start..self.offset])
    }

    fn builtin_name(&mut self) -> Result<&'a str, Error> {
        self.expect('$')?;
        self.expect('b')?;
        if matches!(self.peek(), Some(c) if c.is_ascii_alphanumeric() || c == '_') {
            return Err(self.error("invalid reserved identifier"));
        }
        self.skip_inline_space()?;
        self.expect('.')?;
        self.skip_inline_space()?;
        self.identifier()
    }

    fn parameterized_type(&mut self, name: &str) -> Result<Expression, Error> {
        self.expect('<')?;
        self.grouping_depth += 1;
        self.skip_space()?;
        let mut arguments = Vec::new();
        while self.peek() != Some('>') {
            arguments.push(self.additive()?);
            self.skip_space()?;
            if self.peek() != Some(',') {
                break;
            }
            self.advance();
            self.skip_space()?;
        }
        self.expect('>')?;
        self.grouping_depth -= 1;
        Ok(Expression::ParameterizedType(name.to_owned(), arguments))
    }

    fn expression(&mut self) -> Result<Expression, Error> {
        let mut left = self.additive()?;
        loop {
            self.skip_expression_space()?;
            let remaining = &self.source[self.offset..];
            let (op, length) = if remaining.starts_with("<=") {
                (numeric::Op::LessEqual, 2)
            } else if remaining.starts_with(">=") {
                (numeric::Op::GreaterEqual, 2)
            } else if remaining.starts_with("!=") {
                (numeric::Op::NotEqual, 2)
            } else if remaining.starts_with('<') && !remaining.starts_with("<-") {
                (numeric::Op::Less, 1)
            } else if remaining.starts_with('>') {
                (numeric::Op::Greater, 1)
            } else {
                return Ok(left);
            };
            for _ in 0..length {
                self.advance();
            }
            self.skip_space()?;
            let right = self.additive()?;
            left = Expression::Binary(op, Box::new(left), Box::new(right));
        }
    }

    fn additive(&mut self) -> Result<Expression, Error> {
        let mut left = self.multiplicative()?;
        loop {
            self.skip_expression_space()?;
            let op = match self.peek() {
                Some('+') => numeric::Op::Add,
                Some('-') => numeric::Op::Subtract,
                _ => return Ok(left),
            };
            self.advance();
            self.skip_space()?;
            let right = self.multiplicative()?;
            left = Expression::Binary(op, Box::new(left), Box::new(right));
        }
    }

    fn multiplicative(&mut self) -> Result<Expression, Error> {
        let mut left = self.cast()?;
        loop {
            self.skip_expression_space()?;
            let (op, length) = if self.source[self.offset..].starts_with("//") {
                (numeric::Op::FloorDivide, 2)
            } else {
                match self.peek() {
                    Some('*') => (numeric::Op::Multiply, 1),
                    Some('/') => (numeric::Op::Divide, 1),
                    Some('%') => (numeric::Op::Modulo, 1),
                    _ => return Ok(left),
                }
            };
            for _ in 0..length {
                self.advance();
            }
            self.skip_space()?;
            let right = self.cast()?;
            left = Expression::Binary(op, Box::new(left), Box::new(right));
        }
    }

    fn cast(&mut self) -> Result<Expression, Error> {
        let mut value = self.unary()?;
        loop {
            self.skip_expression_space()?;
            if !self.at_keyword("as") {
                return Ok(value);
            }
            self.advance();
            self.advance();
            self.skip_expression_space()?;
            let target = if self.peek() == Some('$') {
                let name = self.builtin_name()?;
                if !is_builtin_type(name) {
                    return Err(self.error(format!("undefined built-in type '{name}'")));
                }
                canonical_builtin_type(name).to_owned()
            } else {
                canonical_builtin_type(self.identifier()?).to_owned()
            };
            value = Expression::Cast(Box::new(value), target);
        }
    }

    fn unary(&mut self) -> Result<Expression, Error> {
        self.skip_inline_space()?;
        if self.peek() == Some('-')
            && matches!(
                self.source[self.offset + 1..].chars().next(),
                Some('0'..='9')
            )
        {
            let position = (self.offset, self.line, self.column);
            let parsed = self.number();
            self.skip_expression_space()?;
            let power_follows = self.source[self.offset..].starts_with("**");
            (self.offset, self.line, self.column) = position;
            parsed?;
            if !power_follows {
                return self.power();
            }
        }
        if matches!(self.peek(), Some('+' | '-')) {
            let negative = self.advance() == Some('-');
            self.skip_space()?;
            return Ok(Expression::Unary(negative, Box::new(self.unary()?)));
        }
        self.power()
    }

    fn power(&mut self) -> Result<Expression, Error> {
        let left = self.postfix()?;
        self.skip_expression_space()?;
        if self.source[self.offset..].starts_with("**") {
            self.advance();
            self.advance();
            self.skip_space()?;
            let right = self.unary()?;
            Ok(Expression::Binary(
                numeric::Op::Power,
                Box::new(left),
                Box::new(right),
            ))
        } else {
            Ok(left)
        }
    }

    fn call_arguments(&mut self) -> Result<Vec<Expression>, Error> {
        self.grouping_depth += 1;
        self.skip_space()?;
        let mut arguments = Vec::new();
        let mut names = HashSet::new();
        let mut saw_keyword = false;
        while self.peek() != Some(')') {
            let position = (self.offset, self.line, self.column);
            let name = if self.source[self.offset..].starts_with("$context") {
                for _ in 0..8 {
                    self.advance();
                }
                self.skip_inline_space()?;
                if self.peek() == Some('=') {
                    self.advance();
                    self.skip_space()?;
                    Some("$context".to_owned())
                } else {
                    (self.offset, self.line, self.column) = position;
                    None
                }
            } else if matches!(self.peek(), Some(c) if c.is_ascii_alphabetic() || c == '_') {
                let name = self.identifier()?.to_owned();
                self.skip_inline_space()?;
                if self.peek() == Some('=') && !self.source[self.offset..].starts_with("=>") {
                    self.advance();
                    self.skip_space()?;
                    Some(name)
                } else {
                    (self.offset, self.line, self.column) = position;
                    None
                }
            } else {
                None
            };
            if let Some(name) = name {
                if !names.insert(name.clone()) {
                    return Err(self.error(format!("duplicate keyword argument '{name}'")));
                }
                saw_keyword = true;
                arguments.push(Expression::Keyword(name, Box::new(self.expression()?)));
            } else {
                if saw_keyword {
                    return Err(self.error("positional argument follows keyword argument"));
                }
                arguments.push(self.expression()?);
            }
            self.skip_space()?;
            if self.peek() != Some(',') {
                break;
            }
            self.advance();
            self.skip_space()?;
        }
        self.expect(')')?;
        self.grouping_depth -= 1;
        self.skip_inline_space()?;
        if self.source[self.offset..].starts_with("<-") {
            self.advance();
            self.advance();
            self.skip_space()?;
            arguments.push(Expression::Keyword(
                "$callback".into(),
                Box::new(self.expression()?),
            ));
        }
        Ok(arguments)
    }

    fn postfix(&mut self) -> Result<Expression, Error> {
        let mut receiver = self.primary()?;
        loop {
            self.skip_expression_space()?;
            if self.peek() == Some('(') {
                self.advance();
                receiver = Expression::Invoke(Box::new(receiver), self.call_arguments()?);
                continue;
            }
            if self.peek() == Some('[') {
                self.advance();
                self.grouping_depth += 1;
                self.skip_space()?;
                let index = self.expression()?;
                self.skip_space()?;
                self.expect(']')?;
                self.grouping_depth -= 1;
                receiver = Expression::Index(Box::new(receiver), Box::new(index));
                continue;
            }
            if self.peek() != Some('.') {
                return Ok(receiver);
            }
            self.advance();
            self.skip_space()?;
            let (line, column) = (self.line, self.column);
            if self.peek() == Some('$') {
                self.advance();
                self.skip_inline_space()?;
                self.expect('.')?;
                self.skip_inline_space()?;
                let method = self.identifier()?.to_owned();
                self.skip_inline_space()?;
                if self.peek() != Some('(') {
                    receiver = Expression::Member(Box::new(receiver), format!("${method}"), false);
                    continue;
                }
                self.advance();
                let arguments = self.call_arguments()?;
                let name = format!("${method}");
                if let Expression::SuperRef(class, kind) = receiver {
                    if kind == MethodKind::Mixin {
                        self.mixin_super_calls.push((
                            class.clone(),
                            name.clone(),
                            argument_names(&arguments),
                            line,
                            column,
                        ));
                    }
                    receiver = Expression::SuperMethod(class, kind, name, arguments);
                } else {
                    receiver = Expression::Method(Box::new(receiver), name, arguments);
                }
                continue;
            }
            let method = self.identifier()?;
            if method == "each_grapheme" {
                self.uses_graphemes = true;
            }
            self.skip_inline_space()?;
            if self.peek() != Some('(') {
                let class_receiver =
                    matches!(receiver, Expression::ClassRef(_) | Expression::ClassSelfRef);
                if receiver.value_type() != ValueType::Dynamic
                    && !(receiver.value_type() == ValueType::String
                        && matches!(method, "concat" | "fmt" | "each_char" | "each_grapheme"))
                    && !class_receiver
                {
                    return Err(self.error("member access requires an instance"));
                }
                let class_member = match &receiver {
                    Expression::ClassRef(class) => Some(class.clone()),
                    Expression::ClassSelfRef => self.current_class.clone(),
                    _ => None,
                };
                if let Some(class) = class_member {
                    self.class_member_uses
                        .push((class, method.to_owned(), line, column));
                } else if matches!(receiver, Expression::SelfRef) {
                    if let Some(mixin) = &self.current_mixin {
                        self.mixin_member_uses.push((
                            mixin.clone(),
                            method.to_owned(),
                            line,
                            column,
                        ));
                    }
                }
                receiver = Expression::Member(Box::new(receiver), method.to_owned(), false);
                continue;
            }
            self.expect('(')?;
            let arguments = self.call_arguments()?;

            if let Expression::ClassRef(name) = receiver {
                if method == "new" {
                    if arguments.iter().any(
                        |argument| matches!(argument, Expression::Keyword(name, _) if name == "$context"),
                    ) {
                        receiver = Expression::Method(
                            Box::new(Expression::ClassRef(name)),
                            method.to_owned(),
                            arguments,
                        );
                        continue;
                    }
                    self.constructors.push((
                        name.clone(),
                        argument_names(&arguments),
                        line,
                        column,
                    ));
                    receiver = Expression::Construct(name, arguments);
                } else {
                    receiver = Expression::Method(
                        Box::new(Expression::ClassRef(name)),
                        method.to_owned(),
                        arguments,
                    );
                }
                continue;
            }
            if let Expression::SuperRef(class, kind) = receiver {
                if kind == MethodKind::Mixin {
                    self.mixin_super_calls.push((
                        class.clone(),
                        method.to_owned(),
                        argument_names(&arguments),
                        line,
                        column,
                    ));
                }
                receiver = Expression::SuperMethod(class, kind, method.to_owned(), arguments);
                continue;
            }
            if matches!(receiver, Expression::ClassSelfRef) {
                receiver = Expression::Method(Box::new(receiver), method.to_owned(), arguments);
                continue;
            }
            receiver = match (receiver.value_type(), method) {
                (ValueType::String, "concat") => {
                    if arguments.iter().any(
                        |arg| matches!(arg, Expression::Keyword(name, _) if name != "$context"),
                    ) {
                        return Err(self.error("method 'concat' does not accept keyword arguments"));
                    }
                    if arguments.iter().any(
                        |arg| matches!(arg, Expression::Keyword(name, _) if name == "$context"),
                    ) {
                        Expression::Method(Box::new(receiver), method.to_owned(), arguments)
                    } else {
                        Expression::Concat(Box::new(receiver), arguments)
                    }
                }
                (ValueType::String, "fmt" | "each_char" | "each_grapheme") => {
                    Expression::Method(Box::new(receiver), method.to_owned(), arguments)
                }
                (ValueType::Dynamic, _) => {
                    Expression::Method(Box::new(receiver), method.to_owned(), arguments)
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
            Some('s') if self.source[self.offset..].starts_with("std::") => {
                let name = self.standard_name()?;
                match name.as_str() {
                    "std::file::open" => Ok(Expression::FunctionValue(name)),
                    "std::time::timestamp" => {
                        self.uses_timestamp = true;
                        Ok(Expression::TypeValue(name))
                    }
                    name if is_builtin_exception_type(name) => {
                        Ok(Expression::TypeValue(name.to_owned()))
                    }
                    _ => Err(self.error(format!("unknown standard type '{name}'"))),
                }
            }
            Some('$') if self.source[self.offset..].starts_with("$b") => {
                let name = self.builtin_name()?;
                self.skip_inline_space()?;
                if matches!(name, "println" | "print") {
                    Ok(Expression::FunctionValue(name.to_owned()))
                } else if is_builtin_type(name) {
                    Ok(Expression::TypeValue(
                        canonical_builtin_type(name).to_owned(),
                    ))
                } else if is_builtin_collection_type(name) {
                    self.parameterized_type(name)
                } else {
                    Err(self.error(format!("undefined built-in '{name}'")))
                }
            }
            Some('$') if self.source[self.offset..].starts_with("$context") => {
                for _ in 0..8 {
                    self.advance();
                }
                if matches!(self.peek(), Some(c) if c.is_ascii_alphanumeric() || c == '_') {
                    return Err(self.error("invalid reserved identifier"));
                }
                if !self.in_function {
                    return Err(self.error("'$context' is only available inside functions"));
                }
                self.capture_context();
                Ok(Expression::ContextValue)
            }
            Some('\'' | '"') => Ok(Expression::String(self.string()?)),
            Some('-' | '0'..='9') => self.number(),
            Some('[') => {
                self.advance();
                self.grouping_depth += 1;
                self.skip_space()?;
                let mut values = Vec::new();
                while self.peek() != Some(']') {
                    values.push(self.expression()?);
                    self.skip_space()?;
                    if self.peek() != Some(',') {
                        break;
                    }
                    self.advance();
                    self.skip_space()?;
                }
                self.expect(']')?;
                self.grouping_depth -= 1;
                Ok(Expression::Array(values))
            }
            Some('{') => {
                self.advance();
                self.grouping_depth += 1;
                self.skip_space()?;
                let mut entries = Vec::new();
                while self.peek() != Some('}') {
                    let key = self.expression()?;
                    self.skip_inline_space()?;
                    self.expect('=')?;
                    self.skip_inline_space()?;
                    self.expect('>')?;
                    self.skip_space()?;
                    let value = self.expression()?;
                    entries.push((key, value));
                    self.skip_space()?;
                    if self.peek() != Some(',') {
                        break;
                    }
                    self.advance();
                    self.skip_space()?;
                }
                self.expect('}')?;
                self.grouping_depth -= 1;
                Ok(Expression::Map(entries))
            }
            Some('(') => {
                self.advance();
                self.grouping_depth += 1;
                self.skip_space()?;
                let value = self.expression()?;
                self.skip_space()?;
                self.expect(')')?;
                self.grouping_depth -= 1;
                Ok(value)
            }
            Some('@') => {
                self.capture_context();
                let (line, column) = (self.line, self.column);
                self.advance();
                let name = self.identifier()?.to_owned();
                if matches!(
                    self.current_method_kind,
                    Some(MethodKind::Class | MethodKind::Hierarchy)
                ) {
                    return Err(Error {
                        line,
                        column,
                        message: "instance members are not available in class methods".into(),
                    });
                }
                if self.current_method_kind == Some(MethodKind::Mixin) {
                    let mixin = self.current_mixin.clone().ok_or_else(|| Error {
                        line,
                        column,
                        message: "instance members are only available inside methods".into(),
                    })?;
                    self.mixin_member_uses
                        .push((mixin, name.clone(), line, column));
                } else {
                    let class = self
                        .current_class
                        .clone()
                        .filter(|_| self.in_function)
                        .ok_or_else(|| Error {
                            line,
                            column,
                            message: "instance members are only available inside methods".into(),
                        })?;
                    self.member_uses.push((class, name.clone(), line, column));
                }
                Ok(Expression::Member(
                    Box::new(Expression::SelfRef),
                    name,
                    true,
                ))
            }
            Some(c) if c.is_ascii_alphabetic() || c == '_' => {
                let line = self.line;
                let column = self.column;
                let name = self.identifier()?;
                self.skip_inline_space()?;
                if name == "def" && self.in_function {
                    let (_, value) = self.closure()?;
                    return Ok(value);
                }
                if name == "true" {
                    return Ok(Expression::Bool(true));
                }
                if name == "false" {
                    return Ok(Expression::Bool(false));
                }
                if name == "null" {
                    return Ok(Expression::Null);
                }
                if name == "self" {
                    if self.in_function {
                        self.capture_context();
                        return match self.current_method_kind {
                            Some(MethodKind::Class | MethodKind::Hierarchy) => {
                                Ok(Expression::ClassSelfRef)
                            }
                            Some(MethodKind::Instance | MethodKind::Mixin) => {
                                Ok(Expression::SelfRef)
                            }
                            _ => Ok(Expression::SelfRef),
                        };
                    }
                    return Err(Error {
                        line,
                        column,
                        message: "'self' is only available inside methods".into(),
                    });
                }
                if name == "super" {
                    self.capture_context();
                    if self.current_method_kind == Some(MethodKind::Mixin) {
                        if let Some(mixin) = &self.current_mixin {
                            return Ok(Expression::SuperRef(mixin.clone(), MethodKind::Mixin));
                        }
                    }
                    if let (Some(class), Some(kind)) =
                        (self.current_class.clone(), self.current_method_kind)
                    {
                        if kind != MethodKind::Function {
                            return Ok(Expression::SuperRef(class, kind));
                        }
                    }
                    if self.in_function {
                        return Ok(Expression::SuperRef(String::new(), MethodKind::Function));
                    }
                    return Err(Error {
                        line,
                        column,
                        message: "'super' is only available inside methods".into(),
                    });
                }
                if self.peek() == Some('(') {
                    let callable = self.variables.get(name).copied();
                    if let Some(variable) = callable {
                        self.capture_variable(variable);
                    }
                    self.advance();
                    let mut arguments = self.call_arguments()?;
                    if let Some(variable) = callable {
                        return Ok(Expression::Invoke(
                            Box::new(Expression::Variable(variable)),
                            arguments,
                        ));
                    }
                    if matches!(name, "println" | "print") {
                        if self.current_mixin.is_some()
                            && self.in_function
                            && self.closure_frames.is_empty()
                        {
                            return Ok(Expression::ImplicitCall(name.to_owned(), arguments));
                        }
                        if self.current_class.is_some()
                            && self.in_function
                            && self.closure_frames.is_empty()
                        {
                            if matches!(
                                self.current_method_kind,
                                Some(MethodKind::Class | MethodKind::Hierarchy)
                            ) {
                                return Ok(Expression::ImplicitClassCall(
                                    name.to_owned(),
                                    arguments,
                                ));
                            }
                            return Ok(Expression::ImplicitCall(name.to_owned(), arguments));
                        }
                        check_call(
                            &[print_parameter(name)],
                            &argument_names(&arguments),
                            &format!("function '{name}'"),
                            "",
                        )
                        .map_err(|message| Error {
                            line,
                            column,
                            message,
                        })?;
                        if arguments.len() == 1 && !matches!(arguments[0], Expression::Keyword(..))
                        {
                            let value = Box::new(arguments.remove(0));
                            return Ok(if name == "println" {
                                Expression::BuiltinPrint(value)
                            } else {
                                Expression::BuiltinWrite(value)
                            });
                        }
                        return Ok(Expression::Invoke(
                            Box::new(Expression::FunctionValue(name.to_owned())),
                            arguments,
                        ));
                    }
                    if self.current_method_kind == Some(MethodKind::Mixin)
                        && self.current_mixin.is_some()
                        && self.closure_frames.is_empty()
                    {
                        return Ok(Expression::ImplicitCall(name.to_owned(), arguments));
                    }
                    if let Some(class) = self
                        .current_class
                        .clone()
                        .filter(|_| self.in_function && self.closure_frames.is_empty())
                    {
                        if matches!(
                            self.current_method_kind,
                            Some(MethodKind::Class | MethodKind::Hierarchy)
                        ) {
                            return Ok(Expression::ImplicitClassCall(name.to_owned(), arguments));
                        }
                        self.implicit_calls.push((
                            class,
                            name.to_owned(),
                            argument_names(&arguments),
                            line,
                            column,
                        ));
                        return Ok(Expression::ImplicitCall(name.to_owned(), arguments));
                    }
                    let mut names = argument_names(&arguments);
                    if arguments.iter().any(
                        |argument| matches!(argument, Expression::Keyword(name, _) if name == "$context"),
                    ) {
                        names.push(Some("$context".into()));
                    }
                    self.calls.push((name.to_owned(), names, line, column));
                    return Ok(Expression::Call(name.to_owned(), arguments));
                }
                if let Some(variable) = self.variables.get(name).copied() {
                    self.capture_variable(variable);
                    return Ok(Expression::Variable(variable));
                }
                if is_builtin_collection_type(name) && self.peek() == Some('<') {
                    return self.parameterized_type(name);
                }
                let builtin = is_builtin_type(name);
                let named = matches!(name.chars().next(), Some('A'..='Z'));
                if named && self.peek() == Some('.') {
                    return Ok(Expression::ClassRef(name.to_owned()));
                }
                if builtin || named {
                    if self.in_function && self.closure_frames.is_empty() {
                        if let Some(owner) =
                            self.current_class.as_ref().or(self.current_mixin.as_ref())
                        {
                            let kind = self.current_method_kind.expect("inside method");
                            if !builtin {
                                if kind == MethodKind::Mixin {
                                    self.mixin_implicit_values.push((
                                        owner.clone(),
                                        name.to_owned(),
                                        line,
                                        column,
                                    ));
                                } else {
                                    self.implicit_values.push((
                                        owner.clone(),
                                        name.to_owned(),
                                        kind,
                                        line,
                                        column,
                                    ));
                                }
                            }
                            return Ok(Expression::ImplicitTypeValue(
                                owner.clone(),
                                if builtin {
                                    canonical_builtin_type(name).to_owned()
                                } else {
                                    name.to_owned()
                                },
                                kind,
                                builtin,
                            ));
                        }
                    }
                    return Ok(if builtin {
                        Expression::TypeValue(canonical_builtin_type(name).to_owned())
                    } else {
                        Expression::NamedValue(name.to_owned())
                    });
                }
                if let Some(mixin) = self
                    .current_mixin
                    .clone()
                    .filter(|_| self.in_function && self.closure_frames.is_empty())
                {
                    self.mixin_implicit_values
                        .push((mixin.clone(), name.to_owned(), line, column));
                    return Ok(Expression::ImplicitValue(
                        mixin,
                        name.to_owned(),
                        MethodKind::Mixin,
                    ));
                }
                if let Some(class) = self
                    .current_class
                    .clone()
                    .filter(|_| self.in_function && self.closure_frames.is_empty())
                {
                    if matches!(
                        self.current_method_kind,
                        Some(MethodKind::Class | MethodKind::Hierarchy)
                    ) {
                        let kind = self.current_method_kind.expect("inside method");
                        self.implicit_values.push((
                            class.clone(),
                            name.to_owned(),
                            kind,
                            line,
                            column,
                        ));
                        return Ok(Expression::ImplicitValue(class, name.to_owned(), kind));
                    }
                    let kind = self.current_method_kind.expect("inside method");
                    self.implicit_values
                        .push((class.clone(), name.to_owned(), kind, line, column));
                    return Ok(Expression::ImplicitValue(class, name.to_owned(), kind));
                }
                self.function_values.push((name.to_owned(), line, column));
                Ok(Expression::FunctionValue(name.to_owned()))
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
                if matches!(
                    self.peek(),
                    Some(c) if c.is_ascii_alphabetic() || matches!(c, '_' | '$')
                ) {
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

    fn parse_body(source: &str) -> Result<Vec<Statement>, Error> {
        let statements = Parser::new(&format!("def test_body()\n{source}\nend")).parse(false)?;
        let Statement::Function { body, .. } = statements.into_iter().next().unwrap() else {
            unreachable!()
        };
        Ok(body)
    }

    fn parsed(source: &str) -> Vec<String> {
        parse_body(source)
            .unwrap()
            .into_iter()
            .map(|statement| match statement {
                Statement::Print(Expression::String(value)) => value,
                other => panic!("expected a string print, got {other:?}"),
            })
            .collect()
    }

    fn rejects(source: &str, message: &str) {
        let error = if source.starts_with("class ") {
            Parser::new(source).parse(false).unwrap_err()
        } else {
            parse_body(source).unwrap_err()
        };
        assert!(error.message.contains(message), "{error}");
    }

    fn integer(value: i128, integer_type: IntegerType) -> Expression {
        Expression::Integer(IntegerLiteral {
            value,
            integer_type,
        })
    }

    #[test]
    fn source_positions_count_unicode_scalars_and_crlf_lines() {
        let mut parser = Parser::new("é\r\nx");
        assert_eq!(parser.advance(), Some('é'));
        assert_eq!((parser.line, parser.column), (1, 2));
        assert_eq!(parser.advance(), Some('\r'));
        assert_eq!((parser.line, parser.column), (1, 2));
        assert_eq!(parser.advance(), Some('\n'));
        assert_eq!((parser.line, parser.column), (2, 1));
        assert_eq!(parser.advance(), Some('x'));
        assert_eq!((parser.line, parser.column), (2, 2));
    }

    #[test]
    fn module_scope_only_allows_declarations() {
        for source in [
            "println('outside')",
            "value = 1",
            "var value = 1",
            "1",
            "if true\nend",
            "return",
            "class A\nend\nA.new()",
            "class A\n metaclass\n  var count = 0\n end\nend\nA.count = 1",
            "def main()\nend\nprintln('outside')",
        ] {
            let error = Parser::new(source).parse(false).unwrap_err();
            assert!(
                error
                    .message
                    .contains("executable statements must be inside a function"),
                "{source}: {error}"
            );
        }
        assert!(
            Parser::new("class A\n value = 1\nend\nmixin M\nend\ndef helper()\nend")
                .parse(false)
                .is_ok()
        );
        assert!(Parser::new("def main(value: i8) -> i8\n value\nend")
            .parse(false)
            .is_ok());
    }

    #[test]
    fn executable_requires_a_zero_argument_null_entrypoint() {
        for source in [
            "",
            "def helper()\nend",
            "class A\n def main()\n end\nend",
            "mixin M\n def main()\n end\nend",
        ] {
            assert!(
                compile(source)
                    .unwrap_err()
                    .message
                    .contains("requires a top-level 'main'"),
                "{source}"
            );
        }
        for (source, message, position) in [
            ("\n\ndef main(value)\nend", "must take no arguments", (3, 1)),
            (
                "def helper()\nend\n  def main() -> i32\n  0\nend",
                "must return null",
                (3, 3),
            ),
            ("def main() -> any\nend", "must return null", (1, 1)),
            (
                "def main()\n  1\nend",
                "type mismatch: expected null_type, got i8",
                (2, 3),
            ),
            (
                "def main()\n  return true\nend",
                "type mismatch: expected null_type, got bool",
                (2, 3),
            ),
            (
                "def main()\n  if true\n    1\n  end\nend",
                "type mismatch: expected null_type, got i8",
                (3, 5),
            ),
        ] {
            let error = compile(source).unwrap_err();
            assert!(error.message.contains(message), "{source}: {error}");
            assert_eq!((error.line, error.column), position, "{source}");
        }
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
            assert!(parse_body(source).is_err(), "{source}");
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
                parse_body(&format!("println({literal})")).unwrap(),
                [Statement::Print(integer(value, integer_type))],
                "{literal}"
            );
        }
        assert_eq!(
            parse_body(&format!("println({}1)", "0".repeat(100))).unwrap(),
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
            "println(1_foo)",
            "println(0x10)",
        ] {
            assert!(parse_body(source).is_err(), "{source}");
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
            parse_body("var x = 1; y = x; x = 'hello'; println(x); println(y)").unwrap(),
            [
                Statement::Assign {
                    variable: 0,
                    value: integer(1, IntegerType::I8),
                    declaration: true,
                    mutable: true,
                    annotation: None,
                },
                Statement::Assign {
                    variable: 1,
                    value: Expression::Variable(Variable {
                        id: 0,
                        value_type: ValueType::Dynamic,
                        mutable: true,
                    }),
                    declaration: true,
                    mutable: false,
                    annotation: None,
                },
                Statement::Assign {
                    variable: 0,
                    value: Expression::String("hello".into()),
                    declaration: false,
                    mutable: true,
                    annotation: None,
                },
                Statement::Print(Expression::Variable(Variable {
                    id: 0,
                    value_type: ValueType::Dynamic,
                    mutable: true,
                })),
                Statement::Print(Expression::Variable(Variable {
                    id: 1,
                    value_type: ValueType::Dynamic,
                    mutable: false,
                })),
            ]
        );
        for source in ["println(x)", "x = x", "x = y; y = 1", "println(x); x = 1"] {
            rejects(source, "undefined variable");
        }
        rejects("x = 1; x = 2", "immutable variable");
        rejects("var x = 1; var x = 2", "already defined");
        let error = compile("def main()\nx = missing\nend").unwrap_err();
        assert_eq!((error.line, error.column), (2, 5));
        assert_eq!(error.message, "undefined variable 'missing'");
    }

    #[test]
    fn method_calls_are_typed_and_can_be_chained() {
        let statements =
            parse_body("var x = 42; x = x.$.str().concat('!', -1); println(x)").unwrap();
        assert_eq!(
            statements,
            [
                Statement::Assign {
                    variable: 0,
                    value: integer(42, IntegerType::I8),
                    declaration: true,
                    mutable: true,
                    annotation: None,
                },
                Statement::Assign {
                    variable: 0,
                    value: Expression::Method(
                        Box::new(Expression::Method(
                            Box::new(Expression::Variable(Variable {
                                id: 0,
                                value_type: ValueType::Dynamic,
                                mutable: true,
                            })),
                            "$str".into(),
                            vec![],
                        )),
                        "concat".into(),
                        vec![Expression::String("!".into()), integer(-1, IntegerType::I8)]
                    ),
                    declaration: false,
                    mutable: true,
                    annotation: None,
                },
                Statement::Print(Expression::Variable(Variable {
                    id: 0,
                    value_type: ValueType::Dynamic,
                    mutable: true,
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
            ("println((1).to_s())", "undefined method 'to_s' for integer"),
            (
                "println('x'.unknown())",
                "undefined method 'unknown' for string",
            ),
            ("println((1).$.str(2))", "method '$.str' takes no arguments"),
            (
                "println('x'.concat(missing))",
                "undefined variable 'missing'",
            ),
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
        let error = compile("def main()\nprintln((1).nope())\nend").unwrap_err();
        assert_eq!((error.line, error.column), (2, 13));
    }

    #[test]
    fn self_and_super_are_context_values() {
        assert!(parse_body("println(self)\nprintln(super)").is_ok());
        rejects(
            "class A\n def f()\n super.f()\n end\nend",
            "undefined superclass method 'f'",
        );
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
                parse_body(&format!("println({literal})")).unwrap(),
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
            ("println(1.$.str())", "use parentheses"),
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
        for source in ["println(.5)", "println(1.2.3)"] {
            assert!(parse_body(source).is_err(), "{source}");
        }
    }

    #[test]
    fn grouped_numbers_and_float_methods() {
        assert!(compile(
            "def main()\nprintln(((1)).$.str()); println(1i8.$.str()); \
             println(1.0.$.str()); println(1f32.$.str()); println(1..$.str())\nend"
        )
        .is_ok());
        rejects("println(1.0.$.str(2))", "method '$.str' takes no arguments");
    }

    #[test]
    fn syntax_and_locations() {
        assert_eq!(
            parsed("# comment\n println(\n 'a' # comment\n ) ; println(\"b\") # end"),
            ["a", "b"]
        );
        for source in ["println 'x'", "println('x') println('y')"] {
            assert!(parse_body(source).is_err(), "{source}");
        }
        let error = compile("def main()\nprintln('x')\nprintln('y'").unwrap_err();
        assert_eq!((error.line, error.column), (3, 12));
        assert!(Parser::new("").parse(false).unwrap().is_empty());
        assert!(compile("").unwrap_err().message.contains("'main'"));
    }

    #[test]
    fn enclosed_comments_and_line_comments() {
        assert_eq!(
            parsed(
                "# line comment\n\
                 /# first #/ not a closing marker\n\
                 /# not nested\n\
                 #/ \t\r\n\
                 println('/# #/ #') /# after statement #/\n\
                 println(\n\
                   /# inside grouping #/  \n\
                   \"text\" # line comment\n\
                 )\n\
                 /# at end #/"
            ),
            ["/# #/ #", "text"]
        );
        assert!(compile("def main()\nprintln(8 / 2)\nend\n/# end #/").is_ok());
        assert!(compile("def main()\nprintln(8 /# comment #/\n 2)\nend").is_err());
    }

    #[test]
    fn enclosed_comment_errors_and_positions() {
        for source in [
            "def main()\n/# no end",
            "def main()\n/# #/ not the end\nend",
            "def main()\nprintln(-1 /# no end",
        ] {
            let error = compile(source).unwrap_err();
            assert_eq!(error.message, "unterminated enclosed comment");
            assert_eq!(error.line, 2);
            assert_eq!(
                error.column,
                if source.contains("println") { 12 } else { 1 }
            );
        }
        let error = compile("def main()\r\n/# é\r\n#/ \t\r\nprintln('x') ?\r\nend").unwrap_err();
        assert_eq!((error.line, error.column), (4, 14));
    }

    #[test]
    fn escaped_enclosed_comment_closer() {
        assert_eq!(
            parsed(
                "/# outer\n\
                 /# commented-out comment\n\
                 #\\/\r\n\
                 this is not code\n\
                 #/ \n\
                 println('after')"
            ),
            ["after"]
        );
        let error = compile("def main()\n/# comment\n#\\/").unwrap_err();
        assert_eq!(error.message, "unterminated enclosed comment");
    }
}
