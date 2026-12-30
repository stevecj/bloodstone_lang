#[allow(dead_code)]
#[derive(Clone)]
enum BloodstoneValue {
    Null,
    Bool(bool),
    Char(char),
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
    Progression(Box<BloodstoneProgression>),
    #[cfg(bloodstone_timestamp)]
    Timestamp(jiff::Timestamp),
    File(std::rc::Rc<std::cell::RefCell<BloodstoneFile>>),
    Array(BloodstoneElements),
    Map(std::rc::Rc<std::cell::RefCell<BloodstoneMap>>),
    ClassRef(&'static str),
    Type(String),
    Object(std::rc::Rc<std::cell::RefCell<BloodstoneObject>>),
    Keyword(&'static str, Box<BloodstoneValue>),
    Function(std::rc::Rc<BloodstoneFunction>),
    Context(std::rc::Rc<BloodstoneContext>),
    Super(std::rc::Rc<BloodstoneContext>),
}

#[allow(dead_code)]
enum BloodstonePanic {
    Raised,
    Returned,
    LoopBreak,
    LoopContinue,
}

#[derive(Clone, Copy)]
#[allow(dead_code)]
enum BloodstoneLoopControl {
    Break,
    Continue,
}

#[derive(Default)]
struct BloodstonePending {
    raised: Option<BloodstoneValue>,
    returned: Option<BloodstoneValue>,
}

std::thread_local! {
    static BLOODSTONE_PENDING: std::cell::RefCell<BloodstonePending> =
        std::cell::RefCell::new(BloodstonePending::default());
}

fn _bloodstone_raise(value: BloodstoneValue) -> ! {
    let BloodstoneValue::Object(object) = &value else {
        eprintln!("bloodstone: raise requires an exception object");
        std::process::exit(1);
    };
    if !_bloodstone_is_a(object.borrow().class, "std::base_exception") {
        eprintln!("bloodstone: raise requires an exception object");
        std::process::exit(1);
    }
    BLOODSTONE_PENDING.with(|pending| {
        let mut pending = pending.borrow_mut();
        pending.returned = None;
        pending.raised = Some(value);
    });
    std::panic::panic_any(BloodstonePanic::Raised)
}

fn _bloodstone_return(value: BloodstoneValue) -> ! {
    BLOODSTONE_PENDING.with(|pending| {
        let mut pending = pending.borrow_mut();
        pending.raised = None;
        pending.returned = Some(value);
    });
    std::panic::panic_any(BloodstonePanic::Returned)
}

#[allow(dead_code)]
fn _bloodstone_loop_control(control: BloodstoneLoopControl) -> ! {
    BLOODSTONE_PENDING.with(|pending| {
        let mut pending = pending.borrow_mut();
        pending.raised = None;
        pending.returned = None;
    });
    let panic = match control {
        BloodstoneLoopControl::Break => BloodstonePanic::LoopBreak,
        BloodstoneLoopControl::Continue => BloodstonePanic::LoopContinue,
    };
    std::panic::panic_any(panic)
}

fn _bloodstone_take_raised(payload: &(dyn std::any::Any + Send)) -> Option<BloodstoneValue> {
    if !matches!(
        payload.downcast_ref::<BloodstonePanic>(),
        Some(BloodstonePanic::Raised)
    ) {
        return None;
    }
    BLOODSTONE_PENDING.with(|pending| pending.borrow_mut().raised.take())
}

fn _bloodstone_take_returned(payload: &(dyn std::any::Any + Send)) -> Option<BloodstoneValue> {
    if !matches!(
        payload.downcast_ref::<BloodstonePanic>(),
        Some(BloodstonePanic::Returned)
    ) {
        return None;
    }
    BLOODSTONE_PENDING.with(|pending| pending.borrow_mut().returned.take())
}

#[allow(dead_code)]
fn _bloodstone_take_loop_control(
    payload: &(dyn std::any::Any + Send),
) -> Option<BloodstoneLoopControl> {
    match payload.downcast_ref::<BloodstonePanic>() {
        Some(BloodstonePanic::LoopBreak) => Some(BloodstoneLoopControl::Break),
        Some(BloodstonePanic::LoopContinue) => Some(BloodstoneLoopControl::Continue),
        _ => None,
    }
}

fn _bloodstone_restore_raised(value: BloodstoneValue) {
    BLOODSTONE_PENDING.with(|pending| pending.borrow_mut().raised = Some(value));
}

fn _bloodstone_selector_type(value: &BloodstoneValue) -> &str {
    let name = match value {
        BloodstoneValue::ClassRef(name) => *name,
        BloodstoneValue::Type(name) => name.as_str(),
        _ => {
            eprintln!("bloodstone: catch selector must be an exception type");
            std::process::exit(1);
        }
    };
    if !_bloodstone_is_a(name, "std::base_exception") {
        eprintln!("bloodstone: catch type '{name}' is not a subtype of 'std::base_exception'");
        std::process::exit(1);
    }
    name
}

fn _bloodstone_exception_matches(exception: &BloodstoneValue, selector: &BloodstoneValue) -> bool {
    let BloodstoneValue::Object(exception) = exception else {
        return false;
    };
    let actual = exception.borrow().class;
    match selector {
        BloodstoneValue::Array(types) => {
            let mut matches = false;
            for ty in types.clone().into_values() {
                let expected = _bloodstone_selector_type(&ty);
                matches |= _bloodstone_is_a(actual, expected);
            }
            matches
        }
        value => _bloodstone_is_a(actual, _bloodstone_selector_type(value)),
    }
}

#[derive(Clone)]
struct BloodstoneProgression {
    start: BloodstoneValue,
    stop: BloodstoneValue,
    step: BloodstoneValue,
    endless: bool,
}

impl BloodstoneProgression {
    fn repr(&self) -> String {
        format!(
            "progression.new({}, {}, {}, endless = {})",
            self.start.clone().repr(),
            self.stop.clone().repr(),
            self.step.clone().repr(),
            self.endless
        )
    }
}

macro_rules! bloodstone_elements {
    ($($variant:ident: $primitive:ty = $name:literal),+ $(,)?) => {
        #[derive(Clone)]
        enum BloodstoneElements {
            Dynamic(Vec<BloodstoneValue>),
            $($variant(Vec<$primitive>),)+
        }

        impl From<Vec<BloodstoneValue>> for BloodstoneElements {
            fn from(values: Vec<BloodstoneValue>) -> Self {
                if let Some(first) = values.first() {
                    let name = first.type_name();
                    if numeric::is_numeric(name)
                        && values.iter().all(|value| value.type_name() == name)
                    {
                        return Self::typed(name, values);
                    }
                }
                Self::Dynamic(values)
            }
        }

        impl BloodstoneElements {
            fn typed(name: &str, values: Vec<BloodstoneValue>) -> Self {
                match name {
                    $($name => Self::$variant(values.into_iter().map(|value| {
                        if let BloodstoneValue::$variant(value) = value {
                            value
                        } else {
                            unreachable!("elements were checked against their type")
                        }
                    }).collect()),)+
                    _ => Self::Dynamic(values),
                }
            }

            fn len(&self) -> usize {
                match self {
                    Self::Dynamic(values) => values.len(),
                    $(Self::$variant(values) => values.len(),)+
                }
            }

            fn get(&self, index: usize) -> Option<BloodstoneValue> {
                match self {
                    Self::Dynamic(values) => values.get(index).cloned(),
                    $(Self::$variant(values) => values.get(index).copied().map(BloodstoneValue::$variant),)+
                }
            }

            fn into_values(self) -> Vec<BloodstoneValue> {
                match self {
                    Self::Dynamic(values) => values,
                    $(Self::$variant(values) => values.into_iter().map(BloodstoneValue::$variant).collect(),)+
                }
            }

            fn push(&mut self, value: BloodstoneValue) {
                match (self, value) {
                    (Self::Dynamic(values), value) => values.push(value),
                    $((Self::$variant(values), BloodstoneValue::$variant(value)) => values.push(value),)+
                    _ => unreachable!("elements were checked against their type"),
                }
            }

            fn replace(&mut self, index: usize, value: BloodstoneValue) -> BloodstoneValue {
                match (self, value) {
                    (Self::Dynamic(values), value) => std::mem::replace(&mut values[index], value),
                    $((Self::$variant(values), BloodstoneValue::$variant(value)) => {
                        BloodstoneValue::$variant(std::mem::replace(&mut values[index], value))
                    },)+
                    _ => unreachable!("elements were checked against their type"),
                }
            }

            fn remove(&mut self, index: usize) -> BloodstoneValue {
                match self {
                    Self::Dynamic(values) => values.remove(index),
                    $(Self::$variant(values) => BloodstoneValue::$variant(values.remove(index)),)+
                }
            }
        }
    };
}

bloodstone_elements! {
    I8: i8 = "i8",
    I16: i16 = "i16",
    I32: i32 = "i32",
    I64: i64 = "i64",
    U8: u8 = "u8",
    U16: u16 = "u16",
    U32: u32 = "u32",
    U64: u64 = "u64",
    F32: f32 = "f32",
    F64: f64 = "f64",
}

#[derive(Clone)]
struct BloodstoneContext {
    receiver: BloodstoneValue,
    origin: Option<(&'static str, &'static str)>,
    scope: Option<(&'static str, bool)>,
}

struct BloodstoneFunction {
    target: BloodstoneFunctionTarget,
    context: std::rc::Rc<BloodstoneContext>,
}

#[allow(dead_code)]
enum BloodstoneFunctionTarget {
    Native(fn(std::rc::Rc<BloodstoneContext>, Vec<BloodstoneValue>) -> BloodstoneValue),
    Closure(
        std::rc::Rc<
            dyn Fn(std::rc::Rc<BloodstoneContext>, Vec<BloodstoneValue>) -> BloodstoneValue,
        >,
    ),
}

#[allow(dead_code)]
fn _bloodstone_method_value(
    call: fn(std::rc::Rc<BloodstoneContext>, Vec<BloodstoneValue>) -> BloodstoneValue,
    context: std::rc::Rc<BloodstoneContext>,
) -> BloodstoneValue {
    BloodstoneValue::Function(std::rc::Rc::new(BloodstoneFunction {
        target: BloodstoneFunctionTarget::Native(call),
        context,
    }))
}

fn _bloodstone_empty_context() -> std::rc::Rc<BloodstoneContext> {
    std::rc::Rc::new(BloodstoneContext {
        receiver: BloodstoneValue::Null,
        origin: None,
        scope: None,
    })
}

fn _bloodstone_receiver_context(receiver: BloodstoneValue) -> std::rc::Rc<BloodstoneContext> {
    std::rc::Rc::new(BloodstoneContext {
        receiver,
        origin: None,
        scope: None,
    })
}

fn _bloodstone_print_arguments(
    name: &str,
    parameter: &str,
    arguments: Vec<BloodstoneValue>,
) -> Vec<BloodstoneValue> {
    let parameters = [arguments::Parameter {
        name: parameter,
        keyword_only: false,
        has_default: false,
        variadic: true,
        callback: false,
    }];
    let mut bound = arguments::bind(
        &parameters,
        arguments.into_iter().map(|value| match value {
            BloodstoneValue::Keyword(name, value) => (Some(name), *value),
            value => (None, value),
        }),
    )
    .unwrap_or_else(|error| {
        eprintln!("bloodstone: {name}: {error}");
        std::process::exit(1);
    });
    match _bloodstone_variadic_argument(bound.values[0].take(), bound.rest) {
        BloodstoneValue::Array(values) => values.into_values(),
        _ => unreachable!(),
    }
}

fn _bloodstone_builtin_println(
    _context: std::rc::Rc<BloodstoneContext>,
    arguments: Vec<BloodstoneValue>,
) -> BloodstoneValue {
    let arguments = _bloodstone_print_arguments("println", "lines", arguments);
    if arguments.is_empty() {
        println!();
    } else {
        for value in arguments {
            println!("{}", value.text());
        }
    }
    BloodstoneValue::Null
}

fn _bloodstone_builtin_print(
    _context: std::rc::Rc<BloodstoneContext>,
    arguments: Vec<BloodstoneValue>,
) -> BloodstoneValue {
    use std::io::{IsTerminal, Write};

    let arguments = _bloodstone_print_arguments("print", "values", arguments);
    if arguments.is_empty() {
        return BloodstoneValue::Null;
    }
    let stdout = std::io::stdout();
    let is_terminal = stdout.is_terminal();
    let mut stdout = stdout.lock();
    for value in arguments {
        write!(stdout, "{}", value.text()).expect("failed printing to stdout");
    }
    if is_terminal {
        stdout.flush().expect("failed flushing stdout");
    }
    BloodstoneValue::Null
}

fn _bloodstone_file_error(operation: &str, error: impl std::fmt::Display) -> ! {
    let message = format!("std::file::{operation}: {error}");
    _bloodstone_raise(_bloodstone_new_exception(
        "std::io_error",
        vec![BloodstoneValue::String(message)],
    ))
}

fn _bloodstone_close_file(
    file: &std::rc::Rc<std::cell::RefCell<BloodstoneFile>>,
) -> std::io::Result<()> {
    use std::io::Write;

    let file = file.borrow_mut().file.take();
    if let Some(mut file) = file {
        file.flush()
    } else {
        Ok(())
    }
}

fn _bloodstone_require_file_mode(
    file: &std::rc::Rc<std::cell::RefCell<BloodstoneFile>>,
    binary: bool,
) {
    let file = file.borrow();
    if file.file.is_none() {
        _bloodstone_file_error("write", "file is closed");
    }
    if file.binary != binary {
        _bloodstone_file_error(
            "write",
            if binary {
                "file is not open in binary mode"
            } else {
                "file is not open in text mode"
            },
        );
    }
}

fn _bloodstone_write_file(file: &std::rc::Rc<std::cell::RefCell<BloodstoneFile>>, bytes: &[u8]) {
    use std::io::Write;

    let result = {
        let mut file = file.borrow_mut();
        match file.file.as_mut() {
            Some(file) => file.write_all(bytes).map_err(|error| error.to_string()),
            None => Err("file is closed".to_owned()),
        }
    };
    if let Err(error) = result {
        _bloodstone_file_error("write", error);
    }
}

fn _bloodstone_file_receiver(
    receiver: &BloodstoneValue,
) -> std::rc::Rc<std::cell::RefCell<BloodstoneFile>> {
    let BloodstoneValue::File(file) = receiver else {
        unreachable!("file methods are only dispatched for file values")
    };
    file.clone()
}

fn _bloodstone_builtin_file_open(
    _context: std::rc::Rc<BloodstoneContext>,
    arguments: Vec<BloodstoneValue>,
) -> BloodstoneValue {
    let parameters = [
        arguments::Parameter {
            name: "path",
            keyword_only: false,
            has_default: false,
            variadic: false,
            callback: false,
        },
        arguments::Parameter {
            name: "io_mode",
            keyword_only: false,
            has_default: false,
            variadic: false,
            callback: false,
        },
        arguments::Parameter {
            name: "fn",
            keyword_only: false,
            has_default: true,
            variadic: false,
            callback: true,
        },
    ];
    let mut bound = arguments::bind(
        &parameters,
        arguments.into_iter().map(|value| match value {
            BloodstoneValue::Keyword(name, value) => (Some(name), *value),
            value => (None, value),
        }),
    )
    .unwrap_or_else(|error| {
        eprintln!("bloodstone: std::file::open: {error}");
        std::process::exit(1);
    });
    let path = _bloodstone_check_type(
        bound.values[0].take().expect("path argument is required"),
        "string",
    );
    let BloodstoneValue::String(path) = path else {
        unreachable!("string type check returns a string")
    };
    let io_mode = _bloodstone_check_type(
        bound.values[1]
            .take()
            .expect("io_mode argument is required"),
        "string",
    );
    let BloodstoneValue::String(io_mode) = io_mode else {
        unreachable!("string type check returns a string")
    };
    let callback = bound.values[2]
        .take()
        .map(|callback| _bloodstone_check_type(callback, "callable"));

    let mut options = std::fs::OpenOptions::new();
    let binary = match io_mode.as_str() {
        "w" | "wt" | "wb" => {
            options.write(true).create(true).truncate(true);
            io_mode == "wb"
        }
        "a" | "at" | "ab" => {
            options.append(true).create(true);
            io_mode == "ab"
        }
        "x" | "xt" | "xb" => {
            options.write(true).create_new(true);
            io_mode == "xb"
        }
        _ => _bloodstone_file_error("open", format!("unsupported output mode '{io_mode}'")),
    };
    let file = options
        .open(&path)
        .unwrap_or_else(|error| _bloodstone_file_error("open", error));
    let file = BloodstoneValue::File(std::rc::Rc::new(std::cell::RefCell::new(BloodstoneFile {
        file: Some(file),
        binary,
    })));
    let Some(callback) = callback else {
        return file;
    };

    let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        _bloodstone_apply(callback, vec![file.clone()])
    }));
    let close_result = match &file {
        BloodstoneValue::File(file) => _bloodstone_close_file(file),
        _ => unreachable!(),
    };
    match outcome {
        Ok(value) => {
            close_result.unwrap_or_else(|error| _bloodstone_file_error("close", error));
            value
        }
        Err(payload) => {
            let _ = close_result;
            std::panic::resume_unwind(payload)
        }
    }
}

fn _bloodstone_builtin_file_print(
    context: std::rc::Rc<BloodstoneContext>,
    arguments: Vec<BloodstoneValue>,
) -> BloodstoneValue {
    let values = _bloodstone_print_arguments("print", "values", arguments);
    let file = _bloodstone_file_receiver(&context.receiver);
    _bloodstone_require_file_mode(&file, false);
    for value in values {
        _bloodstone_write_file(&file, value.text().as_bytes());
    }
    BloodstoneValue::Null
}

fn _bloodstone_builtin_file_println(
    context: std::rc::Rc<BloodstoneContext>,
    arguments: Vec<BloodstoneValue>,
) -> BloodstoneValue {
    let lines = _bloodstone_print_arguments("println", "lines", arguments);
    let file = _bloodstone_file_receiver(&context.receiver);
    _bloodstone_require_file_mode(&file, false);
    if lines.is_empty() {
        _bloodstone_write_file(&file, b"\n");
    } else {
        for line in lines {
            _bloodstone_write_file(&file, line.text().as_bytes());
            _bloodstone_write_file(&file, b"\n");
        }
    }
    BloodstoneValue::Null
}

fn _bloodstone_builtin_file_write(
    context: std::rc::Rc<BloodstoneContext>,
    arguments: Vec<BloodstoneValue>,
) -> BloodstoneValue {
    let parameters = [arguments::Parameter {
        name: "bytes",
        keyword_only: false,
        has_default: false,
        variadic: false,
        callback: false,
    }];
    let mut bound = arguments::bind(
        &parameters,
        arguments.into_iter().map(|value| match value {
            BloodstoneValue::Keyword(name, value) => (Some(name), *value),
            value => (None, value),
        }),
    )
    .unwrap_or_else(|error| {
        eprintln!("bloodstone: write: {error}");
        std::process::exit(1);
    });
    let file = _bloodstone_file_receiver(&context.receiver);
    _bloodstone_require_file_mode(&file, true);
    let value = bound.values[0].take().expect("bytes argument is required");
    let invalid = || -> ! {
        _bloodstone_raise(_bloodstone_new_exception(
            "std::type_error",
            vec![BloodstoneValue::String(
                "file.write requires an array of i8 or u8 values".into(),
            )],
        ))
    };
    let bytes = match value {
        BloodstoneValue::Array(BloodstoneElements::U8(values)) => values,
        BloodstoneValue::Array(BloodstoneElements::I8(values)) => {
            values.into_iter().map(|value| value as u8).collect()
        }
        BloodstoneValue::Array(BloodstoneElements::Dynamic(values)) => values
            .into_iter()
            .map(|value| match value {
                BloodstoneValue::I8(value) => value as u8,
                BloodstoneValue::U8(value) => value,
                _ => invalid(),
            })
            .collect(),
        BloodstoneValue::Array(values) if values.len() == 0 => Vec::new(),
        _ => invalid(),
    };
    _bloodstone_write_file(&file, &bytes);
    BloodstoneValue::Null
}

fn _bloodstone_builtin_file_close(
    context: std::rc::Rc<BloodstoneContext>,
    arguments: Vec<BloodstoneValue>,
) -> BloodstoneValue {
    _bloodstone_arity("close", 0, arguments.len());
    let file = _bloodstone_file_receiver(&context.receiver);
    _bloodstone_close_file(&file).unwrap_or_else(|error| _bloodstone_file_error("close", error));
    BloodstoneValue::Null
}

fn _bloodstone_builtin_file_opened(
    context: std::rc::Rc<BloodstoneContext>,
    arguments: Vec<BloodstoneValue>,
) -> BloodstoneValue {
    _bloodstone_arity("open?", 0, arguments.len());
    let file = _bloodstone_file_receiver(&context.receiver);
    let opened = file.borrow().file.is_some();
    BloodstoneValue::Bool(opened)
}

fn _bloodstone_builtin_file_closed(
    context: std::rc::Rc<BloodstoneContext>,
    arguments: Vec<BloodstoneValue>,
) -> BloodstoneValue {
    _bloodstone_arity("closed?", 0, arguments.len());
    let file = _bloodstone_file_receiver(&context.receiver);
    let closed = file.borrow().file.is_none();
    BloodstoneValue::Bool(closed)
}

macro_rules! bloodstone_builtin_method {
    ($function:ident, $name:literal, $pattern:pat, $expected:literal) => {
        fn $function(
            context: std::rc::Rc<BloodstoneContext>,
            arguments: Vec<BloodstoneValue>,
        ) -> BloodstoneValue {
            if matches!(&context.receiver, $pattern) {
                _bloodstone_invoke(context.receiver.clone(), $name, arguments)
            } else {
                eprintln!(
                    "bloodstone: expected {}, got {}",
                    $expected,
                    context.receiver.kind()
                );
                std::process::exit(1);
            }
        }
    };
}

fn _bloodstone_builtin_concat(
    context: std::rc::Rc<BloodstoneContext>,
    arguments: Vec<BloodstoneValue>,
) -> BloodstoneValue {
    if arguments
        .iter()
        .any(|value| matches!(value, BloodstoneValue::Keyword(..)))
    {
        eprintln!("bloodstone: method 'concat' does not accept keyword arguments");
        std::process::exit(1);
    }
    match &context.receiver {
        BloodstoneValue::String(value) => {
            BloodstoneValue::String(BloodstoneValue::String(value.clone()).concat(arguments))
        }
        other => {
            eprintln!("bloodstone: expected string, got {}", other.kind());
            std::process::exit(1);
        }
    }
}

fn _bloodstone_builtin_fmt(
    context: std::rc::Rc<BloodstoneContext>,
    arguments: Vec<BloodstoneValue>,
) -> BloodstoneValue {
    if arguments
        .iter()
        .any(|value| matches!(value, BloodstoneValue::Keyword("values", _)))
    {
        eprintln!("bloodstone: fmt: unexpected keyword argument 'values'");
        std::process::exit(1);
    }
    let template = match &context.receiver {
        BloodstoneValue::String(value) => value,
        other => {
            eprintln!("bloodstone: expected string, got {}", other.kind());
            std::process::exit(1);
        }
    };
    let parameters = [
        arguments::Parameter {
            name: "values",
            keyword_only: false,
            has_default: false,
            variadic: true,
            callback: false,
        },
        arguments::Parameter {
            name: "kwargs",
            keyword_only: true,
            has_default: true,
            variadic: false,
            callback: false,
        },
    ];
    let mut bound = arguments::bind(
        &parameters,
        arguments.into_iter().map(|value| match value {
            BloodstoneValue::Keyword(name, value) => (Some(name), *value),
            value => (None, value),
        }),
    )
    .unwrap_or_else(|error| {
        eprintln!("bloodstone: fmt: {error}");
        std::process::exit(1);
    });
    let kwargs = match bound.values[1].take() {
        None => None,
        Some(BloodstoneValue::Map(map)) => {
            if map
                .borrow()
                .entries()
                .iter()
                .any(|(key, _)| !matches!(key, BloodstoneValue::String(_)))
            {
                eprintln!("bloodstone: fmt: kwargs keys must be strings");
                std::process::exit(1);
            }
            Some(map)
        }
        Some(other) => {
            eprintln!(
                "bloodstone: fmt: kwargs must be a map, got {}",
                other.kind()
            );
            std::process::exit(1);
        }
    };

    let mut result = String::new();
    let mut chars = template.chars().peekable();
    let mut automatic = None;
    let mut next_index = 0usize;
    while let Some(character) = chars.next() {
        match character {
            '{' if chars.peek() == Some(&'{') => {
                chars.next();
                result.push('{');
            }
            '}' if chars.peek() == Some(&'}') => {
                chars.next();
                result.push('}');
            }
            '{' => {
                let mut field = String::new();
                loop {
                    match chars.next() {
                        Some('}') => break,
                        Some('{') | None => _bloodstone_fmt_error("malformed replacement field"),
                        Some(character) => field.push(character),
                    }
                }
                let value = if field.is_empty() || field.bytes().all(|c| c.is_ascii_digit()) {
                    let is_automatic = field.is_empty();
                    if automatic.is_some_and(|previous| previous != is_automatic) {
                        _bloodstone_fmt_error(
                            "cannot mix automatic and explicit positional fields",
                        );
                    }
                    automatic = Some(is_automatic);
                    let index = if is_automatic {
                        let index = next_index;
                        next_index += 1;
                        index
                    } else {
                        field.parse::<usize>().unwrap_or_else(|_| {
                            _bloodstone_fmt_error("positional index is too large")
                        })
                    };
                    bound.rest.get(index).cloned().unwrap_or_else(|| {
                        _bloodstone_fmt_error(&format!("missing positional argument {index}"))
                    })
                } else {
                    let identifier = field
                        .strip_suffix('?')
                        .or_else(|| field.strip_suffix('!'))
                        .unwrap_or(&field);
                    let mut name = identifier.bytes();
                    if !matches!(name.next(), Some(c) if c.is_ascii_alphabetic() || c == b'_')
                        || !name.all(|c| c.is_ascii_alphanumeric() || c == b'_')
                    {
                        _bloodstone_fmt_error("invalid replacement field");
                    }
                    kwargs
                        .as_ref()
                        .and_then(|map| {
                            let map = map.borrow();
                            map.position(&BloodstoneValue::String(field.clone()))
                                .and_then(|index| map.values.get(index))
                        })
                        .unwrap_or_else(|| {
                            _bloodstone_fmt_error(&format!("missing named argument '{field}'"))
                        })
                };
                result.push_str(&value.text());
            }
            '}' => _bloodstone_fmt_error("unmatched closing brace"),
            character => result.push(character),
        }
    }
    BloodstoneValue::String(result)
}

fn _bloodstone_fmt_error(message: &str) -> ! {
    eprintln!("bloodstone: fmt: {message}");
    std::process::exit(1);
}

bloodstone_builtin_method!(
    _bloodstone_builtin_length,
    "length",
    BloodstoneValue::Array(_) | BloodstoneValue::Map(_),
    "array or map"
);
bloodstone_builtin_method!(
    _bloodstone_builtin_insert,
    "insert",
    BloodstoneValue::Map(_),
    "map"
);
bloodstone_builtin_method!(
    _bloodstone_builtin_remove,
    "remove",
    BloodstoneValue::Map(_),
    "map"
);

macro_rules! bloodstone_iterator {
    ($function:ident, $name:literal) => {
        fn $function(
            context: std::rc::Rc<BloodstoneContext>,
            arguments: Vec<BloodstoneValue>,
        ) -> BloodstoneValue {
            _bloodstone_iterate(context.receiver.clone(), $name, arguments)
        }
    };
}

bloodstone_iterator!(_bloodstone_builtin_each, "each");
bloodstone_iterator!(_bloodstone_builtin_each_index, "each_index");
bloodstone_iterator!(_bloodstone_builtin_each_with_index, "each_with_index");
bloodstone_iterator!(_bloodstone_builtin_each_pair, "each_pair");
bloodstone_iterator!(_bloodstone_builtin_each_key, "each_key");
bloodstone_iterator!(_bloodstone_builtin_each_value, "each_value");
bloodstone_iterator!(_bloodstone_builtin_each_char, "each_char");
bloodstone_iterator!(_bloodstone_builtin_each_grapheme, "each_grapheme");

struct BloodstoneMapIteration(std::rc::Rc<std::cell::RefCell<BloodstoneMap>>);

impl Drop for BloodstoneMapIteration {
    fn drop(&mut self) {
        self.0.borrow_mut().iterations -= 1;
    }
}

fn _bloodstone_iterate(
    receiver: BloodstoneValue,
    name: &str,
    arguments: Vec<BloodstoneValue>,
) -> BloodstoneValue {
    let parameters = [arguments::Parameter {
        name: "callable",
        keyword_only: false,
        has_default: false,
        variadic: false,
        callback: true,
    }];
    let mut bound = arguments::bind(
        &parameters,
        arguments.into_iter().map(|value| match value {
            BloodstoneValue::Keyword(name, value) => (Some(name), *value),
            value => (None, value),
        }),
    )
    .unwrap_or_else(|error| {
        eprintln!("bloodstone: {name}: {error}");
        std::process::exit(1);
    });
    let callback =
        _bloodstone_check_type(bound.values[0].take().expect("argument bound"), "callable");
    match &receiver {
        BloodstoneValue::String(value) => match name {
            "each_char" => {
                for character in value.chars() {
                    _bloodstone_apply(callback.clone(), vec![BloodstoneValue::Char(character)]);
                }
            }
            #[cfg(bloodstone_graphemes)]
            "each_grapheme" => {
                for grapheme in
                    unicode_segmentation::UnicodeSegmentation::graphemes(value.as_str(), true)
                {
                    _bloodstone_apply(
                        callback.clone(),
                        vec![BloodstoneValue::String(grapheme.to_owned())],
                    );
                }
            }
            _ => unreachable!(),
        },
        BloodstoneValue::Array(values) => {
            for index in 0..values.len() {
                let value = values.get(index).expect("index in bounds");
                let args = match name {
                    "each" => vec![value],
                    "each_index" => vec![BloodstoneValue::U64(index as u64)],
                    "each_with_index" => vec![value, BloodstoneValue::U64(index as u64)],
                    _ => unreachable!(),
                };
                _bloodstone_apply(callback.clone(), args);
            }
        }
        BloodstoneValue::Map(map) => {
            let keys = {
                let mut map = map.borrow_mut();
                map.iterations += 1;
                (0..map.keys.len())
                    .map(|index| map.keys.get(index).expect("index in bounds"))
                    .collect::<Vec<_>>()
            };
            let _iteration = BloodstoneMapIteration(map.clone());
            let mut index = 0u64;
            for key in keys {
                let value = {
                    let map = map.borrow();
                    map.position(&key)
                        .and_then(|position| map.values.get(position))
                };
                let Some(value) = value else { continue };
                let args = match name {
                    "each" | "each_pair" => vec![key, value],
                    "each_key" => vec![key],
                    "each_value" => vec![value],
                    "each_with_index" => vec![
                        BloodstoneValue::Array(vec![key, value].into()),
                        BloodstoneValue::U64(index),
                    ],
                    _ => unreachable!(),
                };
                _bloodstone_apply(callback.clone(), args);
                index += 1;
            }
        }
        _ => unreachable!(),
    }
    receiver
}

bloodstone_builtin_method!(
    _bloodstone_builtin_new,
    "new",
    BloodstoneValue::ClassRef(_) | BloodstoneValue::Type(_),
    "class or type"
);

#[cfg(bloodstone_timestamp)]
bloodstone_builtin_method!(
    _bloodstone_builtin_timestamp_parse,
    "parse",
    BloodstoneValue::Type(_),
    "type"
);
#[cfg(bloodstone_timestamp)]
bloodstone_builtin_method!(
    _bloodstone_builtin_timestamp_from_second,
    "from_second",
    BloodstoneValue::Type(_),
    "type"
);
#[cfg(bloodstone_timestamp)]
bloodstone_builtin_method!(
    _bloodstone_builtin_timestamp_from_millisecond,
    "from_millisecond",
    BloodstoneValue::Type(_),
    "type"
);
#[cfg(bloodstone_timestamp)]
bloodstone_builtin_method!(
    _bloodstone_builtin_timestamp_from_microsecond,
    "from_microsecond",
    BloodstoneValue::Type(_),
    "type"
);
#[cfg(bloodstone_timestamp)]
bloodstone_builtin_method!(
    _bloodstone_builtin_timestamp_from_nanosecond,
    "from_nanosecond",
    BloodstoneValue::Type(_),
    "type"
);
#[cfg(bloodstone_timestamp)]
bloodstone_builtin_method!(
    _bloodstone_builtin_timestamp_now,
    "now",
    BloodstoneValue::Type(_),
    "type"
);

fn _bloodstone_timestamp_method(
    receiver: &BloodstoneValue,
    name: &str,
) -> Option<fn(std::rc::Rc<BloodstoneContext>, Vec<BloodstoneValue>) -> BloodstoneValue> {
    #[cfg(bloodstone_timestamp)]
    if matches!(receiver, BloodstoneValue::Type(ty) if ty == "std::time::timestamp") {
        return match name {
            "parse" => Some(_bloodstone_builtin_timestamp_parse),
            "from_second" => Some(_bloodstone_builtin_timestamp_from_second),
            "from_millisecond" => Some(_bloodstone_builtin_timestamp_from_millisecond),
            "from_microsecond" => Some(_bloodstone_builtin_timestamp_from_microsecond),
            "from_nanosecond" => Some(_bloodstone_builtin_timestamp_from_nanosecond),
            "now" => Some(_bloodstone_builtin_timestamp_now),
            _ => None,
        };
    }
    let _ = (receiver, name);
    None
}

fn _bloodstone_builtin_special(
    context: std::rc::Rc<BloodstoneContext>,
    arguments: Vec<BloodstoneValue>,
    name: &str,
) -> BloodstoneValue {
    if arguments
        .iter()
        .any(|value| matches!(value, BloodstoneValue::Keyword(..)))
    {
        eprintln!("bloodstone: method '{name}' does not accept keyword arguments");
        std::process::exit(1);
    }
    _bloodstone_arity(name, 0, arguments.len());
    let text = match &context.receiver {
        BloodstoneValue::Object(object) => format!("#<{}>", object.borrow().class),
        BloodstoneValue::ClassRef(class) => format!("#<Class:{class}>"),
        value if name == "$str" => value.clone().text(),
        value => value.clone().repr(),
    };
    BloodstoneValue::String(text)
}

fn _bloodstone_builtin_str(
    context: std::rc::Rc<BloodstoneContext>,
    arguments: Vec<BloodstoneValue>,
) -> BloodstoneValue {
    _bloodstone_builtin_special(context, arguments, "$str")
}

fn _bloodstone_builtin_repr(
    context: std::rc::Rc<BloodstoneContext>,
    arguments: Vec<BloodstoneValue>,
) -> BloodstoneValue {
    _bloodstone_builtin_special(context, arguments, "$repr")
}

fn _bloodstone_call_bound(
    call: impl Fn(std::rc::Rc<BloodstoneContext>, Vec<BloodstoneValue>) -> BloodstoneValue,
    mut context: std::rc::Rc<BloodstoneContext>,
    arguments: Vec<BloodstoneValue>,
) -> BloodstoneValue {
    let mut remaining = Vec::new();
    for argument in arguments {
        match argument {
            BloodstoneValue::Keyword("$context", value) => match *value {
                BloodstoneValue::Context(value) => {
                    context = std::rc::Rc::new(BloodstoneContext {
                        receiver: value.receiver.clone(),
                        origin: value.origin,
                        scope: context.scope,
                    });
                }
                other => {
                    eprintln!("bloodstone: expected context, got {}", other.kind());
                    std::process::exit(1);
                }
            },
            value => remaining.push(value),
        }
    }
    call(context, remaining)
}

fn _bloodstone_apply(
    function: BloodstoneValue,
    arguments: Vec<BloodstoneValue>,
) -> BloodstoneValue {
    match function {
        BloodstoneValue::Function(function) => match &function.target {
            BloodstoneFunctionTarget::Native(call) => {
                _bloodstone_call_bound(*call, function.context.clone(), arguments)
            }
            BloodstoneFunctionTarget::Closure(call) => {
                _bloodstone_call_bound(&**call, function.context.clone(), arguments)
            }
        },
        value if _bloodstone_is_callable(&value) => {
            _bloodstone_apply(_bloodstone_get_member(value, "new"), arguments)
        }
        other => {
            eprintln!("bloodstone: {} is not callable", other.kind());
            std::process::exit(1);
        }
    }
}

fn _bloodstone_is_callable(value: &BloodstoneValue) -> bool {
    match value {
        BloodstoneValue::Function(_) | BloodstoneValue::ClassRef(_) => true,
        BloodstoneValue::Type(name) => {
            matches!(
                name.as_str(),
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
                    | "progression"
                    | "std::time::timestamp"
            ) || name.starts_with("array<")
                || _bloodstone_map_type(name).is_some()
        }
        _ => false,
    }
}

fn _bloodstone_context(
    receiver: BloodstoneValue,
    owner: &'static str,
    kind: &'static str,
) -> std::rc::Rc<BloodstoneContext> {
    let scope = match &receiver {
        BloodstoneValue::Object(object) => Some((object.borrow().class, false)),
        BloodstoneValue::ClassRef(class) => Some((*class, true)),
        _ => None,
    };
    let scope = scope.map(|(class, class_side)| {
        let class = if kind == "mixin" {
            _bloodstone_mixin_scope(class, class_side, owner)
        } else {
            owner
        };
        (class, class_side)
    });
    std::rc::Rc::new(BloodstoneContext {
        receiver,
        origin: Some((owner, kind)),
        scope,
    })
}

#[allow(dead_code)]
fn _bloodstone_unbound_context(
    class: &'static str,
    owner: &'static str,
    kind: &'static str,
) -> std::rc::Rc<BloodstoneContext> {
    let class = if kind == "mixin" {
        _bloodstone_mixin_scope(class, false, owner)
    } else {
        owner
    };
    std::rc::Rc::new(BloodstoneContext {
        receiver: BloodstoneValue::Null,
        origin: None,
        scope: Some((class, false)),
    })
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum BloodstoneMapKind {
    Literal,
    Fixed,
    FixedMutable,
    Mutable,
}

struct BloodstoneMap {
    kind: BloodstoneMapKind,
    iterations: usize,
    key_type: String,
    value_type: String,
    keys: BloodstoneElements,
    values: BloodstoneElements,
}

impl BloodstoneMap {
    fn entries(&self) -> Vec<(BloodstoneValue, BloodstoneValue)> {
        (0..self.keys.len())
            .map(|index| {
                (
                    self.keys.get(index).expect("key index is in bounds"),
                    self.values.get(index).expect("value index is in bounds"),
                )
            })
            .collect()
    }

    fn position(&self, key: &BloodstoneValue) -> Option<usize> {
        if let BloodstoneElements::Dynamic(keys) = &self.keys {
            keys.iter()
                .position(|existing| _bloodstone_key_eq(existing, key))
        } else {
            (0..self.keys.len()).find(|index| {
                _bloodstone_key_eq(&self.keys.get(*index).expect("key index is in bounds"), key)
            })
        }
    }
}

#[allow(dead_code)]
struct BloodstoneObject {
    class: &'static str,
    fields: std::collections::HashMap<&'static str, BloodstoneField>,
}

struct BloodstoneFile {
    file: Option<std::fs::File>,
    binary: bool,
}

struct BloodstoneField {
    mutable: bool,
    value: BloodstoneValue,
    type_name: Option<&'static str>,
}

fn _bloodstone_map_type(name: &str) -> Option<(BloodstoneMapKind, &str, &str)> {
    for (kind, prefix) in [
        (BloodstoneMapKind::FixedMutable, "map_fixed_mut<"),
        (BloodstoneMapKind::Fixed, "map_fixed<"),
        (BloodstoneMapKind::Mutable, "map_mut<"),
    ] {
        let Some(arguments) = name
            .strip_prefix(prefix)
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

fn _bloodstone_map_literal(entries: Vec<(BloodstoneValue, BloodstoneValue)>) -> BloodstoneValue {
    let mut unique = Vec::new();
    for (key, value) in entries {
        if let Some((_, previous)) = unique
            .iter_mut()
            .find(|(existing, _)| _bloodstone_key_eq(existing, &key))
        {
            *previous = value;
        } else {
            unique.push((key, value));
        }
    }
    let (keys, values): (Vec<_>, Vec<_>) = unique.into_iter().unzip();
    BloodstoneValue::Map(std::rc::Rc::new(std::cell::RefCell::new(BloodstoneMap {
        kind: BloodstoneMapKind::Literal,
        iterations: 0,
        key_type: "any".into(),
        value_type: "any".into(),
        keys: keys.into(),
        values: values.into(),
    })))
}

fn _bloodstone_type_value(value: BloodstoneValue) -> String {
    match value {
        BloodstoneValue::Type(name) => name,
        BloodstoneValue::ClassRef(name) => name.to_owned(),
        other => {
            eprintln!("bloodstone: expected type, got {}", other.kind());
            std::process::exit(1);
        }
    }
}

fn _bloodstone_parameterized_type(name: &str, arguments: Vec<BloodstoneValue>) -> BloodstoneValue {
    let expected = if name == "array" { 1 } else { 2 };
    _bloodstone_arity(name, expected, arguments.len());
    let arguments: Vec<_> = arguments.into_iter().map(_bloodstone_type_value).collect();
    if name != "array"
        && !matches!(
            arguments[0].as_str(),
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
    {
        eprintln!("bloodstone: invalid map key type {}", arguments[0]);
        std::process::exit(1);
    }
    BloodstoneValue::Type(format!("{name}<{}>", arguments.join(", ")))
}

fn _bloodstone_new_collection(ty: &str, arguments: Vec<BloodstoneValue>) -> BloodstoneValue {
    if matches!(
        ty,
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
    ) {
        return _bloodstone_new_exception(ty, arguments);
    }
    #[cfg(bloodstone_timestamp)]
    if ty == "std::time::timestamp" {
        return _bloodstone_new_timestamp(arguments);
    }
    if ty == "progression" {
        return _bloodstone_new_progression(arguments);
    }
    if ty.starts_with("array<") {
        let mut values = Vec::new();
        let mut keyword = false;
        for argument in arguments {
            match argument {
                BloodstoneValue::Keyword("values", value) if values.is_empty() && !keyword => {
                    if let BloodstoneValue::Array(items) = *value {
                        values = items.into_values();
                        keyword = true;
                    } else {
                        eprintln!("bloodstone: array values must be an array");
                        std::process::exit(1);
                    }
                }
                BloodstoneValue::Keyword(..) => {
                    eprintln!("bloodstone: invalid array constructor keyword");
                    std::process::exit(1);
                }
                value if !keyword => values.push(value),
                _ => {
                    eprintln!("bloodstone: cannot combine positional values and values keyword");
                    std::process::exit(1);
                }
            }
        }
        return _bloodstone_check_type(BloodstoneValue::Array(values.into()), ty);
    }
    if _bloodstone_map_type(ty).is_some() {
        let entries = match arguments.as_slice() {
            [BloodstoneValue::Map(map)] => map.borrow().entries(),
            [BloodstoneValue::Keyword("values", value)] => {
                let BloodstoneValue::Array(pairs) = value.as_ref() else {
                    eprintln!("bloodstone: map values must be an array of pairs");
                    std::process::exit(1);
                };
                pairs
                    .clone()
                    .into_values()
                    .into_iter()
                    .map(|pair| {
                        if let BloodstoneValue::Array(pair) = pair {
                            let pair = pair.into_values();
                            if let [key, value] = pair.as_slice() {
                                return (key.clone(), value.clone());
                            }
                        }
                        eprintln!("bloodstone: map values must contain two-element arrays");
                        std::process::exit(1);
                    })
                    .collect()
            }
            _ => {
                if arguments.len() % 2 != 0
                    || arguments
                        .iter()
                        .any(|value| matches!(value, BloodstoneValue::Keyword(..)))
                {
                    eprintln!("bloodstone: map constructor requires key-value pairs");
                    std::process::exit(1);
                }
                let mut arguments = arguments.into_iter();
                let mut entries = Vec::new();
                while let Some(key) = arguments.next() {
                    entries.push((key, arguments.next().expect("even argument count")));
                }
                entries
            }
        };
        return _bloodstone_check_type(_bloodstone_map_literal(entries), ty);
    }
    eprintln!("bloodstone: {ty} is not a collection type");
    std::process::exit(1);
}

fn _bloodstone_new_progression(arguments: Vec<BloodstoneValue>) -> BloodstoneValue {
    let parameters = ["start", "stop", "step", "endless"].map(|name| arguments::Parameter {
        name,
        keyword_only: false,
        has_default: name != "start",
        variadic: false,
        callback: false,
    });
    let mut bound = arguments::bind(
        &parameters,
        arguments.into_iter().map(|value| match value {
            BloodstoneValue::Keyword(name, value) => (Some(name), *value),
            value => (None, value),
        }),
    )
    .unwrap_or_else(|error| _bloodstone_math_error(&format!("progression.new: {error}")))
    .values
    .into_iter();
    let start = bound.next().flatten().expect("required start");
    let stop = bound
        .next()
        .flatten()
        .filter(|v| !matches!(v, BloodstoneValue::Null));
    let step = bound.next().flatten();
    let endless = match bound.next().flatten() {
        Some(BloodstoneValue::Bool(value)) => value,
        Some(value) => _bloodstone_math_error(&format!(
            "progression.new: endless must be bool, got {}",
            value.type_name()
        )),
        None => stop.is_none(),
    };
    let integer = |name: &str, value: &BloodstoneValue| {
        _bloodstone_integer(value).unwrap_or_else(|| {
            _bloodstone_math_error(&format!(
                "progression.new: {name} must be an integer, got {}",
                value.type_name()
            ))
        })
    };
    let start_number = integer("start", &start);
    let stop_number = stop.as_ref().map(|value| integer("stop", value));
    let step_number = step
        .as_ref()
        .map(|value| integer("step", value))
        .unwrap_or(1);
    if step_number == 0 {
        _bloodstone_math_error("progression.new: step must not be zero");
    }
    if endless {
        if stop_number.is_some_and(|stop| stop != start_number) {
            _bloodstone_math_error("progression.new: endless stop must be null or equal to start");
        }
    } else if stop_number.is_none() {
        _bloodstone_math_error("progression.new: finite progression requires a stop");
    }
    let mut ty = start.type_name();
    for value in stop.iter().chain(step.iter()) {
        ty = numeric::result_type(numeric::Op::Add, ty, value.type_name())
            .unwrap_or_else(|error| _bloodstone_math_error(&format!("progression.new: {error}")));
    }
    let convert = |value| _bloodstone_try_integer(value, ty).expect("common integer type");
    BloodstoneValue::Progression(Box::new(BloodstoneProgression {
        start: convert(start_number),
        stop: convert(if endless {
            start_number
        } else {
            stop_number.expect("finite stop")
        }),
        step: convert(step_number),
        endless,
    }))
}

#[cfg(bloodstone_timestamp)]
fn _bloodstone_new_timestamp(arguments: Vec<BloodstoneValue>) -> BloodstoneValue {
    let parameters = ["second", "nanosecond"].map(|name| arguments::Parameter {
        name,
        keyword_only: false,
        has_default: false,
        variadic: false,
        callback: false,
    });
    let bound = arguments::bind(
        &parameters,
        arguments.into_iter().map(|value| match value {
            BloodstoneValue::Keyword(name, value) => (Some(name), *value),
            value => (None, value),
        }),
    )
    .unwrap_or_else(|error| {
        eprintln!("bloodstone: timestamp.new: {error}");
        std::process::exit(1)
    });
    let mut values = bound.values.into_iter().map(|value| {
        let value = value.expect("required argument");
        _bloodstone_integer(&value).unwrap_or_else(|| {
            eprintln!(
                "bloodstone: timestamp.new requires integer arguments, got {}",
                value.type_name()
            );
            std::process::exit(1)
        })
    });
    let second = i64::try_from(values.next().expect("second")).unwrap_or_else(|_| {
        eprintln!("bloodstone: timestamp.new second is out of range");
        std::process::exit(1)
    });
    let nanosecond = i32::try_from(values.next().expect("nanosecond")).unwrap_or_else(|_| {
        eprintln!("bloodstone: timestamp.new nanosecond is out of range");
        std::process::exit(1)
    });
    BloodstoneValue::Timestamp(
        jiff::Timestamp::new(second, nanosecond).unwrap_or_else(|error| {
            eprintln!("bloodstone: timestamp.new: {error}");
            std::process::exit(1)
        }),
    )
}

#[allow(unreachable_code)]
fn _bloodstone_timestamp_construct(name: &str, arguments: Vec<BloodstoneValue>) -> BloodstoneValue {
    #[cfg(bloodstone_timestamp)]
    {
        let parameter = match name {
            "parse" => Some("text"),
            "from_second" => Some("second"),
            "from_millisecond" => Some("millisecond"),
            "from_microsecond" => Some("microsecond"),
            "from_nanosecond" => Some("nanosecond"),
            "now" => None,
            _ => unreachable!(),
        };
        let parameters: Vec<_> = parameter
            .into_iter()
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
            arguments.into_iter().map(|value| match value {
                BloodstoneValue::Keyword(name, value) => (Some(name), *value),
                value => (None, value),
            }),
        )
        .unwrap_or_else(|error| {
            eprintln!("bloodstone: timestamp.{name}: {error}");
            std::process::exit(1)
        });
        if name == "now" {
            return BloodstoneValue::Timestamp(
                jiff::Timestamp::try_from(std::time::SystemTime::now()).unwrap_or_else(|error| {
                    eprintln!("bloodstone: timestamp.now: {error}");
                    std::process::exit(1)
                }),
            );
        }
        let value = bound
            .values
            .into_iter()
            .next()
            .flatten()
            .expect("required argument");
        let result = if name == "parse" {
            match value {
                BloodstoneValue::String(text) => text.parse::<jiff::Timestamp>(),
                other => _bloodstone_raise(_bloodstone_new_exception(
                    "std::type_error",
                    vec![BloodstoneValue::String(format!(
                        "timestamp.parse requires a string, got {}",
                        other.type_name()
                    ))],
                )),
            }
        } else {
            let integer = _bloodstone_integer(&value).unwrap_or_else(|| {
                _bloodstone_raise(_bloodstone_new_exception(
                    "std::type_error",
                    vec![BloodstoneValue::String(format!(
                        "timestamp.{name} requires an integer, got {}",
                        value.type_name()
                    ))],
                ))
            });
            if name == "from_nanosecond" {
                jiff::Timestamp::from_nanosecond(integer)
            } else {
                let integer = i64::try_from(integer).unwrap_or_else(|_| {
                    _bloodstone_raise(_bloodstone_new_exception(
                        "std::range_error",
                        vec![BloodstoneValue::String(format!(
                            "timestamp.{name} argument is out of range"
                        ))],
                    ))
                });
                match name {
                    "from_second" => jiff::Timestamp::from_second(integer),
                    "from_millisecond" => jiff::Timestamp::from_millisecond(integer),
                    "from_microsecond" => jiff::Timestamp::from_microsecond(integer),
                    _ => unreachable!(),
                }
            }
        };
        return BloodstoneValue::Timestamp(result.unwrap_or_else(|error| {
            let ty = if name == "parse" {
                "std::parse_error"
            } else {
                "std::range_error"
            };
            _bloodstone_raise(_bloodstone_new_exception(
                ty,
                vec![BloodstoneValue::String(format!(
                    "timestamp.{name}: {error}"
                ))],
            ))
        }));
    }
    let _ = (name, arguments);
    unreachable!()
}

fn _bloodstone_variadic_argument(
    keyword: Option<BloodstoneValue>,
    rest: Vec<BloodstoneValue>,
) -> BloodstoneValue {
    match keyword {
        Some(value @ BloodstoneValue::Array(_)) => value,
        Some(value) => {
            eprintln!("bloodstone: expected array, got {}", value.kind());
            std::process::exit(1);
        }
        None => BloodstoneValue::Array(rest.into()),
    }
}

#[allow(dead_code)]
fn _bloodstone_check_type(value: BloodstoneValue, expected: &str) -> BloodstoneValue {
    if let Some(element) = expected
        .strip_prefix("array<")
        .and_then(|s| s.strip_suffix('>'))
    {
        if let BloodstoneValue::Array(values) = value {
            return BloodstoneValue::Array(BloodstoneElements::typed(
                element,
                values
                    .into_values()
                    .into_iter()
                    .map(|value| _bloodstone_check_type(value, element))
                    .collect(),
            ));
        }
    }
    if let Some((kind, key_type, value_type)) = _bloodstone_map_type(expected) {
        if let BloodstoneValue::Map(map) = &value {
            let (current_kind, current_key_type, current_value_type, entries) = {
                let map = map.borrow();
                (
                    map.kind,
                    map.key_type.clone(),
                    map.value_type.clone(),
                    map.entries(),
                )
            };
            if current_kind == BloodstoneMapKind::Literal {
                let mut converted = Vec::new();
                for (key, value) in entries {
                    let key = _bloodstone_check_type(key, key_type);
                    let value = _bloodstone_check_type(value, value_type);
                    if let Some((_, previous)) = converted
                        .iter_mut()
                        .find(|(existing, _)| _bloodstone_key_eq(existing, &key))
                    {
                        *previous = value;
                    } else {
                        converted.push((key, value));
                    }
                }
                {
                    let mut map = map.borrow_mut();
                    map.kind = kind;
                    map.key_type = key_type.to_owned();
                    map.value_type = value_type.to_owned();
                    let (keys, values): (Vec<_>, Vec<_>) = converted.into_iter().unzip();
                    map.keys = BloodstoneElements::typed(key_type, keys);
                    map.values = BloodstoneElements::typed(value_type, values);
                }
                return value;
            }
            if current_kind == kind
                && current_key_type == key_type
                && current_value_type == value_type
            {
                return value;
            }
        }
    }
    let matches = match (expected, &value) {
        #[cfg(bloodstone_timestamp)]
        ("std::time::timestamp", BloodstoneValue::Timestamp(_)) => true,
        ("any", _)
        | ("null_type", BloodstoneValue::Null)
        | ("bool", BloodstoneValue::Bool(_))
        | ("char", BloodstoneValue::Char(_))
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
        ("progression", BloodstoneValue::Progression(_)) => true,
        (name, BloodstoneValue::Object(object)) => _bloodstone_is_a(object.borrow().class, name),
        ("class", BloodstoneValue::ClassRef(_)) => true,
        ("type", BloodstoneValue::Type(_) | BloodstoneValue::ClassRef(_)) => true,
        ("func", BloodstoneValue::Function(_)) => true,
        ("callable", value) => _bloodstone_is_callable(value),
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
    match receiver {
        BloodstoneValue::Array(values) => {
            let Some(index) =
                _bloodstone_integer(&index).and_then(|value| usize::try_from(value).ok())
            else {
                eprintln!("bloodstone: array index must be a non-negative integer");
                std::process::exit(1);
            };
            values.get(index).unwrap_or_else(|| {
                eprintln!(
                    "bloodstone: array index {index} out of bounds for length {}",
                    values.len()
                );
                std::process::exit(1);
            })
        }
        BloodstoneValue::Map(map) => {
            let key_type = map.borrow().key_type.clone();
            let key = _bloodstone_check_type(index, &key_type);
            let map = map.borrow();
            map.position(&key)
                .and_then(|index| map.values.get(index))
                .unwrap_or_else(|| {
                    eprintln!("bloodstone: map key not found");
                    std::process::exit(1);
                })
        }
        other => {
            eprintln!(
                "bloodstone: cannot index {}; expected array or map",
                other.kind()
            );
            std::process::exit(1);
        }
    }
}

fn _bloodstone_key_eq(left: &BloodstoneValue, right: &BloodstoneValue) -> bool {
    match (left, right) {
        (BloodstoneValue::Null, BloodstoneValue::Null) => true,
        (BloodstoneValue::Bool(left), BloodstoneValue::Bool(right)) => left == right,
        (BloodstoneValue::Char(left), BloodstoneValue::Char(right)) => left == right,
        (BloodstoneValue::String(left), BloodstoneValue::String(right)) => left == right,
        (BloodstoneValue::I8(left), BloodstoneValue::I8(right)) => left == right,
        (BloodstoneValue::I16(left), BloodstoneValue::I16(right)) => left == right,
        (BloodstoneValue::I32(left), BloodstoneValue::I32(right)) => left == right,
        (BloodstoneValue::I64(left), BloodstoneValue::I64(right)) => left == right,
        (BloodstoneValue::U8(left), BloodstoneValue::U8(right)) => left == right,
        (BloodstoneValue::U16(left), BloodstoneValue::U16(right)) => left == right,
        (BloodstoneValue::U32(left), BloodstoneValue::U32(right)) => left == right,
        (BloodstoneValue::U64(left), BloodstoneValue::U64(right)) => left == right,
        (BloodstoneValue::F32(left), BloodstoneValue::F32(right)) => {
            left == right || (left.is_nan() && right.is_nan())
        }
        (BloodstoneValue::F64(left), BloodstoneValue::F64(right)) => {
            left == right || (left.is_nan() && right.is_nan())
        }
        _ => false,
    }
}

fn _bloodstone_map_set(
    receiver: BloodstoneValue,
    key: BloodstoneValue,
    value: BloodstoneValue,
) -> BloodstoneValue {
    let BloodstoneValue::Map(map) = receiver else {
        eprintln!("bloodstone: indexed assignment requires a mutable map");
        std::process::exit(1);
    };
    let (kind, key_type, value_type) = {
        let map = map.borrow();
        (map.kind, map.key_type.clone(), map.value_type.clone())
    };
    if kind == BloodstoneMapKind::Fixed {
        eprintln!("bloodstone: cannot modify map_fixed");
        std::process::exit(1);
    }
    if kind == BloodstoneMapKind::Literal {
        eprintln!("bloodstone: map literal must have an explicit map type");
        std::process::exit(1);
    }
    let key = _bloodstone_check_type(key, &key_type);
    let value = _bloodstone_check_type(value, &value_type);
    let mut map = map.borrow_mut();
    if let Some(index) = map.position(&key) {
        map.values.replace(index, value.clone());
    } else if kind == BloodstoneMapKind::Mutable {
        if map.iterations != 0 {
            eprintln!("bloodstone: cannot add a map key during iteration");
            std::process::exit(1);
        }
        map.keys.push(key);
        map.values.push(value.clone());
    } else {
        eprintln!("bloodstone: cannot add a key to map_fixed_mut");
        std::process::exit(1);
    }
    value
}

fn _bloodstone_map_insert(
    receiver: BloodstoneValue,
    key: BloodstoneValue,
    value: BloodstoneValue,
) -> BloodstoneValue {
    let BloodstoneValue::Map(map) = receiver else {
        eprintln!("bloodstone: insert requires map_mut");
        std::process::exit(1);
    };
    let (kind, key_type, value_type) = {
        let map = map.borrow();
        (map.kind, map.key_type.clone(), map.value_type.clone())
    };
    if kind != BloodstoneMapKind::Mutable {
        eprintln!("bloodstone: insert is only available on map_mut");
        std::process::exit(1);
    }
    let key = _bloodstone_check_type(key, &key_type);
    let value = _bloodstone_check_type(value, &value_type);
    let mut map = map.borrow_mut();
    if let Some(index) = map.position(&key) {
        map.values.replace(index, value)
    } else {
        if map.iterations != 0 {
            eprintln!("bloodstone: cannot add a map key during iteration");
            std::process::exit(1);
        }
        map.keys.push(key);
        map.values.push(value);
        BloodstoneValue::Null
    }
}

fn _bloodstone_map_remove(receiver: BloodstoneValue, key: BloodstoneValue) -> BloodstoneValue {
    let BloodstoneValue::Map(map) = receiver else {
        eprintln!("bloodstone: remove requires map_mut");
        std::process::exit(1);
    };
    let (kind, key_type) = {
        let map = map.borrow();
        (map.kind, map.key_type.clone())
    };
    if kind != BloodstoneMapKind::Mutable {
        eprintln!("bloodstone: remove is only available on map_mut");
        std::process::exit(1);
    }
    let key = _bloodstone_check_type(key, &key_type);
    let mut map = map.borrow_mut();
    if let Some(index) = map.position(&key) {
        map.keys.remove(index);
        map.values.remove(index)
    } else {
        BloodstoneValue::Null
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
    let ty = if message == "division by zero" {
        "std::zero_division_error"
    } else if message.contains("overflow") {
        "std::overflow_error"
    } else {
        "std::arithmetic_error"
    };
    _bloodstone_raise(_bloodstone_new_exception(
        ty,
        vec![BloodstoneValue::String(message.to_owned())],
    ))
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
    if op.is_comparison() {
        let ordering = if ty == "f32" {
            _bloodstone_float32(&left).partial_cmp(&_bloodstone_float32(&right))
        } else if ty == "f64" {
            _bloodstone_float64(&left).partial_cmp(&_bloodstone_float64(&right))
        } else {
            _bloodstone_integer(&left).partial_cmp(&_bloodstone_integer(&right))
        };
        use std::cmp::Ordering::{Equal, Greater, Less};
        return BloodstoneValue::Bool(match op {
            Op::Less => ordering == Some(Less),
            Op::LessEqual => matches!(ordering, Some(Less | Equal)),
            Op::Greater => ordering == Some(Greater),
            Op::GreaterEqual => matches!(ordering, Some(Greater | Equal)),
            Op::NotEqual => ordering != Some(Equal),
            _ => unreachable!(),
        });
    }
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
            Self::Null => "null_type",
            Self::Bool(_) => "bool",
            Self::Char(_) => "char",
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
            Self::Progression(_) => "progression",
            #[cfg(bloodstone_timestamp)]
            Self::Timestamp(_) => "std::time::timestamp",
            Self::File(_) => "file",
            Self::Array(_) => "array",
            Self::Map(_) => "map",
            Self::ClassRef(_) => "class",
            Self::Type(_) => "type",
            Self::Object(object) => object.borrow().class,
            Self::Keyword(..) => unreachable!("keyword arguments are bound before use"),
            Self::Function(_) => "func",
            Self::Context(_) => "context",
            Self::Super(_) => "super",
        }
    }

    fn kind(&self) -> &'static str {
        match self {
            Self::Null => "null",
            Self::Bool(_) => "bool",
            Self::Char(_) => "char",
            Self::String(_) => "string",
            Self::Array(_) => "array",
            Self::Map(_) => "map",
            Self::Progression(_) => "progression",
            Self::F32(_) | Self::F64(_) => "float",
            #[cfg(bloodstone_timestamp)]
            Self::Timestamp(_) => "std::time::timestamp",
            Self::File(_) => "file",
            Self::ClassRef(_) => "class",
            Self::Type(_) => "type",
            Self::Object(value) => value.borrow().class,
            Self::Function(_) => "func",
            Self::Context(_) => "context",
            Self::Super(_) => "super",
            _ => "integer",
        }
    }

    fn text(self) -> String {
        match self {
            Self::Null => String::new(),
            Self::Bool(value) => value.to_string(),
            Self::Char(value) => value.to_string(),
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
            Self::Progression(value) => value.repr(),
            #[cfg(bloodstone_timestamp)]
            Self::Timestamp(value) => value.to_string(),
            Self::File(_) => "#<file>".into(),
            Self::Array(values) => format!(
                "[{}]",
                values
                    .into_values()
                    .into_iter()
                    .map(Self::repr)
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            Self::Map(map) => format!(
                "{{{}}}",
                map.borrow()
                    .entries()
                    .into_iter()
                    .map(|(key, value)| format!("{} => {}", key.repr(), value.repr()))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            Self::ClassRef(class) => format!("#<Class:{class}>"),
            Self::Type(name) => name,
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
            Self::Keyword(..) => unreachable!("keyword arguments are bound before use"),
            Self::Function(_) => "#<func>".into(),
            Self::Context(_) => "#<context>".into(),
            Self::Super(_) => "#<super>".into(),
        }
    }

    fn repr(self) -> String {
        match self {
            Self::Null => "null".into(),
            Self::Bool(value) => value.to_string(),
            Self::Char(value) => format!("#<char {}>", bloodstone_quote(&value.to_string())),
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
            Self::Progression(value) => value.repr(),
            #[cfg(bloodstone_timestamp)]
            Self::Timestamp(value) => format!(
                "std::time::timestamp.new({}, {})",
                value.as_second(),
                value.subsec_nanosecond()
            ),
            Self::File(_) => "#<file>".into(),
            Self::Array(values) => format!(
                "[{}]",
                values
                    .into_values()
                    .into_iter()
                    .map(Self::repr)
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            Self::Map(map) => format!(
                "{{{}}}",
                map.borrow()
                    .entries()
                    .into_iter()
                    .map(|(key, value)| format!("{} => {}", key.repr(), value.repr()))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            Self::ClassRef(class) => format!("#<Class:{class}>"),
            Self::Type(name) => name,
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
            Self::Keyword(..) => unreachable!("keyword arguments are bound before use"),
            Self::Function(_) => "#<func>".into(),
            Self::Context(_) => "#<context>".into(),
            Self::Super(_) => "#<super>".into(),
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
            Self::Type(ty) if ty == "f32" && name == "NAN" => Self::F32(f32::NAN),
            Self::Type(ty) if ty == "f64" && name == "NAN" => Self::F64(f64::NAN),
            Self::Progression(value) => match name {
                "start" => value.start,
                "stop" => value.stop,
                "step" => value.step,
                "endless" => Self::Bool(value.endless),
                _ => {
                    eprintln!("bloodstone: undefined member '{name}' for progression");
                    std::process::exit(1);
                }
            },
            Self::Context(context) => match name {
                "self" => context.receiver.clone(),
                "super" if context.origin.is_some() => Self::Super(context),
                "super" => Self::Null,
                _ => {
                    eprintln!("bloodstone: undefined context member '{name}'");
                    std::process::exit(1);
                }
            },
            Self::ClassRef(class) => _bloodstone_get_class_field(class, name),
            Self::Object(object) => {
                let object = object.borrow();
                object
                    .fields
                    .get(name)
                    .map(|field| field.value.clone())
                    .unwrap_or_else(|| {
                        eprintln!(
                            "bloodstone: undefined member '{}' for {}",
                            _bloodstone_display_method_name(name),
                            object.class
                        );
                        std::process::exit(1);
                    })
            }
            other => {
                eprintln!(
                    "bloodstone: undefined member '{}' for {}",
                    _bloodstone_display_method_name(name),
                    other.kind()
                );
                std::process::exit(1);
            }
        }
    }

    fn set_field(self, name: &str, value: Self) -> Self {
        match self {
            Self::Progression(_) => {
                eprintln!("bloodstone: progression properties are immutable");
                std::process::exit(1);
            }
            Self::Context(_) => {
                eprintln!("bloodstone: context members are immutable");
                std::process::exit(1);
            }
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
