use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

static NEXT_DIR: AtomicUsize = AtomicUsize::new(0);

struct TestDir(PathBuf);

impl TestDir {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "bloodstone-test-{}-{}",
            std::process::id(),
            NEXT_DIR.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }

    fn path(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

fn compiler() -> Command {
    Command::new(env!("CARGO_BIN_EXE_bloodstone"))
}

fn assert_success(output: &Output) {
    assert!(
        output.status.success(),
        "command failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

fn run_program(path: &Path) -> Vec<u8> {
    let output = Command::new(path).output().unwrap();
    assert_success(&output);
    output.stdout
}

#[test]
fn print_supports_values_functions_and_method_scope() {
    let dir = TestDir::new();
    let source = dir.path("print.bls");
    fs::write(
        &source,
        r#"
mixin Writer
  def mixin_write()
    print('mixin;')
    writer = print
    writer('saved;')
  end
end
class WriterClass
  include Writer
  def write()
    print('method;')
    writer = print
    writer('value;')
    mixin_write()
  end
end
class Shadow
  def print(value)
    'shadow:'.concat(value)
  end
  def write()
    println(print('yes'))
    $b.print('builtin;')
  end
end
def main()
  print('text:')
  print(1.0)
  print(';')
  print(null)
  result: null_type = print('return;')
  println(result)
  write = print
  write('function;')
  $b.print('explicit;')
  WriterClass.new().write()
  Shadow.new().write()
  println('end')
end
"#,
    )
    .unwrap();
    assert_success(&compiler().arg(&source).output().unwrap());
    assert_eq!(
        run_program(&dir.path("print")),
        b"text:1.0;return;\nfunction;explicit;method;value;mixin;saved;shadow:yes\nbuiltin;end\n"
    );
}

#[test]
fn print_and_println_accept_variadic_arguments() {
    let dir = TestDir::new();
    let source = dir.path("variadic_print.bls");
    fs::write(
        &source,
        r#"
class Writer
  def output()
    print('method', ':')
    println(lines = ['one', 'two'])
  end
end
class Message
  def $.str()
    'object'
  end
end
def evaluated(value)
  print('eval', value, ';')
  value
end
def main()
  print()
  print(values = [])
  print('a', 2, ':')
  print(values = ['b', 3])
  print([1, 2])
  println()
  println(lines = [])
  println('')
  println('first', 4, 'last')
  println(lines = ['keyword', 'lines'])
  result: null_type = print('return', ':')
  println(result)
  result2: null_type = println()
  writer = $b.print
  writer(values = ['saved', ':'])
  line = $b.println
  line('function', 'value')
  line(lines = [])
  $b.println(lines = [Message.new(), true])
  print(evaluated(1), evaluated(2))
  println()
  Writer.new().output()
end
"#,
    )
    .unwrap();
    assert_success(&compiler().arg(&source).output().unwrap());
    assert_eq!(
        run_program(&dir.path("variadic_print")),
        b"a2:b3[1i8, 2i8]\n\n\nfirst\n4\nlast\nkeyword\nlines\nreturn:\n\nsaved:function\nvalue\n\nobject\ntrue\neval1;eval2;12\nmethod:one\ntwo\n"
    );
}

#[test]
fn file_output_modes_methods_and_callback_lifetime() {
    let dir = TestDir::new();
    let source = dir.path("file_output.bls");
    let write_path = dir.path("write.txt");
    let append_path = dir.path("append.txt");
    let exclusive_path = dir.path("exclusive.txt");
    let unsupported_path = dir.path("unsupported.txt");
    let callback_path = dir.path("callback.txt");
    fs::write(&write_path, "old contents").unwrap();
    fs::write(&append_path, "prefix").unwrap();
    fs::write(
        &source,
        format!(
            r#"
def main()
  file = std::file::open({write_path:?}, 'wt')
  file.print('new', 2)
  file.println()
  file.println('one', 'two')
  println(file.open?())
  file.close()
  file.close()
  println(file.closed?())
  try
    file.print('closed')
  catch std::io_error as problem
    println(problem.message)
  end

  var appended = std::file::open({append_path:?}, 'a')
  appended.print(' ')
  appended.close()
  appended = std::file::open({append_path:?}, 'at')
  appended.print('suffix')
  appended.close()

  exclusive = std::file::open({exclusive_path:?}, 'xt')
  exclusive.println('created')
  exclusive.close()
  var exclusive_failed = false
  try
    std::file::open({exclusive_path:?}, 'x')
  catch std::io_error
    exclusive_failed = true
  end
  println(exclusive_failed)

  var unsupported_mode_failed = false
  try
    std::file::open({unsupported_path:?}, 'w+')
  catch std::io_error
    unsupported_mode_failed = true
  end
  println(unsupported_mode_failed)

  returned = std::file::open({callback_path:?}, 'w') <- def $_(opened)
    opened.println('callback')
    opened
  end
  println(returned.closed?())
end
"#
        ),
    )
    .unwrap();
    assert_success(&compiler().arg(&source).output().unwrap());
    assert_eq!(
        run_program(&dir.path("file_output")),
        b"true\ntrue\nstd::file::write: file is closed\ntrue\ntrue\ntrue\n"
    );
    assert_eq!(fs::read(&write_path).unwrap(), b"new2\none\ntwo\n");
    assert_eq!(fs::read(&append_path).unwrap(), b"prefix suffix");
    assert_eq!(fs::read(&exclusive_path).unwrap(), b"created\n");
    assert_eq!(fs::read(&callback_path).unwrap(), b"callback\n");
    assert!(!unsupported_path.exists());
}

#[test]
fn binary_file_output_modes_and_validation() {
    let dir = TestDir::new();
    let source = dir.path("binary_output.bls");
    let path = dir.path("output.bin");
    let exclusive = dir.path("exclusive.bin");
    let text = dir.path("text.txt");
    let callback = dir.path("callback.bin");
    fs::write(&path, b"old contents").unwrap();
    fs::write(
        &source,
        format!(
            r#"
def main()
  file = std::file::open({path:?}, 'wb')
  result: null_type = file.write([0u8, 255u8])
  file.write([-128i8, -1i8, 127i8])
  writer = file.write
  writer(bytes = [1i8, 254u8])
  file.write([])
  file.write(array<i16>.new())
  try
    file.write([2u8, 300i16])
  catch std::type_error
    println('invalid element')
  end
  try
    file.write([1i16])
  catch std::type_error
    println('invalid typed array')
  end
  try
    file.write('not bytes')
  catch std::type_error
    println('invalid array')
  end
  try
    file.print()
  catch std::io_error
    println('binary print')
  end
  try
    file.println('text')
  catch std::io_error
    println('binary println')
  end
  file.close()
  try
    file.write([])
  catch std::io_error
    println('closed')
  end
  appended = std::file::open({path:?}, 'ab')
  appended.write([3u8])
  appended.close()
  created = std::file::open({exclusive:?}, 'xb')
  created.write([4u8])
  created.close()
  try
    std::file::open({exclusive:?}, 'xb')
  catch std::io_error
    println('exclusive')
  end
  text = std::file::open({text:?}, 'w')
  try
    text.write([5u8])
  catch std::io_error
    println('text write')
  end
  text.print('ok')
  text.close()
  returned = std::file::open({callback:?}, 'wb') <- def $_(opened)
    opened.write([6u8])
    opened
  end
  println(returned.closed?())
end
"#
        ),
    )
    .unwrap();
    assert_success(&compiler().arg(&source).output().unwrap());
    assert_eq!(
        run_program(&dir.path("binary_output")),
        b"invalid element\ninvalid typed array\ninvalid array\nbinary print\nbinary println\nclosed\nexclusive\ntext write\ntrue\n"
    );
    assert_eq!(fs::read(&path).unwrap(), [0, 255, 128, 255, 127, 1, 254, 3]);
    assert_eq!(fs::read(&exclusive).unwrap(), [4]);
    assert_eq!(fs::read(&text).unwrap(), b"ok");
    assert_eq!(fs::read(&callback).unwrap(), [6]);
}

#[test]
fn file_callback_closes_when_it_raises() {
    let dir = TestDir::new();
    let source = dir.path("file_callback_exception.bls");
    let output = dir.path("callback_exception.txt");
    fs::write(
        &source,
        format!(
            r#"
def main()
  var escaped: any = null
  try
    std::file::open({output:?}, 'w') <- def $_(file)
      escaped = file
      file.print('before exception')
      raise exception.new('callback failed')
    end
  catch exception
  end
  println(escaped.closed?())
  try
    escaped.println('after exception')
  catch std::io_error as problem
    println(problem.message)
  end
end
"#
        ),
    )
    .unwrap();
    assert_success(&compiler().arg(&source).output().unwrap());
    assert_eq!(
        run_program(&dir.path("file_callback_exception")),
        b"true\nstd::file::write: file is closed\n"
    );
    assert_eq!(fs::read(&output).unwrap(), b"before exception");
}

#[test]
fn print_rejects_invalid_arguments() {
    let dir = TestDir::new();
    let source = dir.path("invalid_print.bls");
    for (expression, expected) in [
        ("print(value = [])", "unexpected keyword argument 'value'"),
        (
            "println(values = [])",
            "unexpected keyword argument 'values'",
        ),
        (
            "print(1, values = [])",
            "multiple values for argument 'values'",
        ),
        (
            "println(1, lines = [])",
            "multiple values for argument 'lines'",
        ),
        ("print(values = 1)", "type mismatch"),
        ("println(lines = 1)", "type mismatch"),
    ] {
        fs::write(&source, format!("def main()\n  {expression}\nend\n")).unwrap();
        let output = compiler().arg(&source).output().unwrap();
        assert!(!output.status.success(), "accepted {expression}");
        assert!(
            String::from_utf8_lossy(&output.stderr).contains(expected),
            "{expression}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
    for (expression, expected) in [
        ("write(value = [])", "unexpected keyword argument 'value'"),
        (
            "write(1, values = [])",
            "multiple values for argument 'values'",
        ),
        ("write(values = 1)", "expected array, got"),
    ] {
        fs::write(
            &source,
            format!("def main()\n  write = $b.print\n  {expression}\nend\n"),
        )
        .unwrap();
        assert_success(&compiler().arg(&source).output().unwrap());
        let output = Command::new(dir.path("invalid_print")).output().unwrap();
        assert!(!output.status.success(), "{expression}");
        assert!(
            String::from_utf8_lossy(&output.stderr).contains(expected),
            "{expression}: {output:?}"
        );
    }
}

#[cfg(target_os = "linux")]
#[test]
fn print_flushes_terminal_before_process_exit() {
    use std::io::Read;
    use std::os::fd::FromRawFd;
    use std::process::Stdio;
    use std::sync::mpsc;
    use std::time::Duration;

    #[link(name = "util")]
    extern "C" {
        fn openpty(
            master: *mut i32,
            slave: *mut i32,
            name: *mut std::ffi::c_char,
            termios: *const std::ffi::c_void,
            winsize: *const std::ffi::c_void,
        ) -> i32;
    }

    let dir = TestDir::new();
    for (name, statement) in [
        ("direct", "print('prompt', '> ')"),
        ("function", "writer = $b.print\n  writer('prompt', '> ')"),
    ] {
        let source = dir.path(&format!("{name}.bls"));
        fs::write(
            &source,
            format!("def main()\n  {statement}\n  loop\n  end\nend\n"),
        )
        .unwrap();
        assert_success(&compiler().arg(&source).output().unwrap());

        let (mut master, mut slave) = (-1, -1);
        assert_eq!(
            unsafe {
                openpty(
                    &mut master,
                    &mut slave,
                    std::ptr::null_mut(),
                    std::ptr::null(),
                    std::ptr::null(),
                )
            },
            0
        );
        let mut master = unsafe { fs::File::from_raw_fd(master) };
        let slave = unsafe { fs::File::from_raw_fd(slave) };
        let mut child = Command::new(dir.path(name))
            .stdout(Stdio::from(slave))
            .spawn()
            .unwrap();
        let (sender, receiver) = mpsc::channel();
        let reader = std::thread::spawn(move || {
            let mut output = [0; 8];
            let result = master.read_exact(&mut output).map(|()| output);
            let _ = sender.send(result);
        });
        let output = receiver.recv_timeout(Duration::from_secs(5));
        child.kill().unwrap();
        child.wait().unwrap();
        reader.join().unwrap();
        assert_eq!(output.unwrap().unwrap(), *b"prompt> ", "{name}");
    }
}

#[test]
fn punctuation_suffixes_work_across_identifiers() {
    let dir = TestDir::new();
    let source = dir.path("identifier_suffixes.bls");
    fs::write(
        &source,
        r#"
mixin Check?
  def active?(){ @ready? }
end
class Box?
  include Check?
  var ready? = false
  var count! = 0
  metaclass
    self.label! = 'class'
    def label?(){ label! }
  end
  def init(value?: bool){ @ready? = value? }
  def update!()
    @count! = count! + 1
    @ready? = true
    count!
  end
  def status?(){ true }
  def status_q(){ 'separate' }
  def active_q(){ 'ordinary' }
  def $.active?(){ 'special' }
end
class Box_q
  def active?(){ 'other' }
end
class Box!
end
def answer?(){ true }
def answer_q(){ 'underscore' }
def change!(){ 'bang' }
def change_b(){ 'underscore bang' }
def named?(input!: string){ input! }
def main()
  if? = 1
  end! = 2
  var count! = 3
  count! = 4
  println(if?!=end!)
  println(1!=2)
  println(count!!=3)
  println(answer?())
  println(answer_q())
  println(change!())
  println(change_b())
  println(named?(input! = 'keyword'))
  f: func = answer?
  println(f())
  def closure?(){ 'closure' }
  println(closure?())
  box: Box? = Box?(false)
  println(box.active?())
  println(box.status?())
  println(box.status_q())
  println(box.update!())
  println(box.active?())
  println(box.active_q())
  println(box.$.active?())
  println(Box?.label?())
  println(Box?.new(true).active?())
  println(Box_q.new().active?())
  println(Box!().$.repr())
  println('{ready?} {count!}'.fmt(kwargs = {'ready?' => true, 'count!' => 2}))
end
"#,
    )
    .unwrap();
    assert_success(&compiler().arg(&source).output().unwrap());
    assert_eq!(
        run_program(&dir.path("identifier_suffixes")),
        b"true\ntrue\ntrue\ntrue\nunderscore\nbang\nunderscore bang\nkeyword\ntrue\nclosure\nfalse\ntrue\nseparate\n1\ntrue\nordinary\nspecial\nclass\ntrue\nother\n#<Box!>\ntrue 2\n"
    );
}

#[test]
fn punctuation_suffixes_must_be_final_and_single() {
    let dir = TestDir::new();
    let source = dir.path("invalid_identifier_suffix.bls");
    for statement in ["a?? = 1", "a!! = 1", "a?b = 1", "a!b = 1"] {
        fs::write(&source, format!("def main()\n {statement}\nend\n")).unwrap();
        let output = compiler().arg(&source).output().unwrap();
        assert!(
            !output.status.success(),
            "unexpectedly accepted {statement}"
        );
    }
}

#[test]
fn callable_functions_classes_and_constructible_types() {
    let dir = TestDir::new();
    let source = dir.path("callable.bls");
    fs::write(
        &source,
        r#"
def apply(factory: callable, value)
  factory(value)
end
def increment(value)
  value + 1
end
def main()
  operation: callable = increment
  println(operation(3))
  maker: callable = Person
  println(maker('Ada').name)
  println(apply(Person, 'Grace').name)
  println(Person(name = 'Lin').name)
  println(Person.new('Rae').name)
  println(Person('Jo').make().name)
  println(Person($context = Replacement.context()).$.repr())
  numbers: callable = array<i16>
  println(numbers(1i8, 2i8))
  println(array<i16>(3i8, 4i8))
  println(map_mut<string, i16>('x', 5i8).length())
  println(progression(4).start)
  println($b.progression(5).start)
  kind: type = array<i16>
  factory: callable = kind
  println(factory(6i8))
  constructor: func = Person.new
  println(constructor('Eve').name)
end
class Person
  var name = ''
  def init(name: string)
    @name = name
  end
  def make()
    Person('Nested')
  end
end
class Replacement
  def class.context(){ $context }
end
"#,
    )
    .unwrap();
    assert_success(&compiler().arg(&source).output().unwrap());
    assert_eq!(
        run_program(&dir.path("callable")),
        b"4\nAda\nGrace\nLin\nRae\nNested\n#<Replacement>\n[1i16, 2i16]\n[3i16, 4i16]\n1\n4\n5\n[6i16]\nEve\n"
    );
}

#[test]
fn callable_rejects_noncallable_values_and_preserves_func() {
    let dir = TestDir::new();
    let source = dir.path("not_callable.bls");
    for (program, expected) in [
        (
            "class Person\nend\ndef use(value: func){}\ndef main(){ use(Person) }",
            "expected func",
        ),
        (
            "class Person\nend\ndef main(){ value = Person()\n value() }",
            "not callable",
        ),
        (
            "class Person\n def init(name: string){}\nend\ndef main(){ Person(1) }",
            "expected string",
        ),
        (
            "class Person\n def init(name){}\nend\ndef main(){ Person() }",
            "expects 1 constructor argument",
        ),
    ] {
        fs::write(&source, program).unwrap();
        let output = compiler().arg(&source).output().unwrap();
        assert!(!output.status.success());
        assert!(
            String::from_utf8_lossy(&output.stderr).contains(expected),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
    for value in ["i16", "Person()"] {
        fs::write(
            &source,
            format!("class Person\nend\ndef main()\n value: any = {value}\n factory: callable = value\n return\nend\n"),
        )
        .unwrap();
        assert_success(&compiler().arg(&source).output().unwrap());
        let output = Command::new(dir.path("not_callable")).output().unwrap();
        assert!(!output.status.success());
        assert!(String::from_utf8_lossy(&output.stderr).contains("expected callable"));
    }
}

#[test]
fn callable_name_resolution_preserves_function_and_local_shadowing() {
    let dir = TestDir::new();
    let source = dir.path("callable_shadowing.bls");
    fs::write(
        &source,
        r#"
class Factory
end
def Factory()
  'function'
end
def progression()
  'shadowed'
end
def invoke(Factory: callable)
  Factory()
end
def main()
  println(Factory())
  println(progression())
  println(invoke(Factory.new).$.repr())
end
"#,
    )
    .unwrap();
    assert_success(&compiler().arg(&source).output().unwrap());
    assert_eq!(
        run_program(&dir.path("callable_shadowing")),
        b"function\nshadowed\n#<Factory>\n"
    );
}

#[test]
fn enclosed_comments_compile_and_run() {
    let dir = TestDir::new();
    let source = dir.path("comments.bls");
    fs::write(
        &source,
        "def main()\n\
         println(8 / 2) /# #/ not the end\n\
         /# not nested\n\
         #\\/\n\
         this is not valid code\n\
         #/  \r\n\
         println('/# #/') # line comment\n\
         println(1 + /# comment\n\
         #/\n\
         2)\n\
         end\n",
    )
    .unwrap();
    assert_success(&compiler().arg(&source).output().unwrap());
    assert_eq!(run_program(&dir.path("comments")), b"4.0\n/# #/\n3\n");
}

#[test]
fn timestamp_constructor_and_string_representation() {
    let dir = TestDir::new();
    let source = dir.path("timestamp.bls");
    fs::write(
        &source,
        r#"
def render(value: std::time::timestamp) -> string
  value.$.str()
end
def main()
  epoch: std::time::timestamp = std::time::timestamp(0, 0)
  println(epoch)
  println(render(std::time::timestamp.new(0, 500_000_000)))
  println(std::time::timestamp.new(-2, 999_999_999))
  println(std::time::timestamp.new(nanosecond = -500_000_000, second = 0))
  timestamp_type: type = std::time::timestamp
  make: callable = timestamp_type
  println(make(123_456_789, 0))
  epochs: array<std::time::timestamp> = [epoch]
  println(epochs)
end
"#,
    )
    .unwrap();
    assert_success(&compiler().arg(&source).output().unwrap());
    assert_eq!(
        run_program(&dir.path("timestamp")),
        b"1970-01-01T00:00:00Z\n1970-01-01T00:00:00.5Z\n1969-12-31T23:59:58.999999999Z\n1969-12-31T23:59:59.5Z\n1973-11-29T21:33:09Z\n[std::time::timestamp.new(0, 0)]\n"
    );
}

#[test]
fn progression_construction_and_properties() {
    let dir = TestDir::new();
    let source = dir.path("progression.bls");
    fs::write(
        &source,
        r#"def describe(value: progression)
  println(value.start.$.repr())
  println(value.stop.$.repr())
  println(value.step.$.repr())
  println(value.endless)
end
def main()
  finite: progression = progression.new(1i8, 8i16, -2i32)
  describe(finite)
  infinite = progression.new(start = 5u8)
  describe(infinite)
  describe(progression.new(stop = null, start = 6i16, step = -1i16))
  describe(progression.new(7, 7, endless = true))
  describe(progression.new(7, 7, endless = false))
  describe(progression.new(18446744073709551615u64))
  restored = progression.new(infinite.start, infinite.stop, infinite.step, infinite.endless)
  println(restored.$.repr())
  kind: type = progression
  constructor: func = kind.new
  describe(constructor(3, 5))
  progression = 'shadowed'
  println(progression)
  println($b.progression.new(2).endless)
  values: array<$b.progression> = [finite]
  println(values.length())
end
"#,
    )
    .unwrap();
    assert_success(&compiler().arg(&source).output().unwrap());
    assert_eq!(
        run_program(&dir.path("progression")),
        b"1i32\n8i32\n-2i32\nfalse\n5u8\n5u8\n1u8\ntrue\n6i16\n6i16\n-1i16\ntrue\n7i8\n7i8\n1i8\ntrue\n7i8\n7i8\n1i8\nfalse\n18446744073709551615u64\n18446744073709551615u64\n1u64\ntrue\nprogression.new(5u8, 5u8, 1u8, endless = true)\n3i8\n5i8\n1i8\nfalse\nshadowed\ntrue\n1\n"
    );
}

#[test]
fn progression_rejects_invalid_construction_and_writes() {
    let dir = TestDir::new();
    let source = dir.path("invalid_progression.bls");
    for expression in [
        "progression.new()",
        "progression.new('bad')",
        "progression.new(1, 'bad')",
        "progression.new(1, 2, 1.0)",
        "progression.new(1, endless = 1)",
        "progression.new(1i8, 2u8)",
        "progression.new(1, unknown = 1)",
        "progression.new(1, 2, 3, false, 5)",
    ] {
        fs::write(
            &source,
            format!("def main()\n println({expression})\nend\n"),
        )
        .unwrap();
        let output = compiler().arg("--emit-rust").arg(&source).output().unwrap();
        assert!(!output.status.success(), "{expression}");
        assert!(
            String::from_utf8_lossy(&output.stderr).contains("progression.new"),
            "{expression}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
    for (expression, message) in [
        ("progression.new(1, 2, 0)", "zero"),
        ("progression.new(1, 2, endless = true)", "equal to start"),
        ("progression.new(1, endless = false)", "requires a stop"),
        (
            "progression.new(1, null, endless = false)",
            "requires a stop",
        ),
        ("dynamic(1i8, 2u8, 1i8, false)", "signed operand"),
        ("dynamic('bad', 2, 1, false)", "start must be an integer"),
        ("dynamic(1, 2, 1, 'bad')", "endless must be bool"),
    ] {
        fs::write(
            &source,
            format!("def dynamic(a, b, c, d)\n  progression.new(a, b, c, d)\nend\ndef main()\n  println({expression})\nend\n"),
        )
        .unwrap();
        assert_success(&compiler().arg(&source).output().unwrap());
        let output = Command::new(dir.path("invalid_progression"))
            .output()
            .unwrap();
        assert!(!output.status.success(), "{expression}");
        assert!(
            String::from_utf8_lossy(&output.stderr).contains(message),
            "{expression}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
    fs::write(
        &source,
        "def main()\n  p = progression.new(1)\n  p.stop = 3\n  return\nend\n",
    )
    .unwrap();
    let output = compiler().arg("--emit-rust").arg(&source).output().unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("immutable"));

    fs::write(
        &source,
        "def modify(value)\n  value.endless = false\nend\ndef main()\n  modify(progression.new(1))\n  return\nend\n",
    )
    .unwrap();
    assert_success(&compiler().arg(&source).output().unwrap());
    let output = Command::new(dir.path("invalid_progression"))
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("immutable"));
}

#[test]
fn timestamp_rejects_invalid_constructor_arguments() {
    let dir = TestDir::new();
    let source = dir.path("invalid_timestamp.bls");
    for expression in [
        "std::time::timestamp.new(0)",
        "std::time::timestamp.new(0, 'bad')",
        "std::time::timestamp.new(0, 0, 0)",
    ] {
        fs::write(
            &source,
            format!("def main()\n  println({expression})\nend\n"),
        )
        .unwrap();
        let output = compiler().arg("--emit-rust").arg(&source).output().unwrap();
        assert!(!output.status.success(), "{expression}");
        assert!(String::from_utf8_lossy(&output.stderr).contains("timestamp.new"));
    }
    fs::write(
        &source,
        "def main()\n  println(std::time::timestamp.new(0, 1_000_000_000))\nend\n",
    )
    .unwrap();
    assert_success(&compiler().arg(&source).output().unwrap());
    let output = Command::new(dir.path("invalid_timestamp"))
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("timestamp.new"));
}

#[test]
fn timestamp_parsing_and_epoch_constructors() {
    let dir = TestDir::new();
    let source = dir.path("timestamp_constructors.bls");
    fs::write(
        &source,
        r#"
def main()
  println(std::time::timestamp.parse('1970-01-01T01:00:00+01:00'))
  println(std::time::timestamp.parse(text = '2016-12-31T23:59:60Z'))
  println(std::time::timestamp.from_second(second = -1))
  println(std::time::timestamp.from_millisecond(-1))
  println(std::time::timestamp.from_microsecond(-1))
  println(std::time::timestamp.from_nanosecond(-1))
  println(std::time::timestamp.from_nanosecond(18_446_744_073_709_551_615u64))
  timestamp_type: type = std::time::timestamp
  parse: func = timestamp_type.parse
  from_ms: func = timestamp_type.from_millisecond
  println(parse('1970-01-01T00:00:00.123456789Z'))
  println(from_ms(millisecond = 1234))
  current: std::time::timestamp = std::time::timestamp.now()
  println(current)
end
"#,
    )
    .unwrap();
    assert_success(&compiler().arg(&source).output().unwrap());
    let output = String::from_utf8(run_program(&dir.path("timestamp_constructors"))).unwrap();
    let mut lines = output.lines();
    assert_eq!(lines.next(), Some("1970-01-01T00:00:00Z"));
    assert_eq!(lines.next(), Some("2016-12-31T23:59:59Z"));
    assert_eq!(lines.next(), Some("1969-12-31T23:59:59Z"));
    assert_eq!(lines.next(), Some("1969-12-31T23:59:59.999Z"));
    assert_eq!(lines.next(), Some("1969-12-31T23:59:59.999999Z"));
    assert_eq!(lines.next(), Some("1969-12-31T23:59:59.999999999Z"));
    assert_eq!(lines.next(), Some("2554-07-21T23:34:33.709551615Z"));
    assert_eq!(lines.next(), Some("1970-01-01T00:00:00.123456789Z"));
    assert_eq!(lines.next(), Some("1970-01-01T00:00:01.234Z"));
    assert!(lines.next().is_some_and(|line| line.ends_with('Z')));
    assert_eq!(lines.next(), None);
}

#[test]
fn timestamp_construction_rejects_invalid_inputs() {
    let dir = TestDir::new();
    let source = dir.path("invalid_timestamp_methods.bls");
    for (expression, method) in [
        ("std::time::timestamp.parse(1)", "parse"),
        ("std::time::timestamp.parse()", "parse"),
        ("std::time::timestamp.parse(wrong = 'x')", "parse"),
        ("std::time::timestamp.from_second('x')", "from_second"),
        (
            "std::time::timestamp.from_millisecond(1, 2)",
            "from_millisecond",
        ),
        ("std::time::timestamp.now(0)", "now"),
    ] {
        fs::write(
            &source,
            format!("def main()\n  println({expression})\nend\n"),
        )
        .unwrap();
        let output = compiler().arg("--emit-rust").arg(&source).output().unwrap();
        assert!(!output.status.success(), "{expression}");
        assert!(
            String::from_utf8_lossy(&output.stderr).contains(&format!("timestamp.{method}")),
            "{expression}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
    for (expression, method) in [
        ("std::time::timestamp.parse('not a timestamp')", "parse"),
        ("std::time::timestamp.parse('1970-01-01T00:00:00')", "parse"),
        (
            "std::time::timestamp.from_second(18_446_744_073_709_551_615u64)",
            "from_second",
        ),
        (
            "std::time::timestamp.from_millisecond(9_223_372_036_854_775_807i64)",
            "from_millisecond",
        ),
        ("dynamic_parse(1)", "parse"),
        ("dynamic_from_second('x')", "from_second"),
        ("dynamic_bad_keyword()", "from_second"),
    ] {
        fs::write(
            &source,
            format!("def dynamic_parse(value)\n  result = std::time::timestamp.parse(value)\n  result\nend\ndef dynamic_from_second(value)\n  result = std::time::timestamp.from_second(value)\n  result\nend\ndef dynamic_bad_keyword()\n  timestamp_type: type = std::time::timestamp\n  make: func = timestamp_type.from_second\n  result = make(wrong = 1)\n  result\nend\ndef main()\n  println({expression})\nend\n"),
        )
        .unwrap();
        assert_success(&compiler().arg(&source).output().unwrap());
        let output = Command::new(dir.path("invalid_timestamp_methods"))
            .output()
            .unwrap();
        assert!(!output.status.success(), "{expression}");
        assert!(
            String::from_utf8_lossy(&output.stderr).contains(&format!("timestamp.{method}")),
            "{expression}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
}

#[test]
fn first_class_functions_and_context_forwarding() {
    let dir = TestDir::new();
    let source = dir.path("functions_as_values.bls");
    fs::write(
        &source,
        r#"
class Runner
  value = 10
  def run(callback: func)
    callback($context = $context)
  end
end
def apply(callback: func, value)
  callback(value)
end
def use_shadowed_print(println: func)
  println(6)
end
def main()
  f: func = add_one
  println(f(3))
  println(apply(add_one, 4))
  println(use_shadowed_print(add_one))
  functions = [add_one]
  println(functions[0](5))
  println(self)
  println($context.self)
  println(super)
  println($context.super)
  println(Runner.new().run(read_value))
end
def add_one(value)
  value + 1
end
def read_value()
  self.value
end
"#,
    )
    .unwrap();
    assert_success(&compiler().arg(&source).output().unwrap());
    assert_eq!(
        run_program(&dir.path("functions_as_values")),
        b"4\n5\n7\n6\n\n\n\n\n10\n"
    );
}

#[test]
fn methods_are_first_class_members() {
    let dir = TestDir::new();
    let source = dir.path("method_values.bls");
    fs::write(
        &source,
        r#"
class Base
  name = 'base'
  def label()
    name
  end
  def constant()
    42
  end
end
class Child < Base
  def label()
    super.label().concat(' child')
  end
  def inherited_label()
    super.label
  end
end
class Runner
  name = 'runner'
  var callback = null
  def set(value)
    @callback = value
  end
  def run()
    callback($context = $context)
  end
end
def main()
  child = Child.new()
  saved: func = child.label
  println(saved())
  inherited = child.inherited_label()
  println(inherited())
  unbound: func = Base.label
  runner = Runner.new()
  runner.set(unbound)
  println(runner.run())
  constant = Base.constant
  println(constant())
end
"#,
    )
    .unwrap();
    assert_success(&compiler().arg(&source).output().unwrap());
    assert_eq!(
        run_program(&dir.path("method_values")),
        b"base child\nbase\nrunner\n42\n"
    );
}

#[test]
fn function_members_and_builtin_functions_are_values() {
    let dir = TestDir::new();
    let source = dir.path("function_members.bls");
    fs::write(
        &source,
        r#"
class Holder
  operation: func = increment
  def run(value)
    operation(value)
  end
  def get_operation()
    increment
  end
end
class Counter
  var value = 0
  var operation = null
  def install()
    @operation = self.advance
  end
  def advance()
    @value = value + 1
  end
  def run()
    operation()
  end
end
def apply(value, operation = increment)
  operation(value)
end
def main()
  maker = Holder.new
  holder = maker()
  println(holder.run(3))
  selected = holder.get_operation()
  println(selected(5))
  println(apply(4))
  print = println
  print('built-in')
  concatenate = 'yes'.concat
  println(concatenate('!'))
  representation = (3).$.repr
  println(representation())
  counter = Counter.new()
  counter.install()
  println(counter.run())
  println(counter.operation())
end
def increment(value)
  value + 1
end
"#,
    )
    .unwrap();
    assert_success(&compiler().arg(&source).output().unwrap());
    assert_eq!(
        run_program(&dir.path("function_members")),
        b"4\n6\n5\nbuilt-in\nyes!\n3i8\n1\n2\n"
    );
}

#[test]
fn unified_members_reject_ambiguous_names() {
    let dir = TestDir::new();
    let source = dir.path("member_conflicts.bls");
    for program in [
        "class A\n value = 1\n def value()\n end\nend",
        "class A\n def value()\n end\nend\nclass B < A\n value = 1\nend",
        "class A\n def value()\n end\n def class.value()\n end\nend",
        "class A\n def class.value()\n end\nend\nclass B < A\n def value()\n end\nend",
        "class A\n metaclass\n value = 1\n def value()\n end\n end\nend",
        "class A\n def new()\n end\nend",
    ] {
        fs::write(&source, format!("{program}\ndef main()\nend\n")).unwrap();
        let output = compiler().arg("--emit-rust").arg(&source).output().unwrap();
        assert!(!output.status.success(), "{program}");
        assert!(
            String::from_utf8_lossy(&output.stderr).contains("conflict"),
            "{program}: {output:?}"
        );
    }
}

#[test]
fn forwarded_context_controls_self_and_super() {
    let dir = TestDir::new();
    let source = dir.path("forwarded_context.bls");
    fs::write(
        &source,
        r#"
class Parent
  def label()
    'parent'
  end
end
class Child < Parent
  value = 'child'
  def run(callback: func)
    callback($context = $context)
  end
end
def callback()
  self.value.concat(':', super.label(), ':', $context.super.label())
end
def main()
  println(Child.new().run(callback))
end
"#,
    )
    .unwrap();
    assert_success(&compiler().arg(&source).output().unwrap());
    assert_eq!(
        run_program(&dir.path("forwarded_context")),
        b"child:parent:parent\n"
    );
}

#[test]
fn function_lookup_precedes_arguments_and_uses_definition_scope() {
    let dir = TestDir::new();
    let source = dir.path("function_lookup.bls");
    fs::write(
        &source,
        r#"
mixin Selector
  def select()
    action
  end
end
class WithMember
  include Selector
  def action()
    'member'
  end
end
class WithoutMember
  include Selector
end
class Derived < WithoutMember
  def action()
    'derived'
  end
end
class Receiver
  def action()
    'receiver'
  end
  def forward(callback)
    callback($context = $context)
  end
end
class Holder
  var operation: func = first
  metaclass
    self.operation: func = first
    def class_run()
      operation(7)
    end
  end
  def change()
    @operation = second
    9
  end
  def run()
    operation(change())
  end
end
def action()
  'global'
end
def first(value)
  'first:'.concat(value)
end
def second(value)
  'second:'.concat(value)
end
def main()
  receiver = Receiver.new()
  member_selector = WithMember.new().select
  global_selector = WithoutMember.new().select
  inherited_selector = Derived.new().select
  chosen_member = receiver.forward(member_selector)
  chosen_global = receiver.forward(global_selector)
  chosen_inherited = receiver.forward(inherited_selector)
  println(chosen_member())
  println(chosen_global())
  println(chosen_inherited())
  println(Holder.class_run())
  println(Holder.new().run())
end
"#,
    )
    .unwrap();
    assert_success(&compiler().arg(&source).output().unwrap());
    assert_eq!(
        run_program(&dir.path("function_lookup")),
        b"receiver\nglobal\nglobal\nfirst:7\nfirst:9\n"
    );
}

#[test]
fn missing_super_member_is_checked_before_arguments() {
    let dir = TestDir::new();
    let source = dir.path("missing_super.bls");
    fs::write(
        &source,
        r#"
class Parent
end
class Child < Parent
  def run(callback)
    callback($context = $context)
  end
end
def mark()
  println('argument evaluated')
end
def callback()
  $context.super.missing(mark())
end
def main()
  Child.new().run(callback)
end
"#,
    )
    .unwrap();
    assert_success(&compiler().arg(&source).output().unwrap());
    let output = Command::new(dir.path("missing_super")).output().unwrap();
    assert!(!output.status.success());
    assert!(output.stdout.is_empty());
    assert!(String::from_utf8_lossy(&output.stderr).contains("undefined superclass method"));
}

#[test]
fn rebound_implicit_method_calls_remain_member_calls() {
    let dir = TestDir::new();
    let source = dir.path("rebound_member.bls");
    fs::write(
        &source,
        r#"
class Original
  def label()
    'original'
  end
  def callback()
    label()
  end
end
class Receiver
  def run(callback)
    callback($context = $context)
  end
end
def label()
  'global'
end
def main()
  saved = Original.new().callback
  println(Receiver.new().run(saved))
end
"#,
    )
    .unwrap();
    assert_success(&compiler().arg(&source).output().unwrap());
    let output = Command::new(dir.path("rebound_member")).output().unwrap();
    assert!(!output.status.success());
    assert!(output.stdout.is_empty());
    assert!(String::from_utf8_lossy(&output.stderr).contains("undefined member 'label'"));
}

#[test]
fn contexts_are_immutable_and_dollar_names_are_reserved() {
    let dir = TestDir::new();
    let source = dir.path("invalid_context.bls");
    for (body, expected) in [
        ("$context.self = null", "context members are immutable"),
        ("$context.super = null", "context members are immutable"),
        ("$custom = 1", "expected"),
    ] {
        fs::write(&source, format!("def main()\n  {body}\nend\n")).unwrap();
        let output = compiler().arg("--emit-rust").arg(&source).output().unwrap();
        assert!(!output.status.success(), "{body}");
        assert!(
            String::from_utf8_lossy(&output.stderr).contains(expected),
            "{body}: {output:?}"
        );
    }

    fs::write(
        &source,
        "def call(callback)\n callback($context = 1)\nend\ndef main()\n call(println)\nend\n",
    )
    .unwrap();
    assert_success(&compiler().arg(&source).output().unwrap());
    let output = Command::new(dir.path("invalid_context")).output().unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("expected context"));
}

#[test]
fn builtin_function_contexts_do_not_redispatch() {
    let dir = TestDir::new();
    let source = dir.path("builtin_context.bls");
    fs::write(
        &source,
        r#"
class Receiver
  def concat(value)
    println('wrong method')
  end
  def run()
    println('forwarded', $context = $context)
    println((3).$.str($context = $context))
    'string'.concat('!', $context = $context)
  end
end
def main()
  Receiver.new().run()
end
"#,
    )
    .unwrap();
    assert_success(&compiler().arg(&source).output().unwrap());
    let output = Command::new(dir.path("builtin_context")).output().unwrap();
    assert!(!output.status.success());
    assert_eq!(output.stdout, b"forwarded\n#<Receiver>\n");
    assert!(String::from_utf8_lossy(&output.stderr).contains("expected string"));
}

#[test]
fn bare_calls_prefer_members_over_builtin_print() {
    let dir = TestDir::new();
    let source = dir.path("print_member.bls");
    fs::write(
        &source,
        r#"
class Printer
  def println(value)
    'member:'.concat(value)
  end
  def run()
    println('ok')
  end
end
def main()
  println(Printer.new().run())
end
"#,
    )
    .unwrap();
    assert_success(&compiler().arg(&source).output().unwrap());
    assert_eq!(run_program(&dir.path("print_member")), b"member:ok\n");
}

#[test]
fn explicit_builtins_bypass_shadowing_and_are_function_values() {
    let dir = TestDir::new();
    let source = dir.path("explicit_builtins.bls");
    fs::write(
        &source,
        r#"
class Printer
  saved: func = $b.println
  def println(value)
    'member:'.concat(value)
  end
  def run()
    $b.println(println('instance'))
    $b.println('forwarded', $context = $context)
    saved('default')
    callback = def $_(println) { $b.println(println) }
    callback('closure')
  end
end
class ClassPrinter
  def class.println(value)
    'class:'.concat(value)
  end
  def class.run()
    $b.println(println('method'))
  end
end
def local(println)
  $b.println(println('local'))
  output: func = $b.println
  output('saved')
end
def decorate(value)
  'function:'.concat(value)
end
def apply(output: func)
  output('passed')
end
def main()
  local(decorate)
  apply($b.println)
  Printer.new().run()
  ClassPrinter.run()
end
"#,
    )
    .unwrap();
    assert_success(&compiler().arg(&source).output().unwrap());
    assert_eq!(
        run_program(&dir.path("explicit_builtins")),
        b"function:local\nsaved\npassed\nmember:instance\nforwarded\ndefault\nclosure\nclass:method\n"
    );
}

#[test]
fn explicit_builtin_types_bypass_shadowing() {
    let dir = TestDir::new();
    let source = dir.path("explicit_builtin_types.bls");
    fs::write(
        &source,
        r#"class Holder
  string = 'member'
  def create()
    $b.array<$b.string>.new('ok')
  end
end
def select(value: $b.type) -> $b.type
  value
end
def main() -> $b.null_type
  i8 = 'shadowed'
  i16 = 'shadowed'
  string = 'shadowed'
  array = 'shadowed'
  map_mut = 'shadowed'
  value: $b.i16 = 1i8 as $b.i16
  items: $b.array<$b.i16> = $b.array<select($b.i16)>.new(value)
  nested = $b.array<$b.array<$b.i16>>.new(items)
  println(nested[0][0].$.repr())
  map: $b.map_mut<$b.string, $b.i16> = $b.map_mut<$b.string, $b.i16>.new('a', 2i8)
  println(map['a'].$.repr())
  fixed = $b.map_fixed<$b.string, $b.i8>.new('x', 3i8)
  mutable = $b.map_fixed_mut<$b.string, $b.i8>.new('y', 4i8)
  mutable['y'] = 5i8
  println(fixed['x'])
  println(mutable['y'])
  println(Holder.new().create()[0])
  nulls = $b.array<$b.null_type>.new(null)
  println(nulls.length())
  types = [$b.any, $b.null_type, $b.bool, $b.string,
           $b.i8, $b.i16, $b.i32, $b.i64,
           $b.u8, $b.u16, $b.u32, $b.u64,
           $b.f32, $b.f64, $b.class, $b.func, $b.type]
  println(types.length())
end
"#,
    )
    .unwrap();
    assert_success(&compiler().arg(&source).output().unwrap());
    assert_eq!(
        run_program(&dir.path("explicit_builtin_types")),
        b"1i16\n2i16\n3\n5\nok\n1\n17\n"
    );
}

#[test]
fn explicit_builtins_reject_unknown_names_and_assignment() {
    let dir = TestDir::new();
    let source = dir.path("invalid_explicit_builtins.bls");
    for (expression, expected) in [
        ("$b.missing", "undefined built-in 'missing'"),
        ("$builtins.println", "invalid reserved identifier"),
        ("$b", "expected '.'"),
        ("$b.println = 1", "invalid assignment target"),
        ("$b.i8 = 1", "invalid assignment target"),
        ("$b.array", "expected '<'"),
        ("value: $b.missing = 1", "undefined built-in type 'missing'"),
        ("value: $b.println = 1", "undefined built-in type 'println'"),
        (
            "value = 1 as $b.missing",
            "undefined built-in type 'missing'",
        ),
    ] {
        fs::write(&source, format!("def main()\n  {expression}\nend\n")).unwrap();
        let output = compiler().arg(&source).output().unwrap();
        assert!(!output.status.success(), "accepted {expression}");
        assert!(
            String::from_utf8_lossy(&output.stderr).contains(expected),
            "{expression}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
}

#[test]
fn keyword_arguments_and_defaults_across_dispatch() {
    let dir = TestDir::new();
    let source = dir.path("keywords.bls");
    fs::write(
        &source,
        r#"
def mark(value)
  println(value)
  value
end
def collect(first, second = 2, *items, tail = 9)
  println(first)
  println(second)
  println(items)
  println(tail)
end
def fresh(items: map_mut<string, i8> = {})
  println(items.insert('a', 1))
  items.length()
end
def constants(a =
                1i16 + 2i8, b = 7 // -2, c = 3 / 2, d = 3 as i16,
              e = -(1.5f32), f = 2 ** 3, g = 1e308 * 1e308,)
  println(a.$.repr())
  println(b)
  println(c)
  println(d.$.repr())
  println(e.$.repr())
  println(f)
  println(g)
end
mixin Wrapper
  def report(value = 7, *, extra = 8)
    super.report(extra = extra, value = value)
  end
end
class Base
  var value = 0
  def init(value = 3, *, extra = 4)
    @value = value + extra
  end
  def report(value = 5, *, extra = 6)
    value + extra
  end
  def select(base = 1)
    base
  end
  def typed(value: string = '')
    value
  end
  def relay()
    select(child = 9)
  end
  def class.label(value = 2)
    value
  end
end
class Child < Base
  def report(value = 10, *, extra = 20)
    super.report(extra = extra, value = value)
  end
  def select(child = 2)
    child
  end
  def typed(value: i8 = 0)
    value
  end
  def class.label(value = 3)
    super.label(value = value)
  end
end
class Wrapped < Base
  include Wrapper
end
def dispatch(value: Base)
  println(value.typed(value = 2))
  value.relay()
end
def main()
  collect(tail = mark(8), first = mark(1))
  collect(1, 3, 4, 5, tail = 6)
  println(fresh())
  println(fresh())
  constants()
  child = Child.new(extra = 2)
  println(child.value)
  println(child.report(extra = 1))
  println(dispatch(child))
  println(Child.label(value = 4))
  println(Wrapped.new().report(extra = 2))
end
"#,
    )
    .unwrap();
    assert_success(&compiler().arg(&source).output().unwrap());
    assert_eq!(
        run_program(&dir.path("keywords")),
        b"8\n1\n1\n2\n[]\n8\n1\n3\n[4i8, 5i8]\n6\n\n1\n\n1\n3i16\n-4\n1.5\n3i16\n-1.5f32\n8.0\ninf\n5\n11\n2\n9\n4\n9\n"
    );
}

#[test]
fn keyword_arguments_validate_dynamic_targets_at_runtime() {
    let dir = TestDir::new();
    let source = dir.path("dynamic_keywords.bls");
    for (call, expected) in [
        (
            "value.f(missing = 2)",
            "unexpected keyword argument 'missing'",
        ),
        ("value.f(1, x = 2)", "multiple values for argument 'x'"),
        ("value.f(1, 2)", "too many positional arguments"),
    ] {
        fs::write(
            &source,
            format!(
                "class A\n def f(x = 1, *, y = 2)\n x\n end\nend\n\
                 def invoke(value)\n {call}\nend\n\
                 def main()\n invoke(A.new())\nend\n"
            ),
        )
        .unwrap();
        assert_success(&compiler().arg(&source).output().unwrap());
        let output = Command::new(dir.path("dynamic_keywords")).output().unwrap();
        assert!(!output.status.success(), "{call}");
        assert!(
            String::from_utf8_lossy(&output.stderr).contains(expected),
            "{call}: {output:?}"
        );
    }
}

#[test]
fn keyword_arguments_reject_invalid_calls_and_defaults() {
    let dir = TestDir::new();
    let source = dir.path("bad_keywords.bls");
    for (program, expected) in [
        (
            "def f(x = 1, y)\nend\ndef main()\nend",
            "required parameter",
        ),
        (
            "def f(*, x)\nend\ndef main()\nend",
            "keyword-only parameters must have defaults",
        ),
        (
            "def f(x = 1)\nend\ndef main()\n f(nope = 2)\nend",
            "unexpected keyword",
        ),
        (
            "def f(x = 1)\nend\ndef main()\n f(1, x = 2)\nend",
            "multiple values",
        ),
        (
            "def f(x = 1)\nend\ndef main()\n f(x = 1, 2)\nend",
            "positional argument follows",
        ),
        (
            "def f(x = 1)\nend\ndef main()\n f(x = 1, x = 2)\nend",
            "duplicate keyword",
        ),
        (
            "def f(x: i8 = 'bad')\nend\ndef main()\nend",
            "type mismatch",
        ),
        (
            "def f(x: i8, y: string = '')\nend\ndef main()\n f(y = 1, x = 2)\nend",
            "type mismatch",
        ),
        (
            "def f(*,)\nend\ndef main()\nend",
            "solitary '*' must be followed",
        ),
        (
            "def f(x = true + 1)\nend\ndef main()\nend",
            "operands must be numeric",
        ),
    ] {
        fs::write(&source, program).unwrap();
        let output = compiler().arg("--emit-rust").arg(&source).output().unwrap();
        assert!(!output.status.success(), "{program}");
        assert!(
            String::from_utf8_lossy(&output.stderr).contains(expected),
            "{program}: {output:?}"
        );
    }
}

#[test]
fn variadic_positional_arguments_work_across_dispatch() {
    let dir = TestDir::new();
    let source = dir.path("variadic.bls");
    fs::write(
        &source,
        r#"
def collect(label, *items: i16)
  println(label)
  items
end
def mixed *items
  items
end
def change(var *items)
  items = 'changed'
  items
end
mixin Wrapper
  def report()
    super.report(1i8, 2i8)
  end
end
class Base
  var total = 0
  def init(first, *rest)
    @total = first + rest.length()
  end
  def report(*items: i16)
    items
  end
  def class.class_report(*items)
    items
  end
  def class.class.hierarchy_report(*items)
    items
  end
end
class Child < Base
  include Wrapper
  def from_parent()
    super.report(3i8)
  end
  def class.class_from_parent()
    super.class_report('class')
  end
  def class.class.from_hierarchy()
    super.hierarchy_report('hierarchy')
  end
  def fallback()
    collect('implicit', 9i8)
  end
  def class.class_fallback()
    collect('class implicit', 10i8)
  end
end
def main()
  println(collect('empty'))
  println(collect('many', 1i8, 2i8))
  println(mixed(1, 'two', null))
  println(change())
  child = Child.new(5u64, 8, 9)
  println(child.total)
  println(child.report())
  println(child.from_parent())
  println(Child.class_from_parent())
  println(Child.from_hierarchy())
  println(child.fallback())
  println(Child.class_fallback())
end
"#,
    )
    .unwrap();
    assert_success(&compiler().arg(&source).output().unwrap());
    assert_eq!(
        run_program(&dir.path("variadic")),
        b"empty\n[]\nmany\n[1i16, 2i16]\n[1i8, \"two\", null]\nchanged\n7\n[1i16, 2i16]\n[3i16]\n[\"class\"]\n[\"hierarchy\"]\nimplicit\n[9i16]\nclass implicit\n[10i16]\n"
    );
}

#[test]
fn variadic_parameters_reject_invalid_declarations_and_calls() {
    let dir = TestDir::new();
    let source = dir.path("invalid_variadic.bls");
    for (program, expected) in [
        ("def f(*xs, y)\nend\ndef main()\nend", "variadic parameter must be last"),
        ("def f(*xs, *ys)\nend\ndef main()\nend", "variadic parameter must be last"),
        ("def main(*args)\nend", "must take no arguments"),
        ("def f(x, *xs)\nend\ndef main()\n f()\nend", "expects at least 1"),
        ("def f(*xs: i16)\nend\ndef main()\n f(1i8, 'bad')\nend", "type mismatch"),
        ("def f(*xs: missing)\nend\ndef main()\nend", "unknown type"),
        ("class A\n def init(x, *xs)\n end\nend\ndef main()\n A.new()\nend", "expects at least 1"),
        ("mixin M\n def f()\n super.f()\n end\nend\nclass Base\n def f(x, *xs)\n end\nend\nclass A < Base\n include M\nend\ndef main()\nend", "expects at least 1"),
    ] {
        fs::write(&source, program).unwrap();
        let output = compiler().arg("--emit-rust").arg(&source).output().unwrap();
        assert!(!output.status.success(), "{program}");
        assert!(String::from_utf8_lossy(&output.stderr).contains(expected), "{program}: {output:?}");
    }
}

#[test]
fn variadic_arguments_check_dynamic_types_and_method_arity() {
    let dir = TestDir::new();
    let source = dir.path("variadic_runtime.bls");
    for (program, expected) in [
        ("def identity(x)\n x\nend\ndef f(*xs: i16)\n xs\nend\ndef main()\n f(identity('bad'))\nend", "expected i16, got string"),
        ("class A\n def f(x, *xs)\n end\nend\ndef main()\n a = A.new()\n a.f()\nend", "expects at least 1"),
    ] {
        fs::write(&source, program).unwrap();
        assert_success(&compiler().arg(&source).output().unwrap());
        let output = Command::new(dir.path("variadic_runtime")).output().unwrap();
        assert!(!output.status.success(), "{program}");
        assert!(String::from_utf8_lossy(&output.stderr).contains(expected), "{program}: {output:?}");
    }
}

#[test]
fn variadic_parameters_accept_keyword_arrays_across_dispatch() {
    let dir = TestDir::new();
    let source = dir.path("variadic_keyword.bls");
    fs::write(
        &source,
        r#"
def collect(label, *items: i16, suffix = '!')
  println(label.concat(suffix))
  items
end
def rebind(var *items)
  items = 'changed'
  items
end
def collect_any(*items)
  items
end
def apply(*items, &callback = def $_(values){ values })
  callback(items)
end
class Box
  var count = 0u64
  def init(*items)
    @count = items.length()
  end
  def items(*items: i16)
    items
  end
end
def main()
  println(collect('typed', items = [1i8, 2i8], suffix = '?'))
  println(collect('empty', items = []))
  println(collect('nested', items = [3i16]))
  println(collect_any([1, 2]))
  println(apply(items = [7]) <- def $_(values){ values.length() })
  println(rebind(items = [1]))
  box = Box.new(items = [1, 2])
  println(box.count)
  println(box.items(items = [4i8]))
  callback = def $_(*items: i16){ items }
  println(callback(items = [5i8]))
  saved = collect
  println(saved('saved', items = [6i8]))
end
"#,
    )
    .unwrap();
    assert_success(&compiler().arg(&source).output().unwrap());
    assert_eq!(
        run_program(&dir.path("variadic_keyword")),
        b"typed?\n[1i16, 2i16]\nempty!\n[]\nnested!\n[3i16]\n[[1i8, 2i8]]\n1\nchanged\n2\n[4i16]\n[5i16]\nsaved!\n[6i16]\n"
    );
}

#[test]
fn variadic_keyword_arguments_reject_invalid_values() {
    let dir = TestDir::new();
    let source = dir.path("invalid_variadic_keyword.bls");
    for (program, expected) in [
        (
            "def f(*xs)\nend\ndef main()\n f(1, xs = [])\nend",
            "multiple values for argument 'xs'",
        ),
        (
            "def f(*xs)\nend\ndef main()\n f(xs = [], xs = [])\nend",
            "duplicate keyword argument 'xs'",
        ),
        (
            "def f(*xs: i16)\nend\ndef main()\n f(xs = ['bad'])\nend",
            "type mismatch",
        ),
        (
            "def f(var *xs)\nend\ndef main()\n f(xs = 1)\nend",
            "type mismatch",
        ),
    ] {
        fs::write(&source, program).unwrap();
        let output = compiler().arg("--emit-rust").arg(&source).output().unwrap();
        assert!(!output.status.success(), "{program}");
        assert!(
            String::from_utf8_lossy(&output.stderr).contains(expected),
            "{program}: {output:?}"
        );
    }
    for (program, expected) in [
        ("def f(var *xs)\nend\ndef identity(x)\n x\nend\ndef main()\n f(xs = identity(1))\nend", "expected array, got"),
        ("def f(*xs: i16)\nend\ndef identity(x)\n x\nend\ndef main()\n f(xs = identity([1, 'bad']))\nend", "expected i16, got string"),
        ("def f(*xs)\nend\ndef main()\n saved = f\n saved(1, xs = [])\nend", "multiple values for argument 'xs'"),
        ("def main()\n '{}'.fmt(values = [1])\n return\nend", "unexpected keyword argument 'values'"),
    ] {
        fs::write(&source, program).unwrap();
        assert_success(&compiler().arg(&source).output().unwrap());
        let output = Command::new(dir.path("invalid_variadic_keyword")).output().unwrap();
        assert!(!output.status.success(), "{program}");
        assert!(String::from_utf8_lossy(&output.stderr).contains(expected), "{program}: {output:?}");
    }
}

#[test]
fn arrays_support_generic_types_indexing_and_length() {
    let dir = TestDir::new();
    let source = dir.path("arrays.bls");
    fs::write(
        &source,
        r#"class Box
  var value = 0
  numbers: array<i16> = [3i8, 4i8]
  metaclass
    self.labels: array<string> = ['shared']
  end
  def change()
    @value = 9
  end
end
def first(values: array<i16>) -> i16
  values[0]
end
def pass(values: array<array<string>>) -> array<array<string>>
  values
end
def main()
  numbers: array<i16> = [1i8, 2i8]
  println(first(numbers))
  println(numbers.length())
  println(numbers[1] + 3i16)
  nested = pass([['hello'], ['world']])
  println(nested[1][0])
  mixed = [1, 'two', null]
  println(mixed)
  println([].length())
  println([true, false][0])
  println([1, 2].$.repr())
  box = Box.new()
  boxes = [box]
  boxes[0].change()
  println(box.value)
  println(first(box.numbers))
  println(Box.labels[0])
end
"#,
    )
    .unwrap();
    assert_success(&compiler().arg(&source).output().unwrap());
    assert_eq!(
        run_program(&dir.path("arrays")),
        b"1\n2\n5\nworld\n[1i8, \"two\", null]\n0\ntrue\n[1i8, 2i8]\n9\n3\nshared\n"
    );
}

#[test]
fn arrays_reject_invalid_types_and_indexes() {
    let dir = TestDir::new();
    let source = dir.path("invalid_array.bls");
    for (body, expected) in [
        ("items: array<missing> = []", "unknown type 'missing'"),
        (
            "items: array<array<missing>> = []",
            "unknown type 'missing'",
        ),
        ("items: array<i8> = ['wrong']", "type mismatch"),
        ("items: string<i8> = []", "unknown type"),
        ("value = [1]['x']", "array index must be an integer"),
        ("value = 1[0]", "cannot index i8"),
        ("value = [1].length(1)", "takes no arguments"),
        ("items = [1]\n items[0] = 2", "invalid assignment target"),
    ] {
        fs::write(&source, format!("def main()\n {body}\nend\n")).unwrap();
        let output = compiler().arg("--emit-rust").arg(&source).output().unwrap();
        assert!(!output.status.success(), "{body}");
        assert!(
            String::from_utf8_lossy(&output.stderr).contains(expected),
            "{body}: {output:?}"
        );
    }

    for (program, expected) in [
        (
            "class Box\n values: array<i8> = ['wrong']\nend\ndef main()\nend",
            "type mismatch",
        ),
        (
            "class Box\n values = [1 + 2]\nend\ndef main()\nend",
            "class member defaults must be literals",
        ),
    ] {
        fs::write(&source, program).unwrap();
        let output = compiler().arg("--emit-rust").arg(&source).output().unwrap();
        assert!(!output.status.success(), "{program}");
        assert!(
            String::from_utf8_lossy(&output.stderr).contains(expected),
            "{program}: {output:?}"
        );
    }
}

#[test]
fn arrays_check_dynamic_values_and_bounds_at_runtime() {
    let dir = TestDir::new();
    let source = dir.path("array_runtime.bls");
    for (body, expected) in [
        (
            "values: array<i8> = identity([1, 'x'])",
            "expected i8, got string",
        ),
        ("values = [1]\n println(values[1])", "out of bounds"),
        ("values = [1]\n println(values[-1])", "non-negative integer"),
        ("println(identity('x')[0])", "cannot index string"),
        ("println([1][identity('x')])", "non-negative integer"),
    ] {
        fs::write(
            &source,
            format!("def identity(value)\n value\nend\ndef main()\n {body}\n println(null)\nend\n"),
        )
        .unwrap();
        assert_success(&compiler().arg(&source).output().unwrap());
        let output = Command::new(dir.path("array_runtime")).output().unwrap();
        assert!(!output.status.success(), "{body}");
        assert!(
            String::from_utf8_lossy(&output.stderr).contains(expected),
            "{body}: {output:?}"
        );
    }
}

#[test]
fn maps_support_fixed_mutable_and_dynamic_forms() {
    let dir = TestDir::new();
    let source = dir.path("maps.bls");
    fs::write(
        &source,
        r#"def add(values: map_mut<string, any>)
  values.insert('from_func', 7i8)
end
class Shelf
  values: map_mut<string, i8> = {'initial' => 3i8}
end
def main()
  fixed: map_fixed<string, i16> = {'one' => 1i8}
  fixed_mut: map_fixed_mut<string, i16> = {'one' => 2i8}
  fixed_mut['one'] = 4i8
  dynamic: map_mut<string, any> = {}
  dynamic.insert('one', 1i8)
  dynamic['two'] = 'changed'
  println(dynamic.insert('two', 'changed again'))
  add(dynamic)
  println(fixed['one'])
  println(fixed_mut['one'])
  println(dynamic.remove('one'))
  println(dynamic['two'])
  println(dynamic.length())
  println(dynamic)
  nested: map_fixed<i16, array<string>> = {1i8 => ['nested']}
  println(nested[1i8][0])
  shelf = Shelf.new()
  shelf.values.insert('next', 5i8)
  println(shelf.values['next'])
end
"#,
    )
    .unwrap();
    assert_success(&compiler().arg(&source).output().unwrap());
    assert_eq!(
        run_program(&dir.path("maps")),
        b"changed\n1\n4\n1\nchanged again\n2\n{\"two\" => \"changed again\", \"from_func\" => 7i8}\nnested\n5\n"
    );
}

#[test]
fn maps_reject_invalid_types_and_mutations() {
    let dir = TestDir::new();
    let source = dir.path("invalid_map.bls");
    for (body, expected) in [
        ("items: map_mut = {}", "unknown type"),
        ("items: map_mut<any, i8> = {}", "map key type must"),
        (
            "items: map_fixed<array<string>, i8> = {}",
            "map key type must",
        ),
        (
            "items: map_mut<string, missing> = {}",
            "unknown type 'missing'",
        ),
        (
            "items: map_fixed<string, i8> = {'key' => 1}\n items['key'] = 2",
            "cannot assign through index",
        ),
        (
            "items: map_fixed<string, i8> = {'key' => 1}\n items.insert('new', 2)",
            "only available on map_mut",
        ),
        (
            "items: map_mut<string, i8> = {'key' => 1}\n items.insert('new', 'bad')",
            "type mismatch",
        ),
        ("items = {'key' => 1}", "explicit map type annotation"),
    ] {
        fs::write(&source, format!("def main()\n {body}\nend\n")).unwrap();
        let output = compiler().arg("--emit-rust").arg(&source).output().unwrap();
        assert!(!output.status.success(), "{body}");
        assert!(
            String::from_utf8_lossy(&output.stderr).contains(expected),
            "{body}: {output:?}"
        );
    }

    for (body, expected) in [
        (
            "items: map_fixed_mut<string, i8> = {'key' => 1}\n items['missing'] = 2",
            "cannot add a key",
        ),
        (
            "items: map_mut<string, i8> = {}\n items.insert(identity(1), 1)",
            "expected string, got i8",
        ),
        (
            "items: map_mut<string, i8> = {}\n items.insert('key', identity('bad'))",
            "expected i8, got string",
        ),
        (
            "items: map_fixed<string, i8> = {}\n println(items['missing'])",
            "map key not found",
        ),
    ] {
        fs::write(
            &source,
            format!("def identity(value)\n value\nend\ndef main()\n {body}\n println(null)\nend\n"),
        )
        .unwrap();
        assert_success(&compiler().arg(&source).output().unwrap());
        let output = Command::new(dir.path("invalid_map")).output().unwrap();
        assert!(!output.status.success(), "{body}");
        assert!(
            String::from_utf8_lossy(&output.stderr).contains(expected),
            "{body}: {output:?}"
        );
    }
}

#[test]
fn enters_main_once_and_preserves_ordinary_method_names() {
    let dir = TestDir::new();
    let source = dir.path("entrypoint.bls");
    fs::write(
        &source,
        r#"def helper()
  println('helper')
end
class Example
  metaclass
    self.value = 'initialized'
  end
  def main(value)
    value
  end
end
def main() -> null_type
  println(Example.value)
  helper()
  println(Example.new().main('ordinary method'))
  return
  println('unreachable')
end
"#,
    )
    .unwrap();
    let output = compiler().arg(&source).output().unwrap();
    assert_success(&output);
    assert!(output.stderr.is_empty(), "{output:?}");
    assert_eq!(
        run_program(&dir.path("entrypoint")),
        b"initialized\nhelper\nordinary method\n"
    );
    for program in ["def main\nend", "def main()\n  return null\nend"] {
        fs::write(&source, program).unwrap();
        let output = compiler().arg(&source).output().unwrap();
        assert_success(&output);
        assert!(output.stderr.is_empty(), "{output:?}");
        assert!(run_program(&dir.path("entrypoint")).is_empty());
    }
}

#[test]
fn checks_dynamic_entrypoint_returns_at_runtime() {
    let dir = TestDir::new();
    let source = dir.path("entrypoint_return.bls");
    for (value, succeeds) in [("null", true), ("1", false)] {
        fs::write(
            &source,
            format!("def identity(value)\n value\nend\ndef main()\n identity({value})\nend"),
        )
        .unwrap();
        assert_success(&compiler().arg(&source).output().unwrap());
        let output = Command::new(dir.path("entrypoint_return"))
            .output()
            .unwrap();
        assert_eq!(output.status.success(), succeeds, "{output:?}");
        if !succeeds {
            assert!(
                String::from_utf8_lossy(&output.stderr).contains("expected null_type, got i8"),
                "{output:?}"
            );
        }
    }
}

#[test]
fn rejects_scripts_and_invalid_entrypoints_before_rustc() {
    let dir = TestDir::new();
    let source = dir.path("invalid_entrypoint.bls");
    for (program, expected) in [
        (
            "println('outside')",
            "executable statements must be inside a function",
        ),
        ("def helper()\nend", "requires a top-level 'main'"),
        ("def main(value)\nend", "must take no arguments"),
        ("def main() -> i8\n 0\nend", "must return null"),
    ] {
        fs::write(&source, program).unwrap();
        for emit_rust in [false, true] {
            let mut command = compiler();
            if emit_rust {
                command.arg("--emit-rust");
            }
            let output = command.env("PATH", &dir.0).arg(&source).output().unwrap();
            assert!(!output.status.success(), "{program}");
            assert!(output.stdout.is_empty(), "{output:?}");
            assert!(
                String::from_utf8_lossy(&output.stderr).contains(expected),
                "{program}: {output:?}"
            );
            assert!(!dir.path("invalid_entrypoint").exists());
        }
    }
}

#[test]
fn defines_classes_with_declared_members_and_methods() {
    let dir = TestDir::new();
    let source = dir.path("classes.bls");
    fs::write(
        &source,
        r#"def main()
  first = Person.new('Ada')
  alias = first
  second = Person.new('Grace')
  println(first.describe())
  println(first.local('local'))
  println(first.explicit())
  println(first.via_self())
  println(first.call_helper())
  println(first.call_global())
  println('person='.concat(first))
  println(first.note)
  first.age = 42
  println(alias.rename('Lovelace'))
  println(first.name)
  println(first.age)
  println(second.name)
  println(second.age)
  println(Box.new().get())
  println(Empty.new())
end

class Person
          var name = 'anonymous'
          var age = 0
  note = null
  def init(name)
    @name = name
  end
  def describe()
    'Hello '.concat(name, ' ', age)
  end
  def rename(name)
    @name = name
  end
  def local(name)
    name
  end
  def explicit()
    @name
  end
  def via_self()
    self.name
  end
  def helper()
    'method'
  end
  def call_helper()
    helper()
  end
  def call_global()
    global()
  end
  def $.str()
    @name
  end
end
def helper()
  'global helper'
end
def global()
  'global'
end
class Box
  def get()
    value
  end
  value = 2
end
class Empty
end
"#,
    )
    .unwrap();
    let output = compiler().arg(&source).output().unwrap();
    assert_success(&output);
    assert!(
        output.stderr.is_empty(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        run_program(&dir.path("classes")),
        b"Hello Ada 0\nlocal\nAda\nAda\nmethod\nglobal\nperson=Ada\n\nLovelace\nLovelace\n42\nGrace\n0\n2\n#<Empty>\n"
    );
}

#[test]
fn class_references_and_member_assignment_evaluate_once() {
    let dir = TestDir::new();
    let source = dir.path("object_references.bls");
    fs::write(
        &source,
        r#"def main()
  original = Holder.new(1.0f32)
  wrapper = Holder.new(original)
  println(wrapper.item.item)
  receiver(wrapper).item = replacement()
  println(wrapper.item)
  println(original.item)
  println(original.clear())
  println(original.item)
end

class Holder
          var item = null
  def init(item)
    @item = item
  end
  def clear()
    @item = null
  end
end
def receiver(value)
  println('receiver')
  value
end
def replacement()
  println('replacement')
  'changed'
end
"#,
    )
    .unwrap();
    assert_success(&compiler().arg(&source).output().unwrap());
    assert_eq!(
        run_program(&dir.path("object_references")),
        b"1.0\nreceiver\nreplacement\nchanged\n1.0\n\n\n"
    );
}

#[test]
fn class_and_method_names_do_not_collide_in_generated_rust() {
    let dir = TestDir::new();
    let source = dir.path("class_names.bls");
    fs::write(
        &source,
        "def main()\n  println(A.new().B_c())\n  println(A_B.new().c())\nend\n\nclass A\n def B_c()\n  'first'\n end\nend\nclass A_B\n def c()\n  'second'\n end\nend\n",
    )
    .unwrap();
    assert_success(&compiler().arg(&source).output().unwrap());
    assert_eq!(run_program(&dir.path("class_names")), b"first\nsecond\n");
}

#[test]
fn inherits_members_methods_constructors_and_dynamic_dispatch() {
    let dir = TestDir::new();
    let source = dir.path("inheritance.bls");
    fs::write(
        &source,
        r#"def main()
  child = Child.new('Ada')
  parent: Parent = child
  println(parent.name)
  println(child.label)
  println(parent.greeting())
  println(parent.identity().name)
end

class Child < Parent
  var label = 'child'
  def speak()
    'child'
  end
end
class Parent
  var name = 'anonymous'
  def init(name)
    @name = name
  end
  def speak()
    'parent'
  end
  def greeting()
    'hello '.concat(name, ' ', speak())
  end
  def identity()
    self
  end
end
"#,
    )
    .unwrap();
    assert_success(&compiler().arg(&source).output().unwrap());
    assert_eq!(
        run_program(&dir.path("inheritance")),
        b"Ada\nchild\nhello Ada child\nAda\n"
    );
}

#[test]
fn super_dispatch_starts_at_the_defining_methods_parent() {
    let dir = TestDir::new();
    let source = dir.path("super.bls");
    fs::write(
        &source,
        r#"def main()
  child = Child.new()
  println(child.via_super())
  println(child.via_inherited_super())
  println(child.description())
end

class Root
  def message()
    'root'
  end
  def description()
    'root '.concat(self.message())
  end
end
class Parent < Root
  def message()
    'parent'
  end
  def via_super()
    super.message()
  end
  def description()
    'parent '.concat(super.description())
  end
end
class Child < Parent
  def message()
    'child'
  end
  def via_super()
    super.message()
  end
  def via_inherited_super()
    super.via_super()
  end
end
"#,
    )
    .unwrap();
    assert_success(&compiler().arg(&source).output().unwrap());
    assert_eq!(
        run_program(&dir.path("super")),
        b"parent\nroot\nparent root child\n"
    );
}

#[test]
fn defines_class_methods_and_per_class_and_hierarchy_members() {
    let dir = TestDir::new();
    let source = dir.path("class_members.bls");
    fs::write(
        &source,
        r#"def main()
  println(Base.id())
  println(Child.id())
  println(Base.label())
  println(Child.label())
  Base.increment()
  Base.increment()
  Child.increment()
  println(Base.count)
  println(Child.count)
  Base.increment_shared()
  Child.increment_shared()
  println(Base.shared)
  println(Child.shared)
  println(Child.hierarchy_id())
  println(Child.make())
end

class Base
  var value = 'instance'
  metaclass
    self.value = 'base class'
    var self.count = 0
    var class.class.shared = 0
    def label()
      self.value
    end
    def increment()
      self.count = self.count + 1
    end
    def increment_shared()
      self.shared = self.shared + 1
    end
    def make()
      self.new()
    end
  end
  def class.id()
    'base:'.concat(self.label())
  end
  def class.class.hierarchy_id()
    'hierarchy:'.concat(self.id())
  end
end
class Child < Base
  metaclass
    value = 'child class'
  end
  def class.id()
    'child:'.concat(super.id())
  end
end
"#,
    )
    .unwrap();
    assert_success(&compiler().arg(&source).output().unwrap());
    assert_eq!(
        run_program(&dir.path("class_members")),
        b"base:base class\nchild:base:child class\nbase class\nchild class\n2\n1\n2\n2\nhierarchy:child:base:child class\n#<Child>\n"
    );
}

#[test]
fn includes_instance_and_class_side_mixins_in_ruby_order() {
    let dir = TestDir::new();
    let source = dir.path("mixins.bls");
    fs::write(
        &source,
        r#"def main()
  base = Base.new()
  println(base.message())
  println(base.increment())
  println(base.increment())
  println(base.count)
  println(Base.new().count)
  println(Child.new().message())
  println(Ordered.new().message())
  println(Own.new().message())
  println(WithMixinInit.new('created').value)
  println(Registry.increment())
  println(RegistryChild.increment())
  println(Registry.count)
  println(RegistryChild.count)
  println(Registry.class_message())
  println(RegistryChild.class_message())
  println(ChildWithSuper.new().ancestor())
end

mixin BaseMessage
  def message()
    'base'
  end
end
mixin DecoratedMessage
  include BaseMessage
  def message()
    'decorated '.concat(super.message())
  end
end
mixin OverrideMessage
  def message()
    'mixin'
  end
end
mixin InitialValue
  var value = 'default'
  def init(value)
    @value = value
  end
end
mixin Counter
  var count = 0
  def increment()
    @count = @count + 1
    @count
  end
end
mixin ClassCounter
  var count = 0
  def increment()
    self.count = self.count + 1
    self.count
  end
end
mixin BaseClassMessage
  def class_message()
    'base class'
  end
end
mixin DecoratedClassMessage
  def class_message()
    'decorated '.concat(super.class_message())
  end
end
mixin ParentMethod
  def ancestor()
    'parent mixin'
  end
end
class Base
  include DecoratedMessage
  include Counter
end
class Child < Base
  include OverrideMessage
end
class Ordered
  include OverrideMessage
  include BaseMessage
end
class Own < Base
  include OverrideMessage
  def message()
    'class'
  end
end
class Registry
  metaclass
    include ClassCounter
    include BaseClassMessage
    include DecoratedClassMessage
  end
end
class RegistryChild < Registry
end
class WithMixinInit
  include InitialValue
end
class ParentWithMixin
  include ParentMethod
end
class ChildWithSuper < ParentWithMixin
  def ancestor()
    'child '.concat(super.ancestor())
  end
end
"#,
    )
    .unwrap();
    assert_success(&compiler().arg(&source).output().unwrap());
    assert_eq!(
        run_program(&dir.path("mixins")),
        b"decorated base\n1\n2\n2\n0\nmixin\nbase\nclass\ncreated\n1\n1\n1\n1\ndecorated base class\ndecorated base class\nchild parent mixin\n"
    );
}

#[test]
fn initialize_is_an_ordinary_method_not_a_constructor() {
    let dir = TestDir::new();
    let source = dir.path("initializers.bls");
    fs::write(
        &source,
        r#"def main()
  legacy = Legacy.new()
  println(legacy.value)
  legacy.initialize('manual')
  println(legacy.value)
  current = Current.new('constructed')
  println(current.value)
  current.initialize('manual')
  println(current.value)
end

class Legacy
          var value = 'default'
  def initialize(value)
    @value = value
  end
end
class Current
  var value = 'default'
  def init(value)
    @value = value
  end
  def initialize(value)
    @value = value
  end
end
"#,
    )
    .unwrap();
    assert_success(&compiler().arg(&source).output().unwrap());
    assert_eq!(
        run_program(&dir.path("initializers")),
        b"default\nmanual\nconstructed\nmanual\n"
    );
}

#[test]
fn rejects_invalid_class_definitions_and_constructors() {
    let dir = TestDir::new();
    let source = dir.path("invalid_class.bls");
    for (program, expected) in [
        ("def main()\nend\n\nclass bad\nend\n", "class names must start"),
        ("def main()\nend\n\nclass A\nend\nclass A\nend\n", "already defined"),
        (
            "def main()\nend\n\nclass A\n x = 1\n x = 2\nend\n",
            "member 'x' is already defined",
        ),
        (
            "def main()\nend\n\nclass A\n def f()\n end\n def f()\n end\nend\n",
            "method 'f' is already defined",
        ),
        (
            "def main()\nend\n\nclass A\n def f()\n @missing = 1\n end\nend\n",
            "undefined member 'missing'",
        ),
        (
            "def main()\nend\n\nclass A\n def f()\n missing\n end\nend\n",
            "undefined member 'missing'",
        ),
        (
            "def main()\nend\n\nclass A\n x = 1\n def f()\n self.x = 2\n end\nend\n",
            "use '@x' to assign",
        ),
        (
            "def main()\nend\n\nclass A\n x = 1\n def f()\n @x = 2\n end\nend\n",
            "cannot assign to immutable member 'x'",
        ),
        ("def main()\n  true = 1\n  return\nend\n", "cannot assign to 'true'"),
        ("def main()\n  false = 1\n  return\nend\n", "cannot assign to 'false'"),
        ("def main()\n  null = 1\n  return\nend\n", "cannot assign to 'null'"),
        ("def main()\n  var true = 1\n  return\nend\n", "cannot declare variable 'true'"),
        ("def main()\n  var null = 1\n  return\nend\n", "cannot declare variable 'null'"),
        ("def main()\nend\n\ndef f(true)\nend\n", "invalid parameter name 'true'"),
        ("def main()\nend\n\ndef f(null)\nend\n", "invalid parameter name 'null'"),
        ("def main()\nend\n\ndef null()\nend\n", "cannot define function 'null'"),
        ("def main()\n  if true\n    1", "expected 'end' to close conditional"),
        ("def main()\n  if\n    1\n  end\n  return\nend\n", "expected a string, number"),
        (
            "def main()\nend\n\nclass A\n x = println('bad')\nend\n",
            "class member defaults must be literals",
        ),
        (
            "def main()\nend\n\nclass A\n metaclass\n  println('bad')\n end\nend\n",
            "expected '='",
        ),
        (
            "def main()\n  A.x = 2\n  return\nend\n\nclass A\n metaclass\n  x = 1\n end\nend\n",
            "cannot assign to immutable class member 'x' of A",
        ),
        (
            "def main()\nend\n\nclass A\n include Missing\nend\n",
            "undefined mixin 'Missing'",
        ),
        (
            "def main()\nend\n\nmixin A\n include B\nend\nmixin B\n include A\nend\n",
            "mixin inclusion cycle",
        ),
        (
            "def main()\nend\n\nmixin State\n x = 1\nend\nclass A\n x = 2\n include State\nend\n",
            "conflicts with a member of class 'A'",
        ),
        (
            "def main()\nend\n\nmixin MissingMember\n def read()\n  @missing\n end\nend\nclass A\n include MissingMember\nend\n",
            "undefined member 'missing' for mixin",
        ),
        (
            "def main()\nend\n\nmixin MissingSuper\n def call()\n  super.missing()\n end\nend\nclass A\n include MissingSuper\nend\n",
            "undefined superclass method 'missing' after mixin",
        ),
        (
            "def main()\nend\n\nmixin ParentMethod\n def call(value)\n end\nend\nmixin ChildMethod\n def call()\n  super.call()\n end\nend\nclass A\n include ParentMethod\n include ChildMethod\nend\n",
            "superclass method 'call' expects 1 argument(s), got 0",
        ),
        ("def main()\nend\n\nclass A\n println('bad')\nend\n", "expected '='"),
        ("def main()\nend\n\nclass A < B\nend\n", "undefined parent class 'B'"),
        (
            "def main()\nend\n\nclass A < i32\nend\n",
            "cannot inherit from built-in type 'i32'",
        ),
        ("def main()\nend\n\nclass A < Missing\nend\n", "undefined parent class 'Missing'"),
        (
            "def main()\nend\n\nclass A < B\nend\nclass B < A\nend\n",
            "inheritance cycle involving class",
        ),
        (
            "def main()\nend\n\nclass A < B < C\nend\n",
            "expected a newline or ';' after class header",
        ),
        (
            "def main()\n  A.new(1)\n  return\nend\n\nclass A\nend\n",
            "expects 0 constructor argument(s), got 1",
        ),
        (
            "def main()\n  A.new()\n  return\nend\n\nclass A\n def init(x)\n end\nend\n",
            "expects 1 constructor argument(s), got 0",
        ),
        (
            "def main()\n  A.new(1)\n  return\nend\n\nclass A\n def initialize(x)\n end\nend\n",
            "expects 0 constructor argument(s), got 1",
        ),
        ("def main()\n  Missing.new()\n  return\nend\n", "undefined class 'Missing'"),
        ("def main()\n  @name = 1\n  return\nend\n", "only available inside methods"),
        (
            "def main()\nend\n\nclass A\n def f()\n missing()\n end\nend\n",
            "undefined function or method 'missing'",
        ),
        (
            "def main()\nend\n\nclass A\n def f(x)\n end\n def g()\n f()\n end\nend\n",
            "expects 1 argument(s), got 0",
        ),
    ] {
        fs::write(&source, program).unwrap();
        let output = compiler().arg(&source).output().unwrap();
        assert!(!output.status.success(), "{program}");
        let stderr = String::from_utf8(output.stderr).unwrap();
        assert!(stderr.contains("invalid_class.bls:"), "{stderr}");
        assert!(stderr.contains(expected), "{program}: {stderr}");
        assert!(!dir.path("invalid_class").exists());
    }
}

#[test]
fn rejects_undeclared_members_and_invalid_methods_at_runtime() {
    let dir = TestDir::new();
    let source = dir.path("class_error.bls");
    for (program, expected) in [
        (
            "def main()\n  a = A.new()\n  println(a.missing)\nend\n\nclass A\n x = 1\nend\n",
            "undefined member 'missing' for A",
        ),
        (
            "def main()\n  a = A.new()\n  a.x = 2\n  return\nend\n\nclass A\n x = 1\nend\n",
            "cannot assign to immutable member 'x'",
        ),
        (
            "def main()\n  a = A.new()\n  a.missing = 2\n  return\nend\n\nclass A\n x = 1\nend\n",
            "undefined member 'missing' for A",
        ),
        (
            "def main()\n  A.new().missing()\n  return\nend\n\nclass A\nend\n",
            "undefined member 'missing' for A",
        ),
        (
            "def main()\n  A.new().f()\n  return\nend\n\nclass A\n def f(x)\n end\nend\n",
            "method 'f' expects 1 argument(s), got 0",
        ),
        (
            "def main()\n  println(A.new())\nend\n\nclass A\n def $.str()\n 1\n end\nend\n",
            "$.str must return a string",
        ),
    ] {
        fs::write(&source, program).unwrap();
        assert_success(&compiler().arg(&source).output().unwrap());
        let output = Command::new(dir.path("class_error")).output().unwrap();
        assert!(!output.status.success(), "{program}");
        assert!(String::from_utf8_lossy(&output.stderr).contains(expected));
    }
}

#[test]
fn defines_and_calls_generic_functions() {
    let dir = TestDir::new();
    let source = dir.path("functions.bls");
    fs::write(
        &source,
        r#"def main()
  println(identity('forward'))
  outer = 'outside'
  println(change(outer))
  println(outer)
  println(greet('world', '!'))
  println(identity(42))
  println(identity(1.0f32))
  println(identity(-0.0))
  println(assignment())
  println(CamelCase('returned'))
  println(wrap('nested'))
  println(join('A', 2))
  println(identity('a').concat('b', empty()))
  println(join(side('left'), side('right')))
  println('value: '.concat(identity(1.0)))
  println(identity(7).$.str())
  println(empty())
  println(printing('side effect'))
  println(println('nested print'))
end

def identity(value)
  value
end
def greet(name, suffix)
  'Hello '.concat(name, suffix)
end
def CamelCase(value)
  return value
  println('unreachable')
end
def assignment()
  value = 18446744073709551615u64
end
def empty
end
def printing(value)
  println(value)
end
def wrap value
  return identity(value)
end
def join(left, right)
  left.concat(right)
end
def side(value)
  println(value)
  value
end
def change(var value)
  value = 'inside'
end
"#,
    )
    .unwrap();
    let output = compiler().arg(&source).output().unwrap();
    assert_success(&output);
    assert!(
        output.stderr.is_empty(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        run_program(&dir.path("functions")),
        b"forward\ninside\noutside\nHello world!\n42\n1.0\n-0.0\n18446744073709551615\n\
          returned\nnested\nA2\nab\nleft\nright\nleftright\nvalue: 1.0\n7\n\
          \nside effect\n\nnested print\n\n"
    );
}

#[test]
fn nested_print_and_recursive_function_compile() {
    let dir = TestDir::new();
    let source = dir.path("nested_print.bls");
    fs::write(&source, "def main()\n  println(println('inner'))\nend\n").unwrap();
    assert_success(&compiler().arg(&source).output().unwrap());
    assert_eq!(run_program(&dir.path("nested_print")), b"inner\n\n");

    fs::write(&source, "def main()\nend\n\ndef unused()\n 1\nend\n").unwrap();
    let output = compiler().arg(&source).output().unwrap();
    assert_success(&output);
    assert!(
        output.stderr.is_empty(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );

    fs::write(
        &source,
        "def main()\nend\n\ndef repeat(value)\n repeat(value)\nend\n",
    )
    .unwrap();
    assert_success(&compiler().arg(&source).output().unwrap());
}

#[test]
fn reports_invalid_function_definitions_and_calls() {
    let dir = TestDir::new();
    let source = dir.path("functions.bls");
    for (program, expected) in [
        (
            "def main()\n  missing()\n  return\nend\n",
            "undefined function 'missing'",
        ),
        (
            "def main()\n  f()\n  return\nend\n\ndef f(a)\n a\nend\n",
            "expects 1 argument(s), got 0",
        ),
        (
            "def main()\n  f(1, 2)\n  return\nend\n\ndef f(a)\n a\nend\n",
            "expects 1 argument(s), got 2",
        ),
        (
            "def main()\nend\n\ndef f(a, a)\nend\n",
            "duplicate parameter 'a'",
        ),
        (
            "def main()\nend\n\ndef f(value)\n value = 'changed'\nend\n",
            "cannot reassign immutable variable 'value'",
        ),
        (
            "def main()\nend\n\ndef f()\nend\ndef f()\nend\n",
            "already defined",
        ),
        ("def main()\nend\n\ndef f()\n 1\n", "expected 'end'"),
        (
            "return 1",
            "executable statements must be inside a function",
        ),
        ("end", "unexpected 'end'"),
        (
            "def main()\n  outer = 1\n  return\nend\n\ndef f()\n outer\nend\n",
            "undefined variable 'outer'",
        ),
        (
            "def main()\nend\n\ndef println(x)\n x\nend\n",
            "cannot define function 'println'",
        ),
    ] {
        fs::write(&source, program).unwrap();
        let output = compiler().arg(&source).output().unwrap();
        assert!(!output.status.success(), "{program}");
        let stderr = String::from_utf8(output.stderr).unwrap();
        assert!(stderr.contains("functions.bls:"), "{stderr}");
        assert!(stderr.contains(expected), "{program}: {stderr}");
        assert!(!dir.path("functions").exists());
    }
}

#[test]
fn reports_dynamic_method_errors_at_runtime() {
    let dir = TestDir::new();
    let source = dir.path("runtime_error.bls");
    for (program, expected) in [
        (
            "def main()\n  f(1)\n  return\nend\n\ndef f(x)\n x.concat('!')\nend\n",
            "undefined member 'concat' for integer",
        ),
        (
            "def main()\n  f('x')\n  return\nend\n\ndef f(x)\n x.$.unknown()\nend\n",
            "undefined member '$.unknown' for string",
        ),
    ] {
        fs::write(&source, program).unwrap();
        assert_success(&compiler().arg(&source).output().unwrap());
        let output = Command::new(dir.path("runtime_error")).output().unwrap();
        assert!(!output.status.success());
        let stderr = String::from_utf8(output.stderr).unwrap();
        assert!(stderr.contains(expected), "{stderr}");
    }
}

#[test]
fn compiles_and_runs_string_literals() {
    let dir = TestDir::new();
    let source = dir.path("example.bls");
    fs::write(
        &source,
        r##"def main()
  println('Hello world!')
  println("quotes: \" \\ \n\t \u{1F600} \xC3\xA9")
  println('single: \' \\ \n')
  println("{} {danger} # and 😀")
  println("nul:\0end")
  println('multiple
lines')
end
"##,
    )
    .unwrap();
    let output = compiler().arg(&source).output().unwrap();
    assert_success(&output);
    assert_eq!(
        run_program(&dir.path("example")),
        "Hello world!\nquotes: \" \\ \n\t 😀 é\nsingle: ' \\ \\n\n{} {danger} # and 😀\nnul:\0end\nmultiple\nlines\n".as_bytes()
    );
}

#[test]
fn round_trips_control_characters_and_unicode_through_rust() {
    let dir = TestDir::new();
    let source = dir.path("characters.bls");
    let mut value: String = (0..=127).map(char::from).collect();
    value.push_str("\u{85}\u{200d}\u{2028}\u{feff}é😀\u{10ffff}");
    let mut program = String::from("def main()\n  println(\"");
    for ch in value.chars() {
        if matches!(ch, '\\' | '"' | '#') {
            program.push('\\');
        }
        program.push(ch);
    }
    program.push_str("\")\nend\n");
    fs::write(&source, program).unwrap();
    assert_success(&compiler().arg(&source).output().unwrap());
    value.push('\n');
    assert_eq!(run_program(&dir.path("characters")), value.as_bytes());
}

#[test]
fn compiles_and_runs_integers_and_generic_variables() {
    let dir = TestDir::new();
    let source = dir.path("values.bls");
    fs::write(
        &source,
        r#"def main()
  println(0)
  println(-0)
  println(000_012)
  println(9_223_372_036_854_775_807)
  println(-9_223_372_036_854_775_808)
  var value = 1_234
  saved = value
  value = "hello 😀"
  println(value)
  println(saved)
  var saved_again = value
  value = -2
  println(saved_again)
  println(value)
  match = 42
  _name9 = match
  println(_name9)
  print = println
  println = "still callable"
  print(println)
end
"#,
    )
    .unwrap();
    let output = compiler().arg(&source).output().unwrap();
    assert_success(&output);
    assert!(
        output.stderr.is_empty(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        run_program(&dir.path("values")),
        "0\n0\n12\n9223372036854775807\n-9223372036854775808\n\
         hello 😀\n1234\nhello 😀\n-2\n42\nstill callable\n"
            .as_bytes()
    );
}

#[test]
fn immutable_bindings_require_var_for_reassignment() {
    let dir = TestDir::new();
    let source = dir.path("binding_mutability.bls");
    fs::write(
        &source,
        r#"def main()
  var value = 1
  value = 'changed'
  println(value)
  println(replace('original'))
end

def replace(var argument)
  argument = 2.5
end
"#,
    )
    .unwrap();
    assert_success(&compiler().arg(&source).output().unwrap());
    assert_eq!(
        run_program(&dir.path("binding_mutability")),
        b"changed\n2.5\n"
    );

    for (program, expected) in [
        (
            "def main()\n  value = 1\n  value = 2\n  return\nend\n",
            "immutable variable 'value'",
        ),
        (
            "def main()\nend\n\ndef replace(value)\n value = 2\nend\n",
            "immutable variable 'value'",
        ),
        (
            "def main()\n  var value = 1\n  var value = 2\n  return\nend\n",
            "already defined",
        ),
    ] {
        fs::write(&source, program).unwrap();
        let output = compiler().arg(&source).output().unwrap();
        assert!(!output.status.success(), "{program}");
        assert!(
            String::from_utf8_lossy(&output.stderr).contains(expected),
            "{program}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
}

#[test]
fn selects_integer_types_and_executes_all_widths() {
    let dir = TestDir::new();
    let source = dir.path("integer_types.bls");
    fs::write(
        &source,
        r#"def main()
  var value = 127
  println(value.$.str())
  value = 128
  println(value)
  value = -129s
  println(value)
  value = 255u
  println(value)
  value = 256u
  println(value)
  value = 18446744073709551615u
  println(value.$.str())
  println(-32768i16)
  println(-2147483648i32)
  println(-9223372036854775808i64)
  println('types: '.concat(-128i8, ',', 1i16, ',', 1i32, ',', 1i64, ',', 255u8, ',', 1u16, ',', 1u32, ',', 1u64))
end
"#,
    )
    .unwrap();
    let generated = compiler().arg("--emit-rust").arg(&source).output().unwrap();
    assert_success(&generated);
    let generated = String::from_utf8(generated.stdout).unwrap();
    for expected in [
        "RefCell::new(BloodstoneValue::from(127i8))",
        "let value = BloodstoneValue::from(128i16);",
        "let value = BloodstoneValue::from(-129i16);",
        "let value = BloodstoneValue::from(255u8);",
        "let value = BloodstoneValue::from(256u16);",
        "let value = BloodstoneValue::from(18446744073709551615u64);",
        "-128i8",
        "1i16",
        "1i32",
        "1i64",
        "255u8",
        "1u16",
        "1u32",
        "1u64",
    ] {
        assert!(
            generated.contains(expected),
            "missing {expected} in {generated}"
        );
    }
    let output = compiler().arg(&source).output().unwrap();
    assert_success(&output);
    assert_eq!(
        run_program(&dir.path("integer_types")),
        b"127\n128\n-129\n255\n256\n18446744073709551615\n-32768\n\
          -2147483648\n-9223372036854775808\ntypes: -128,1,1,1,255,1,1,1\n"
    );
}

#[test]
fn compiles_and_runs_conditional_blocks() {
    let dir = TestDir::new();
    let source = dir.path("conditionals.bls");
    fs::write(
        &source,
        r#"def main()
  if false
    println('no')
  elif null
    println('also no')
  elif 0
    println('zero')
  else
    println('wrong')
  end

  if true
    println('yes')
  else
    println('no')
  end

  var value = 'before'
  if false
    value = 'no'
  else
    value = 'after'
  end
  println(value)

  println(choose(false))
  println(choose('anything'))
end

def choose(value)
  if value
    'chosen'
  else
    'fallback'
  end
end
"#,
    )
    .unwrap();
    let output = compiler().arg(&source).output().unwrap();
    assert_success(&output);
    assert_eq!(
        run_program(&dir.path("conditionals")),
        b"zero\nyes\nafter\nfallback\nchosen\n"
    );
}

#[test]
fn postfix_if_evaluates_its_condition_before_the_statement() {
    let dir = TestDir::new();
    let source = dir.path("postfix_if.bls");
    fs::write(
        &source,
        r#"def main()
  var count = 0
  count = count + 1 if count < 1
  count = count + 1 if count < 1
  println(count) if count > 0
  println('wrong') if count < 0
end
"#,
    )
    .unwrap();
    let output = compiler().arg(&source).output().unwrap();
    assert_success(&output);
    assert_eq!(run_program(&dir.path("postfix_if")), b"1\n");
}

#[test]
fn postfix_if_condition_does_not_see_its_statement_bindings() {
    let dir = TestDir::new();
    let source = dir.path("invalid_postfix_if.bls");
    fs::write(&source, "def main()\n  created = 1 if created\nend\n").unwrap();
    let output = compiler().arg(&source).output().unwrap();
    assert!(!output.status.success());
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("undefined variable 'created'"),
        "unexpected error: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn compiles_and_runs_loop_control() {
    let dir = TestDir::new();
    let source = dir.path("loop_control.bls");
    fs::write(
        &source,
        r#"def main()
  var count = 0
  loop
    count = count + 1
    continue if count < 3
    println(count)
    break if count >= 5
  end

  var outer = 0
  loop
    outer = outer + 1
    var inner = 0
    loop
      inner = inner + 1
      if inner < 2
        continue
      end
      println(outer * 10 + inner)
      break
    end
    if outer >= 2
      break
    end
  end

  loop
    def nested(){ 'nested closure' }
    println(nested())
    break
  end
end
"#,
    )
    .unwrap();
    let output = compiler().arg(&source).output().unwrap();
    assert_success(&output);
    assert_eq!(
        run_program(&dir.path("loop_control")),
        b"3\n4\n5\n12\n22\nnested closure\n"
    );
}

#[test]
fn rejects_loop_control_outside_its_function_local_loop() {
    for (source, message) in [
        ("break", "'break' is only allowed inside a loop"),
        ("continue", "'continue' is only allowed inside a loop"),
        (
            "loop\n  def closure()\n    break\n  end\nend",
            "'break' is only allowed inside a loop",
        ),
    ] {
        let dir = TestDir::new();
        let source_path = dir.path("invalid_loop_control.bls");
        fs::write(&source_path, format!("def main()\n{source}\nend\n")).unwrap();
        let output = compiler().arg(&source_path).output().unwrap();
        assert!(!output.status.success(), "unexpectedly accepted {source:?}");
        assert!(
            String::from_utf8_lossy(&output.stderr).contains(message),
            "unexpected error for {source:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
}

#[test]
fn loop_control_runs_finally_and_preserves_returns() {
    let dir = TestDir::new();
    let source = dir.path("loop_finally.bls");
    fs::write(
        &source,
        r#"def returned()
  loop
    try
      return 'returned'
    finally
      println('return finally')
    end
  end
end

def main()
  var count = 0
  loop
    count = count + 1
    try
      if count < 2
        continue
      end
      break
    catch std::base_exception
      println('caught control transfer')
    finally
      println(count)
    end
  end
  println(returned())
end
"#,
    )
    .unwrap();
    let output = compiler().arg(&source).output().unwrap();
    assert_success(&output);
    assert_eq!(
        run_program(&dir.path("loop_finally")),
        b"1\n2\nreturn finally\nreturned\n"
    );
}

#[test]
fn conditional_truthiness_preserves_effects_without_cloning_bindings() {
    let dir = TestDir::new();
    let source = dir.path("truthiness.bls");
    fs::write(
        &source,
        r#"def main()
  var value = ''
  if false
    value = false
  end
  if value
    println('empty string')
  end
  value = false
  if value
    println('wrong')
  elif mark(null)
    println('wrong')
  elif mark(0)
    println('zero')
  elif mark(true)
    println('wrong')
  end
  if mark(true)
    println('true')
  end
  if 'prefix'.concat(mark(false))
    println('concat')
  end
  if println('printed')
    println('wrong')
  end
  item = Item.new()
  if item.field
    println('wrong')
  else
    println(item.check())
  end
  if 0.0
    println('float')
  end
  if 'unique-condition-only'
    println('literal')
  end
  return
end

def mark(value)
  println('evaluated')
  value
end
class Item
  var field = null
  def check()
    if self
      'self'
    end
  end
end
"#,
    )
    .unwrap();
    let generated = compiler().arg("--emit-rust").arg(&source).output().unwrap();
    assert_success(&generated);
    let generated = String::from_utf8(generated.stdout).unwrap();
    assert!(generated.contains("_bloodstone_truthy(&_bloodstone_0.borrow())"));
    assert!(generated.contains("_bloodstone_truthy(&_bloodstone_self)"));
    assert!(!generated.contains("_bloodstone_truthy(&_bloodstone_0.clone())"));
    assert!(generated.contains("if false"));
    assert!(generated.contains("if true"));
    assert!(!generated.contains("String::from(\"unique-condition-only\")"));
    assert!(!generated.contains("_bloodstone_truthy(&BloodstoneValue::from(0.0f64))"));

    let output = compiler().arg(&source).output().unwrap();
    assert_success(&output);
    assert!(
        output.stderr.is_empty(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        run_program(&dir.path("truthiness")),
        b"empty string\nevaluated\nevaluated\nzero\nevaluated\ntrue\nevaluated\nconcat\nprinted\nself\nfloat\nliteral\n"
    );
}

#[test]
fn literal_only_conditionals_compile_without_warnings() {
    let dir = TestDir::new();
    let source = dir.path("literal_conditions.bls");
    fs::write(
        &source,
        "def main()\n  if null\n    println('wrong')\n  elif ''\n    println('yes')\n  end\n  return\nend\n",
    )
    .unwrap();
    let output = compiler().arg(&source).output().unwrap();
    assert_success(&output);
    assert!(
        output.stderr.is_empty(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(run_program(&dir.path("literal_conditions")), b"yes\n");
}

#[test]
fn typed_variables_functions_and_classes() {
    let dir = TestDir::new();
    let source = dir.path("types.bls");
    fs::write(
        &source,
        r#"def main()
  var number: i16 = 4i16
  number = forward(5i16)
  number = replace(number, 6i16)
  box: Box = Box.new(number)
  println(box.get())
  var dynamic: any = 'hello'
  dynamic = box
  println(dynamic.get())
  immutable: any = Box.new(7i16)
  println(immutable.get())
  var changing = 1
  if false
    changing = 'bad'
  end
  println(changing.$.str())
end

def identity(value: i16) -> i16
  value
end
def forward(value: any) -> i16
  identity(value)
end
def replace(var value: i16, next)
  value = next
  value
end
class Box
  var number: i16 = 1i16
  def init(value: i16)
    @number = value
  end
  def get() -> i16
    @number
  end
end
"#,
    )
    .unwrap();
    let output = compiler().arg(&source).output().unwrap();
    assert_success(&output);
    assert!(
        output.stderr.is_empty(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(run_program(&dir.path("types")), b"6\n6\n7\n1\n");
}

#[test]
fn class_instances_are_assignable_to_ancestor_mixins() {
    let dir = TestDir::new();
    let source = dir.path("mixin_types.bls");
    fs::write(
        &source,
        r#"def main()
  base: Base = Child.new()
  tag: Tag = Child.new()
  root: Root = Child.new()
  dynamic: any = Child.new()
  checked: Tag = dynamic
  println('ok')
end

mixin Root
end
mixin Tag
  include Root
end
class Base
  include Tag
end
class Child < Base
end
"#,
    )
    .unwrap();
    let output = compiler().arg(&source).output().unwrap();
    assert_success(&output);
    assert!(
        output.stderr.is_empty(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(run_program(&dir.path("mixin_types")), b"ok\n");

    fs::write(
        &source,
        "def main()\n  value: Tag = Other.new()\nend\n\nmixin Tag\nend\nclass Other\nend\n",
    )
    .unwrap();
    let output = compiler().arg("--emit-rust").arg(&source).output().unwrap();
    assert!(!output.status.success());
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("type mismatch: expected Tag, got Other")
    );
}

#[test]
fn typed_conflicts_are_reported_before_rustc() {
    let dir = TestDir::new();
    let source = dir.path("type_errors.bls");
    for program in [
        "def main()\n  x: i8 = 1i16\n  return\nend\n",
        "def main()\n  var x: i8 = 1\n  x = 'bad'\n  return\nend\n",
        "def main()\n  x = 1i16\n  f(x)\n  return\nend\n\ndef f(x: i8)\nend\n",
        "def main()\nend\n\ndef f() -> bool\n  'bad'\nend\n",
        "def main()\nend\n\ndef f() -> bool\n  return null\nend\n",
        "def main()\nend\n\ndef f() -> bool\n  if true\n    true\n  else\n    1\n  end\nend\n",
        "def main()\n  x: A = null\n  return\nend\n\nclass A\nend\n",
        "def main()\n  a = A.new()\n  a.x = 1\n  return\nend\n\nclass A\n var x: bool = false\nend\n",
        "def main()\n  A.new(1)\n  return\nend\n\nclass A\n def init(x: bool)\n end\nend\n",
        "def main()\n  a = A.new()\n  a.f(1)\n  return\nend\n\nclass A\n def f(x: bool)\n end\nend\n",
        "def main()\nend\n\ndef f(x: i8)\n y: i8 = x.$.str()\nend\n",
        "def main()\nend\n\ndef f(x) -> bool\n y: i8 = x\nend\n",
        "def main()\n  use_it(1i16)\n  return\nend\n\ndef use_it(x: i8)\nend\n",
        "def main()\n  value = get()\n  use_it(value)\n  return\nend\n\ndef get() -> i16\n 1\nend\ndef use_it(x: i8)\nend\n",
        "def main()\n  value = A.new()\n  use_it(value)\n  return\nend\n\nclass A\nend\nclass B\nend\ndef use_it(x: B)\nend\n",
        "def main()\nend\n\ndef f() -> Missing\n null\nend\n",
        "def main()\n  x: Unknown = 1\n  return\nend\n",
    ] {
        fs::write(&source, program).unwrap();
        let output = compiler().arg("--emit-rust").arg(&source).output().unwrap();
        assert!(!output.status.success(), "accepted {program}");
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            stderr.contains("type") || stderr.contains("expected"),
            "{program}: {stderr}"
        );
    }
}

#[test]
fn typed_literals_forward_references_and_diagnostic_locations() {
    let dir = TestDir::new();
    let source = dir.path("type_literals.bls");
    fs::write(
        &source,
        r#"def main()
  println(identity(1i16))
  println(alternate(2))
  a: i8 = 1i8
  b: i16 = 1i16
  c: i32 = 1i32
  d: i64 = 1i64
  e: u8 = 1u8
  f: u16 = 1u16
  g: u32 = 1u32
  h: u64 = 1u64
  i: f32 = 1f32
  j: f64 = 1f64
  k: bool = true
  l: string = ''
  m: null_type = null
  return
end

def identity(value: i16) -> i16
  value
end
def alternate value: i8 -> i8
  value
end
"#,
    )
    .unwrap();
    assert_success(&compiler().arg(&source).output().unwrap());
    assert_eq!(run_program(&dir.path("type_literals")), b"1\n2\n");

    fs::write(&source, "def main()\n\n  value: i8 = 1i16\nend\n").unwrap();
    let output = compiler().arg("--emit-rust").arg(&source).output().unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr)
        .contains(":3:3: type mismatch: expected i8, got i16"));
}

#[test]
fn numeric_collection_slots_use_compact_storage() {
    let dir = TestDir::new();
    let source = dir.path("storage.bls");
    let generated = dir.path("storage.rs");
    let executable = dir.path("storage_test");
    fs::write(&source, "def main()\nend\n").unwrap();
    let output = compiler().arg("--emit-rust").arg(&source).output().unwrap();
    assert_success(&output);
    let mut rust = String::from_utf8(output.stdout).unwrap();
    rust.push_str(
        r#"
#[test]
fn numeric_slots_are_unwrapped() {
    macro_rules! check {
        ($name:literal, $variant:ident, $value:expr) => {{
            let array = _bloodstone_new_collection(
                concat!("array<", $name, ">"),
                vec![BloodstoneValue::$variant($value)],
            );
            assert!(matches!(array, BloodstoneValue::Array(BloodstoneElements::$variant(_))));
            let map = _bloodstone_new_collection(
                concat!("map_mut<", $name, ", ", $name, ">"),
                vec![BloodstoneValue::$variant($value), BloodstoneValue::$variant($value)],
            );
            let BloodstoneValue::Map(map) = map else { panic!("expected map") };
            let map = map.borrow();
            assert!(matches!(&map.keys, BloodstoneElements::$variant(_)));
            assert!(matches!(&map.values, BloodstoneElements::$variant(_)));
        }};
    }
    check!("i8", I8, 1);
    check!("i16", I16, 1);
    check!("i32", I32, 1);
    check!("i64", I64, 1);
    check!("u8", U8, 1);
    check!("u16", U16, 1);
    check!("u32", U32, 1);
    check!("u64", U64, 1);
    check!("f32", F32, 1.0);
    check!("f64", F64, 1.0);
    assert!(matches!(
        BloodstoneElements::from(vec![BloodstoneValue::I8(1), BloodstoneValue::I8(2)]),
        BloodstoneElements::I8(_)
    ));
    assert!(matches!(
        BloodstoneElements::from(vec![BloodstoneValue::I8(1), BloodstoneValue::Bool(true)]),
        BloodstoneElements::Dynamic(_)
    ));
    assert!(matches!(
        _bloodstone_new_collection("array<i32>", vec![]),
        BloodstoneValue::Array(BloodstoneElements::I32(_))
    ));
    let map = _bloodstone_new_collection(
        "map_mut<string, i16>",
        vec![BloodstoneValue::String("x".into()), BloodstoneValue::I16(1)],
    );
    let BloodstoneValue::Map(map) = map else { panic!("expected map") };
    assert!(matches!(&map.borrow().keys, BloodstoneElements::Dynamic(_)));
    assert!(matches!(&map.borrow().values, BloodstoneElements::I16(_)));
    let nan_map = _bloodstone_new_collection(
        "map_mut<f64, i8>",
        vec![BloodstoneValue::F64(f64::NAN), BloodstoneValue::I8(1)],
    );
    assert!(matches!(
        _bloodstone_map_insert(nan_map.clone(), BloodstoneValue::F64(f64::NAN), BloodstoneValue::I8(2)),
        BloodstoneValue::I8(1)
    ));
    assert!(matches!(
        _bloodstone_map_remove(nan_map, BloodstoneValue::F64(f64::NAN)),
        BloodstoneValue::I8(2)
    ));
}
"#,
    );
    fs::write(&generated, rust).unwrap();
    assert_success(
        &Command::new("rustc")
            .arg("--test")
            .arg("--edition=2021")
            .arg(&generated)
            .arg("-o")
            .arg(&executable)
            .output()
            .unwrap(),
    );
    assert_success(&Command::new(executable).output().unwrap());
}

#[test]
fn compact_numeric_maps_preserve_mutation_and_conversions() {
    let dir = TestDir::new();
    let source = dir.path("compact_map.bls");
    fs::write(
        &source,
        r#"def main()
  numbers: map_mut<i16, f64> = {1i8 => 2f32}
  shared = numbers
  println(shared.insert(1i8, 3f32).$.repr())
  shared[2i8] = 4f32
  println(numbers[2i8].$.repr())
  println(numbers.remove(1i8).$.repr())
  println(numbers.length())
  println(numbers)
end
"#,
    )
    .unwrap();
    assert_success(&compiler().arg(&source).output().unwrap());
    assert_eq!(
        run_program(&dir.path("compact_map")),
        b"2.0f64\n4.0f64\n3.0f64\n1\n{2i16 => 4.0f64}\n"
    );
}

#[test]
fn runtime_collection_types_accept_type_values_and_constructor_forms() {
    let dir = TestDir::new();
    let source = dir.path("runtime_collections.bls");
    fs::write(
        &source,
        r#"class Animal
end
class Dog < Animal
end
mixin Companion
end
class Cat
  include Companion
end
class Kennel
  var items = null
  def init(element_type: type)
    @items = map_mut<i8, element_type>.new()
  end
  def add(value)
    items.insert(0i8, value)
  end
  def first()
    items[0i8]
  end
end
def select_type(value: type) -> type
  value
end
def array_of(element_type: type)
  array<select_type(element_type)>.new(values = [1i8, 2i8])
end
def main()
  numbers = array_of(i16)
  println(numbers[0].$.repr())
  println(numbers.length())
  nested = array<array<string>>.new(['a'], ['b'])
  println(nested[1][0])
  animals = array<Animal>.new(Dog.new())
  println(animals.length())
  companions = array<Companion>.new(Cat.new())
  println(companions.length())
  kennel = Kennel.new(Animal)
  kennel.add(Dog.new())
  println(kennel.first().$.str())
  pairs = map_mut<string, i16>.new('a', 1i8, 'b', 2i8)
  alias = pairs
  alias.insert('c', 3i8)
  println(pairs['c'].$.repr())
  from_map = map_fixed<string, i16>.new(pairs)
  println(from_map.length())
  from_pairs = map_fixed_mut<string, i16>.new(values = [['x', 4i8], ['y', 5i8]])
  println(from_pairs['y'].$.repr())
  empty = map_mut<string, any>.new()
  println(empty.length())
  duplicates = map_fixed<i16, string>.new(1i8, 'old', 1i16, 'new')
  println(duplicates.length())
  println(duplicates[1i16])
end
"#,
    )
    .unwrap();
    assert_success(&compiler().arg(&source).output().unwrap());
    assert_eq!(
        run_program(&dir.path("runtime_collections")),
        b"1i16\n2\nb\n1\n1\n#<Dog>\n3i16\n3\n5i16\n0\n1\nnew\n"
    );
}

#[test]
fn runtime_collection_types_check_dynamic_inputs() {
    let dir = TestDir::new();
    let source = dir.path("invalid_runtime_collection.bls");
    for (body, error) in [
        ("array<identity(1)>.new()", "expected type"),
        ("array<i8>.new(identity('bad'))", "expected i8"),
        ("array<Animal>.new(identity('bad'))", "expected Animal"),
        (
            "map_mut<string, i8>.new('a', identity('bad'))",
            "expected i8",
        ),
        ("map_mut<string, i8>.new('a')", "requires key-value pairs"),
        (
            "map_fixed<string, i8>.new(values = [['a']])",
            "two-element arrays",
        ),
        (
            "map_mut<identity(Animal), i8>.new()",
            "invalid map key type",
        ),
        (
            "m = map_mut<string, i8>.new()\n m.insert('a', identity('bad'))",
            "expected i8",
        ),
    ] {
        fs::write(
            &source,
            format!(
                "class Animal\nend\ndef identity(value)\n value\nend\ndef main()\n {body}\nend\n"
            ),
        )
        .unwrap();
        assert_success(&compiler().arg(&source).output().unwrap());
        let output = Command::new(dir.path("invalid_runtime_collection"))
            .output()
            .unwrap();
        assert!(!output.status.success(), "{body}: {output:?}");
        assert!(
            String::from_utf8_lossy(&output.stderr).contains(error),
            "{body}: {output:?}"
        );
    }
}

#[test]
fn runtime_type_expressions_are_evaluated_once_before_values() {
    let dir = TestDir::new();
    let source = dir.path("type_evaluation.bls");
    fs::write(
        &source,
        r#"def choose(value)
  println('type')
  value
end
def item(value)
  println('value')
  value
end
def Helper()
  'function'
end
def main()
  var selected = i16
  items = array<choose(selected)>.new(item(1i8))
  selected = string
  println(items[0].$.repr())
  helper = Helper
  println(helper())
end
"#,
    )
    .unwrap();
    assert_success(&compiler().arg(&source).output().unwrap());
    assert_eq!(
        run_program(&dir.path("type_evaluation")),
        b"type\nvalue\n1i16\nfunction\n"
    );
}

#[test]
fn type_values_preserve_implicit_member_precedence() {
    let dir = TestDir::new();
    let source = dir.path("type_member_precedence.bls");
    fs::write(
        &source,
        r#"mixin Names
  string = 'mixin'
  def report()
    println(string)
  end
end
class Example
  include Names
  Thing = 'member'
  def show()
    println(Thing)
    report()
  end
end
def main()
  Example.new().show()
end
"#,
    )
    .unwrap();
    assert_success(&compiler().arg(&source).output().unwrap());
    assert_eq!(
        run_program(&dir.path("type_member_precedence")),
        b"member\nmixin\n"
    );
}

#[test]
fn null_type_accepts_only_null() {
    let dir = TestDir::new();
    let source = dir.path("null_type.bls");
    fs::write(
        &source,
        "def identity(value)\n value\nend\ndef main()\n value: null_type = identity(null)\n entries: map_fixed<null_type, string> = {null => 'ok'}\n println(entries[value])\nend\n",
    )
    .unwrap();
    assert_success(&compiler().arg(&source).output().unwrap());
    assert_eq!(run_program(&dir.path("null_type")), b"ok\n");

    fs::write(
        &source,
        "def identity(value)\n value\nend\ndef main()\n value: null_type = identity(1)\nend\n",
    )
    .unwrap();
    assert_success(&compiler().arg(&source).output().unwrap());
    let output = Command::new(dir.path("null_type")).output().unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("expected null_type, got i8"));

    fs::write(&source, "def main()\n value: null = null\nend\n").unwrap();
    let output = compiler().arg("--emit-rust").arg(&source).output().unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("unknown type 'null'"));
}

#[test]
fn any_to_typed_boundaries_are_checked_at_runtime() {
    let dir = TestDir::new();
    let source = dir.path("dynamic_types.bls");
    for (program, expected) in [
        (
            "def main()\n  call('bad')\n  return\nend\n\ndef f(x: i8)\n x\nend\ndef call(x)\n f(x)\nend\n",
            "expected i8",
        ),
        ("def main()\n  f('bad')\n  return\nend\n\ndef f(x)\n y: i8 = x\nend\n", "expected i8"),
        ("def main()\n  f('bad')\n  return\nend\n\ndef f(x) -> i8\n x\nend\n", "expected i8"),
        (
            "def main()\n  f(A.new(), 'bad')\n  return\nend\n\nclass A\n var x: i8 = 1\nend\ndef f(a, x)\n a.x = x\nend\n",
            "expected i8",
        ),
        (
            "def main()\n  f(1, 'bad')\n  return\nend\n\ndef f(var x: i8, y)\n x = y\nend\n",
            "expected i8",
        ),
        (
            "def main()\n  call(128i16)\n  return\nend\n\ndef f(x: i8)\n x\nend\ndef call(x)\n f(x)\nend\n",
            "expected i8, got i16",
        ),
        (
            "def main()\n  f(B.new())\n  return\nend\n\nclass A\nend\nclass B\nend\ndef f(x)\n y: A = x\nend\n",
            "expected A",
        ),
        (
            "def main()\n  f(Other.new())\n  return\nend\n\nmixin Tag\nend\nclass Other\nend\ndef f(x)\n y: Tag = x\nend\n",
            "expected Tag",
        ),
    ] {
        fs::write(&source, program).unwrap();
        let output = compiler().arg(&source).output().unwrap();
        assert_success(&output);
        let output = Command::new(dir.path("dynamic_types")).output().unwrap();
        assert!(!output.status.success(), "accepted {program}");
        assert!(String::from_utf8_lossy(&output.stderr).contains(expected));
    }
}

#[test]
fn numeric_coercions_apply_at_typed_boundaries() {
    let dir = TestDir::new();
    let source = dir.path("numeric_coercions.bls");
    fs::write(
        &source,
        r#"def main()
  var number: i16 = 1i8
  number = 255u8
  println(number)
  println(widen(255u8))
  println(narrow(127i64))
  println(narrow(-128i64))
  println(as_float(narrow(127i64)))
  println(update(0u8, 255i64))
  box = Box.new()
  println(box.number)
  box.set(3i8)
  println(box.get())
  assign(box, 4i16)
  println(box.number)
  println(convert(123i32))
  println(convert(1.5f32))
end

class Box
  var number: f32 = 2i8
  def set(value: i16)
    @number = value
  end
  def get() -> f64
    @number
  end
end
def widen(value: u8) -> i16
  return value
end
def narrow(value) -> i8
  value
end
def update(var value: u8, next) -> u8
  value = next
end
def assign(box, value)
  box.number = value
end
def as_float(value: f32) -> f32
  value
end
def convert(value) -> f64
  value
end
"#,
    )
    .unwrap();
    let output = compiler().arg(&source).output().unwrap();
    assert_success(&output);
    assert!(
        output.stderr.is_empty(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        run_program(&dir.path("numeric_coercions")),
        b"255\n255\n127\n-128\n127.0\n255\n2.0\n3.0\n4.0\n123.0\n1.5\n"
    );
}

#[test]
fn numeric_coercions_reject_unsafe_static_types() {
    let dir = TestDir::new();
    let source = dir.path("static_numeric_errors.bls");
    for program in [
        "def main()\n  x: i8 = 1i16\n  return\nend\n",
        "def main()\n  x: u8 = 1i8\n  return\nend\n",
        "def main()\n  x: i8 = 1u8\n  return\nend\n",
        "def main()\n  x: f32 = 1i32\n  return\nend\n",
        "def main()\n  x: f32 = 1u32\n  return\nend\n",
        "def main()\n  x: f64 = 1i64\n  return\nend\n",
        "def main()\n  x: f64 = 1u64\n  return\nend\n",
        "def main()\n  x: f32 = 1f64\n  return\nend\n",
        "def main()\n  x: i64 = 1f32\n  return\nend\n",
        "def main()\nend\n\nclass A\n x: f32 = 1i32\nend\n",
    ] {
        fs::write(&source, program).unwrap();
        let output = compiler().arg("--emit-rust").arg(&source).output().unwrap();
        assert!(!output.status.success(), "accepted {program}");
        assert!(String::from_utf8_lossy(&output.stderr).contains("type mismatch"));
    }
}

#[test]
fn numeric_coercions_from_any_reject_range_and_precision_loss() {
    let dir = TestDir::new();
    let source = dir.path("dynamic_numeric_errors.bls");
    for (target, value, actual) in [
        ("i8", "128i16", "i16"),
        ("i8", "-129i16", "i16"),
        ("u8", "-1i8", "i8"),
        ("u8", "256u16", "u16"),
        ("i64", "18446744073709551615u64", "u64"),
        ("f32", "1i32", "i32"),
        ("f64", "1u64", "u64"),
        ("f32", "1f64", "f64"),
        ("i32", "1f32", "f32"),
    ] {
        let program = format!("def main()\n  convert({value})\n  return\nend\n\ndef convert(value) -> {target}\n value\nend\n");
        fs::write(&source, &program).unwrap();
        assert_success(&compiler().arg(&source).output().unwrap());
        let output = Command::new(dir.path("dynamic_numeric_errors"))
            .output()
            .unwrap();
        assert!(!output.status.success(), "accepted {program}");
        assert!(String::from_utf8_lossy(&output.stderr)
            .contains(&format!("expected {target}, got {actual}")));
    }
}

#[test]
fn arithmetic_precedence_grouping_and_result_types() {
    let dir = TestDir::new();
    let source = dir.path("arithmetic.bls");
    fs::write(
        &source,
        r#"def main()
  println(2 + 3 * 4)
  println((2 + 3) * 4)
  println((
    1
    + 2
  ) * 3)
  println(20 - 6 - 3)
  println(2 ** 3 ** 2)
  println(-2 ** 2)
  println((-2) ** 2)
  println(2 ** -2)
  println(--3)
  println(+3)
  println(7 / 2)
  println(3f32 / 2i8)
  println(3i8 / 2f64)
  println(3f32 * 2f32)
  println(3f64 - 2f32)
  println(-7 // 3)
  println(7 // -3)
  println(-7 // -3)
  println(-7 % 3)
  println(7 % -3)
  println(-7 % -3)
  println((1 + 2).$.str())
  println(get_left() + get_right())
  println(signed())
  println(unsigned())
  println(mixed())
  println(f32_result())
  println(f64_result())
  println(power_result())
  println(quotient_result())
  println(add(1u8, 2i16))
  println(add(2f32, 3i64))
  println(127i8 + 1i16)
  println(4294967295u32 + 1u64)
  println(-128i8 % -1i8)
end

def get_left()
  println('left')
  2
end
def get_right()
  println('right')
  3
end
def signed() -> i16
  1i8 + 2i16
end
def unsigned() -> u32
  1u8 + 2u32
end
def mixed() -> i16
  2u8 + 1i16
end
def f32_result() -> f32
  1i64 + 2f32
end
def f64_result() -> f64
  1f32 + 2f64
end
def power_result() -> f64
  2i8 ** 3i8
end
def quotient_result() -> f64
  3i8 / 2i8
end
def add(a, b)
  a + b
end
"#,
    )
    .unwrap();
    let output = compiler().arg(&source).output().unwrap();
    assert_success(&output);
    assert!(
        output.stderr.is_empty(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        run_program(&dir.path("arithmetic")),
        b"14\n20\n9\n11\n512.0\n-4.0\n4.0\n0.25\n3\n3\n3.5\n1.5\n1.5\n6.0\n1.0\n-3\n-3\n2\n2\n-2\n-1\n3\nleft\nright\n5\n3\n3\n3\n3.0\n3.0\n8.0\n1.5\n3\n5.0\n128\n4294967296\n0\n"
    );
}

#[test]
fn numeric_inequalities_support_precedence_types_and_nan() {
    let dir = TestDir::new();
    let source = dir.path("numeric_comparisons.bls");
    fs::write(
        &source,
        r#"def main()
  println(1 < 2)
  println(2 < 2)
  println(2 <= 2)
  println(3 <= 2)
  println(3 > 2)
  println(2 > 2)
  println(2 >= 2)
  println(1 >= 2)
  println(1 != 2)
  println(2 != 2)
  println(1 + 2 * 3 > 6)
  println(-128i8 < 127i16)
  println(255u8 <= 255i16)
  println(18446744073709551615u64 > 9223372036854775808u64)
  println(1.5f32 < 2i64)
  println(2f32 >= 2f64)
  println(16777217i32 > 16777216f32)
  println(-0.0 >= 0.0)
  var infinity = 1e308 * 1e308
  var nan = infinity - infinity
  println(infinity > 1e308)
  println(nan < 0)
  println(nan <= 0)
  println(nan > 0)
  println(nan >= 0)
  println(nan != nan)
  println(compare(2, 1))
  println(left() < right())
  if 3 >= 2
    println('yes')
  end
  value: bool = compare(1, 2)
  println(value)
  values: array<array<i8>> = array<array<i8>>.new()
  println(values.length())
  values2 = array<element_type(1 > 0)>.new()
  println(values2.length())
end
def compare(a, b) -> bool
  a > b
end
def left()
  println('left')
  1
end
def right()
  println('right')
  2
end
def element_type(condition) -> type
  i8
end
"#,
    )
    .unwrap();
    assert_success(&compiler().arg(&source).output().unwrap());
    assert_eq!(
        run_program(&dir.path("numeric_comparisons")),
        b"true\nfalse\ntrue\nfalse\ntrue\nfalse\ntrue\nfalse\ntrue\nfalse\ntrue\ntrue\ntrue\ntrue\ntrue\ntrue\nfalse\ntrue\ntrue\nfalse\nfalse\nfalse\nfalse\ntrue\ntrue\nleft\nright\ntrue\nyes\nfalse\n0\n0\n"
    );
}

#[test]
fn numeric_inequalities_reject_invalid_operands() {
    let dir = TestDir::new();
    let source = dir.path("invalid_comparisons.bls");
    for expression in [
        "'a' < 'b'",
        "true != false",
        "1i8 < 1u8",
        "1i64 >= 1u64",
        "1 < 2 < 3",
        "1 < false",
    ] {
        fs::write(
            &source,
            format!("def compare(a)\n a < 1\nend\ndef main()\n println({expression})\nend\n"),
        )
        .unwrap();
        let output = compiler().arg("--emit-rust").arg(&source).output().unwrap();
        assert!(!output.status.success(), "accepted {expression}");
    }
    for (expression, error) in [
        ("compare('bad', 1)", "numeric"),
        ("compare(1u8, 1i8)", "signed operand"),
    ] {
        fs::write(
            &source,
            format!("def compare(a, b)\n a < b\nend\ndef main()\n println({expression})\nend\n"),
        )
        .unwrap();
        assert_success(&compiler().arg(&source).output().unwrap());
        let output = Command::new(dir.path("invalid_comparisons"))
            .output()
            .unwrap();
        assert!(!output.status.success(), "accepted {expression}");
        assert!(
            String::from_utf8_lossy(&output.stderr).contains(error),
            "{expression}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
}

#[test]
fn float_nan_constants_support_type_values_and_shadowing() {
    let dir = TestDir::new();
    let source = dir.path("float_nan.bls");
    fs::write(
        &source,
        r#"def main()
  small: f32 = f32.NAN
  large: f64 = f64.NAN
  println(small.$.repr())
  println(large.$.repr())
  println(small != small)
  println(large < 0)
  println((small + 1f32).$.repr())
  println(read_nan(f32).$.repr())
  println(read_nan(f64).$.repr())
  println(read_in_method().$.repr())
  f32 = f64
  println(f32.NAN.$.repr())
  println($b.f32.NAN.$.repr())
end
def read_nan(kind: type)
  kind.NAN
end
def read_in_method() -> f32
  Holder.new().read()
end
class Holder
  def read() -> f32
    result = f32.NAN
    result
  end
end
"#,
    )
    .unwrap();
    assert_success(&compiler().arg(&source).output().unwrap());
    assert_eq!(
        run_program(&dir.path("float_nan")),
        b"NaNf32\nNaNf64\ntrue\nfalse\nNaNf32\nNaNf32\nNaNf64\nNaNf32\nNaNf64\nNaNf32\n"
    );
}

#[test]
fn float_nan_constants_reject_invalid_types_and_assignment() {
    let dir = TestDir::new();
    let source = dir.path("invalid_float_nan.bls");
    fs::write(&source, "def main()\n  value: f32 = f64.NAN\nend\n").unwrap();
    let output = compiler().arg("--emit-rust").arg(&source).output().unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("type mismatch"));

    for expression in ["println(i32.NAN)", "f32.NAN = 1f32"] {
        fs::write(
            &source,
            format!("def main()\n  {expression}\n  return\nend\n"),
        )
        .unwrap();
        assert_success(&compiler().arg(&source).output().unwrap());
        let output = Command::new(dir.path("invalid_float_nan"))
            .output()
            .unwrap();
        assert!(!output.status.success(), "{expression}");
        assert!(String::from_utf8_lossy(&output.stderr).contains("NAN"));
    }
}

#[test]
fn arithmetic_rejects_invalid_known_types() {
    let dir = TestDir::new();
    let source = dir.path("arithmetic_static_errors.bls");
    for program in [
        "def main()\n  println('a' + 'b')\nend\n",
        "def main()\n  println(true * 2)\nend\n",
        "def main()\n  println(-false)\nend\n",
        "def main()\n  println(1.0 // 2)\nend\n",
        "def main()\n  println(1 % 2.0)\nend\n",
        "def main()\n  println(1i8 + 1u8)\nend\n",
        "def main()\n  println(1u16 - 1i8)\nend\n",
        "def main()\n  println(1i64 * 1u64)\nend\n",
        "def main()\n  println(1i8 / 1u8)\nend\n",
        "def main()\n  println(1i8 ** 1u8)\nend\n",
        "def main()\nend\n\ndef f(x)\n x + 'bad'\nend\n",
        "def main()\nend\n\ndef f(x)\n x % 1f32\nend\n",
        "def main()\n  value: i8 = 1i8 + 1i16\n  return\nend\n",
        "def main()\n  value: f32 = 1i8 ** 2i8\n  return\nend\n",
    ] {
        fs::write(&source, program).unwrap();
        let output = compiler().arg("--emit-rust").arg(&source).output().unwrap();
        assert!(!output.status.success(), "accepted {program}");
    }
}

#[test]
fn arithmetic_checks_dynamic_types_overflow_and_zero_divisors() {
    let dir = TestDir::new();
    let source = dir.path("arithmetic_runtime_errors.bls");
    for (expression, error) in [
        ("f('bad', 1)", "numeric"),
        ("f(1u8, 1i8)", "signed operand"),
        ("floor(1f32, 1)", "integers"),
        ("f(127i8, 1i8)", "overflow"),
        ("f(255u8, 1u8)", "overflow"),
        (
            "product(18446744073709551615u64, 18446744073709551615u64)",
            "overflow",
        ),
        ("floor(-9223372036854775808i64, -1i64)", "overflow"),
        ("neg(-128i8)", "overflow"),
        ("quotient(1, 0)", "division by zero"),
        ("quotient(1f32, 0f32)", "division by zero"),
        ("floor(1, 0)", "division by zero"),
        ("modulo(1, 0)", "division by zero"),
        ("power(0, -1)", "division by zero"),
        ("power(-1, 0.5)", "exponentiation"),
    ] {
        let program = format!(
            "def main()\n  {expression}\n  return\nend\n\ndef f(a,b)\n a+b\nend\ndef neg(a)\n -a\nend\ndef product(a,b)\n a*b\nend\ndef quotient(a,b)\n a/b\nend\ndef floor(a,b)\n a//b\nend\ndef modulo(a,b)\n a%b\nend\ndef power(a,b)\n a**b\nend\n"
        );
        fs::write(&source, program).unwrap();
        assert_success(&compiler().arg(&source).output().unwrap());
        let output = Command::new(dir.path("arithmetic_runtime_errors"))
            .output()
            .unwrap();
        assert!(!output.status.success(), "accepted {expression}");
        assert!(
            String::from_utf8_lossy(&output.stderr).contains(error),
            "{expression}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
}

#[test]
fn explicit_numeric_casts_convert_and_compose() {
    let dir = TestDir::new();
    let source = dir.path("numeric_casts.bls");
    fs::write(
        &source,
        r#"def main()
  i8 = 8
  println((i8) + 1)
  println(127i16 as i8)
  println(-128.9 as i8)
  println(255.9 as u8)
  println(-0.9 as u8)
  println(1.5 as f32)
  println(16777217i32 as f32)
  println(9007199254740993u64 as f64)
  println(-9223372036854775808.0 as i64)
  println(9223372036854774784.0 as i64)
  println(18446744073709549568.0 as u64)
  println(3.4028234663852886e38 as f32)
  println(1.5 + 2.6 as i8)
  println((1.5 + 2.6) as i8)
  println(2 ** 3 as i8)
  println(2 ** (3 as i8))
  println((3.75 as i8 as f64).$.str())
  println(convert(12.9))
  println(effect() as i16)
  a: i8 = 1u64 as i8
  b: i16 = 1u64 as i16
  c: i32 = 1u64 as i32
  d: i64 = 1u64 as i64
  e: u8 = 1i64 as u8
  f: u16 = 1i64 as u16
  g: u32 = 1i64 as u32
  h: u64 = 1i64 as u64
  i: f32 = 1i64 as f32
  j: f64 = 1i64 as f64
  consume(a, b, c, d, e, f, g, h, i, j)
  println(1e308 * 1e308 as f64)
  println(((1e308 * 1e308) as f32).$.str())
  var infinity = 1e308 * 1e308
  println((infinity - infinity) as f32)
end

def convert(value) -> i8
  value as i8
end
def effect()
  println('once')
  12.9
end
def consume(a, b, c, d, e, f, g, h, i, j)
  null
end
"#,
    )
    .unwrap();
    let output = compiler().arg(&source).output().unwrap();
    assert_success(&output);
    assert!(
        output.stderr.is_empty(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        run_program(&dir.path("numeric_casts")),
        b"9\n127\n-128\n255\n0\n1.5\n16777216.0\n9007199254740992.0\n-9223372036854775808\n9223372036854774784\n18446744073709549568\n3.4028235e38\n3.5\n4\n8\n8.0\n3.0\n12\nonce\n12\ninf\ninf\nNaN\n"
    );
}

#[test]
fn explicit_numeric_casts_reject_invalid_types() {
    let dir = TestDir::new();
    let source = dir.path("numeric_cast_type_errors.bls");
    for program in [
        "def main()\n  println('hello' as i8)\nend\n",
        "def main()\n  println(true as i8)\nend\n",
        "def main()\n  println(null as i8)\nend\n",
        "def main()\n  println(1 as string)\nend\n",
        "def main()\n  println(1 as any)\nend\n",
        "def main()\n  println(1 as Missing)\nend\n",
        "def main()\n  println(A.new() as i8)\nend\n\nclass A\nend\n",
        "def main()\n  println(1 as)\nend\n",
    ] {
        fs::write(&source, program).unwrap();
        let output = compiler().arg("--emit-rust").arg(&source).output().unwrap();
        assert!(!output.status.success(), "accepted {program}");
    }
}

#[test]
fn explicit_numeric_casts_check_runtime_ranges() {
    let dir = TestDir::new();
    let source = dir.path("numeric_cast_range_errors.bls");
    for (expression, error) in [
        ("128i16 as i8", "out of range"),
        ("-1i8 as u8", "out of range"),
        ("18446744073709551615u64 as i64", "out of range"),
        ("256.0 as u8", "out of range"),
        ("-129.0 as i8", "out of range"),
        ("9223372036854775808.0 as i64", "out of range"),
        ("18446744073709551616.0 as u64", "out of range"),
        ("1e300 as i64", "out of range"),
        ("3.402823466385289e38 as f32", "out of range"),
        ("-3.402823466385289e38 as f32", "out of range"),
        ("(1e308 * 1e308) as i64", "out of range"),
        ("((1e308 * 1e308) - (1e308 * 1e308)) as i64", "out of range"),
        ("convert('bad')", "expected numeric"),
    ] {
        let program = format!(
            "def main()\n  {expression}\n  return\nend\n\ndef convert(value)\n value as i8\nend\n"
        );
        fs::write(&source, program).unwrap();
        assert_success(&compiler().arg(&source).output().unwrap());
        let output = Command::new(dir.path("numeric_cast_range_errors"))
            .output()
            .unwrap();
        assert!(!output.status.success(), "accepted {expression}");
        assert!(
            String::from_utf8_lossy(&output.stderr).contains(error),
            "{expression}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
}

#[test]
fn null_is_a_literal_and_nil_is_an_identifier() {
    let dir = TestDir::new();
    let source = dir.path("null.bls");
    fs::write(
        &source,
        "def main()\n  nil = 'ordinary identifier'\n  println(nil)\n  println(null)\nend\n",
    )
    .unwrap();
    let output = compiler().arg(&source).output().unwrap();
    assert_success(&output);
    assert_eq!(run_program(&dir.path("null")), b"ordinary identifier\n\n");
}

#[test]
fn compiles_and_runs_bool_literals() {
    let dir = TestDir::new();
    let source = dir.path("booleans.bls");
    fs::write(
        &source,
        r#"def main()
  println(true)
  println(false)
  println(true.$.str())
  println(false.$.str())
  var enabled = true
  enabled = false
  println(enabled)
  println('values: '.concat(true, ',', false))
  println(Switch.new().enabled)
end

class Switch
  var enabled = true
end
"#,
    )
    .unwrap();
    let generated = compiler().arg("--emit-rust").arg(&source).output().unwrap();
    assert_success(&generated);
    let generated = String::from_utf8(generated.stdout).unwrap();
    assert!(generated.contains("println!(\"{}\", true);"));
    assert!(generated.contains("println!(\"{}\", false);"));

    let output = compiler().arg(&source).output().unwrap();
    assert_success(&output);
    assert_eq!(
        run_program(&dir.path("booleans")),
        b"true\nfalse\ntrue\nfalse\nfalse\nvalues: true,false\ntrue\n"
    );
}

#[test]
fn compiles_and_runs_floats_and_grouped_method_calls() {
    let dir = TestDir::new();
    let source = dir.path("floats.bls");
    fs::write(
        &source,
        r#"def main()
  println(1.)
  println(-0.0)
  println(12.5)
  println(1e3)
  println(1E-2)
  println(1e20)
  println(1f32)
  println(1__2.3__4_)
  println(1.2e__3_f64)
  println(16_777_217f32)
  println(16_777_217f64)
  println(1e-9999)
  println(1e-9999f32)
  println(-1e-9999)
  println((1).$.str())
  println(1i8.$.str())
  println(1.0.$.str())
  println(1f32.$.str())
  println(1..$.str())
  var value = 1.0
  saved = value
  value = -3.25f32
  println(value.$.str())
  println('values: '.concat(saved, ',', value, ',', 2))
  value = 'changed'
  println(saved)
  value = 7
  println(value.$.str())
  value = 2.5
  println(value.$.str())
  var unused = 3.4028235e38f32
  unused = 1.7976931348623157e308
  return
end
"#,
    )
    .unwrap();
    let generated = compiler().arg("--emit-rust").arg(&source).output().unwrap();
    assert_success(&generated);
    let generated = String::from_utf8(generated.stdout).unwrap();
    for expected in ["1.0f64", "-0.0f64", "1f32", "1e3f64", "16777217f32"] {
        assert!(
            generated.contains(expected),
            "missing {expected} in {generated}"
        );
    }
    let output = compiler().arg(&source).output().unwrap();
    assert_success(&output);
    assert!(
        output.stderr.is_empty(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        run_program(&dir.path("floats")),
        b"1.0\n-0.0\n12.5\n1000.0\n0.01\n1e20\n1.0\n12.34\n1200.0\n\
          16777216.0\n16777217.0\n0.0\n0.0\n-0.0\n1\n1\n1.0\n1.0\n1.0\n\
          -3.25\nvalues: 1.0,-3.25,2\n1.0\n7\n2.5\n"
    );
}

#[test]
fn rejects_invalid_floats_before_rustc() {
    let dir = TestDir::new();
    let source = dir.path("invalid_float.bls");
    for (program, expected) in [
        ("def main()\n  println(1.$.str())\nend\n", "use parentheses"),
        (
            "def main()\n  println(1e+_)\nend\n",
            "expected digits in floating-point exponent",
        ),
        (
            "def main()\n  println(1e9999)\nend\n",
            "outside the range of f64",
        ),
        (
            "def main()\n  println(1e39f32)\nend\n",
            "outside the range of f32",
        ),
        (
            "def main()\n  println(1.0f16)\nend\n",
            "unsupported floating-point suffix",
        ),
    ] {
        fs::write(&source, program).unwrap();
        let output = compiler().arg(&source).output().unwrap();
        assert!(!output.status.success(), "{program}");
        let stderr = String::from_utf8(output.stderr).unwrap();
        assert!(stderr.contains("invalid_float.bls:2:"), "{stderr}");
        assert!(stderr.contains(expected), "{stderr}");
        assert!(!dir.path("invalid_float").exists());
    }
}

#[test]
fn compiles_and_runs_string_and_integer_methods() {
    let dir = TestDir::new();
    let source = dir.path("methods.bls");
    fs::write(
        &source,
        r#"def main()
          var original = 'hello'
  alias = original
  var result = original.concat(', ', '世界', ' ', 42, -5, '!')
  println(result)
  println(original)
  println(alias)
  println('empty'.concat())
  println(''.concat('', 0, ''))
  println('x'.concat('y'.concat('z', 1), (-2).$.str(),))
  println('x'.concat(
      "\n", # control characters and a UTF-8 argument
      '😀', "\0", 9_223_372_036_854_775_807
  ))
  println('chain'.concat().concat(7))
  println((123).$.str().concat('!', 0))
  println((-9_223_372_036_854_775_808).$.str())
  original = original.concat(original)
  println(original)
  println(alias)
  saved = result
  result = 99
  println(saved.concat(result))
  'discarded'.concat(' value')
  return
end
"#,
    )
    .unwrap();
    let output = compiler().arg(&source).output().unwrap();
    assert_success(&output);
    assert!(
        output.stderr.is_empty(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        run_program(&dir.path("methods")),
        "hello, 世界 42-5!\nhello\nhello\nempty\n0\nxyz1-2\n\
         x\n😀\09223372036854775807\nchain7\n123!0\n\
         -9223372036854775808\nhellohello\nhello\nhello, 世界 42-5!99\n"
            .as_bytes()
    );
}

#[test]
fn string_fmt_formats_values_and_maps() {
    let dir = TestDir::new();
    let source = dir.path("string_fmt.bls");
    fs::write(
        &source,
        r#"class Item
  def $.str()
    'item'
  end
end
def identity(value)
  value
end
def main()
  fixed: map_fixed<string, i16> = {'count' => 3i8}
  mutable: map_mut<string, any> = {'name' => 'Ada', 'unused' => 99}
  fixed_mut: map_fixed_mut<string, string> = {'name' => 'Lin'}
  println('Hello, {}! {count}'.fmt('Ada', kwargs = fixed))
  println('{{{0}}} {0} {1}'.fmt('世界', Item.new(), 'unused'))
  println('{name} {} {name}'.fmt(4, kwargs = mutable))
  println('{name}'.fmt(kwargs = fixed_mut))
  println('{name} {x}'.fmt(kwargs = {'name' => 'Ada', 'x' => 2}))
  println('plain {{}}'.fmt(123, kwargs = {}))
  value: string = '{}'.fmt(true)
  println(value.concat('!'))
  formatter = '{}'.fmt
  println(formatter(2.0))
  dynamic = identity('{0}')
  println(dynamic.fmt(null))
end
"#,
    )
    .unwrap();
    assert_success(&compiler().arg(&source).output().unwrap());
    assert_eq!(
        run_program(&dir.path("string_fmt")),
        "Hello, Ada! 3\n{世界} 世界 item\nAda 4 Ada\nLin\nAda 2\n\
         plain {}\ntrue!\n2.0\n\n"
            .as_bytes()
    );
}

#[test]
fn string_fmt_rejects_invalid_templates_and_kwargs() {
    let dir = TestDir::new();
    let source = dir.path("invalid_fmt.bls");
    for (expression, expected) in [
        ("'{}'.fmt()", "missing positional argument 0"),
        ("'{2}'.fmt('x')", "missing positional argument 2"),
        ("'{name}'.fmt()", "missing named argument 'name'"),
        ("'{} {0}'.fmt(1)", "cannot mix automatic and explicit"),
        ("'{0} {}'.fmt(1)", "cannot mix automatic and explicit"),
        ("'{'.fmt()", "malformed replacement field"),
        ("'}'.fmt()", "unmatched closing brace"),
        ("'{a{b}}'.fmt()", "malformed replacement field"),
        ("'{name!r}'.fmt()", "invalid replacement field"),
        ("'{0:04}'.fmt(1)", "invalid replacement field"),
        ("'{name.x}'.fmt()", "invalid replacement field"),
        ("'{0[1]}'.fmt(1)", "invalid replacement field"),
        (
            "'{999999999999999999999999999999}'.fmt()",
            "positional index is too large",
        ),
        ("'ok'.fmt(kwargs = 1)", "kwargs must be a map"),
        (
            "'ok'.fmt(kwargs = {'name' => 1, 2 => 3})",
            "kwargs keys must be strings",
        ),
        ("'ok'.fmt(other = 1)", "unexpected keyword argument 'other'"),
    ] {
        fs::write(
            &source,
            format!("def main()\n  {expression}\n  return\nend\n"),
        )
        .unwrap();
        assert_success(&compiler().arg(&source).output().unwrap());
        let output = Command::new(dir.path("invalid_fmt")).output().unwrap();
        assert!(!output.status.success(), "{expression}");
        assert!(
            String::from_utf8_lossy(&output.stderr).contains(expected),
            "{expression}: {output:?}"
        );
    }
}

#[test]
fn prints_special_string_and_roundtrippable_representations() {
    let dir = TestDir::new();
    let source = dir.path("representations.bls");
    fs::write(
        &source,
        r#"class Example
  def $.str()
    'friendly'
  end
  def $.repr()
    'Example.new()'
  end
end

class Parent
  def str()
    'ordinary'
  end
  def $.str()
    'special'
  end
end

class Child < Parent
  def str()
    'child ordinary'
  end
end

def main()
  println('hello'.$.str())
  println('hello'.$.repr())
  println((42i16).$.repr())
  println((2.5f32).$.repr())
  println(null.$.repr())
  println('a"\\b#{x}'.$.repr())
  value = Example.new()
  println(value.$.str())
  println(value.$.repr())
  println(value)
  inherited = Child.new()
  println(inherited.str())
  println(inherited.$.str())
  println(inherited)
end
"#,
    )
    .unwrap();
    let output = compiler().arg(&source).output().unwrap();
    assert_success(&output);
    let printed = String::from_utf8(run_program(&dir.path("representations"))).unwrap();
    assert_eq!(
        printed,
        r#"hello
"hello"
42i16
2.5f32
null
"a\"\\b\#{x}"
friendly
Example.new()
friendly
child ordinary
special
special
"#
    );
    let roundtrip_statements: Vec<_> = printed
        .lines()
        .skip(1)
        .take(5)
        .map(|literal| format!("println({literal})"))
        .collect();
    let roundtrip_source = format!("def main()\n{}\nend\n", roundtrip_statements.join("\n"));
    let roundtrip = dir.path("roundtrip.bls");
    fs::write(&roundtrip, roundtrip_source).unwrap();
    let output = compiler().arg(&roundtrip).output().unwrap();
    assert_success(&output);
    assert_eq!(
        run_program(&dir.path("roundtrip")),
        b"hello\n42\n2.5\n\na\"\\b#{x}\n"
    );
}

#[test]
fn reports_invalid_method_calls_before_rustc() {
    let dir = TestDir::new();
    let source = dir.path("methods.bls");
    for (program, expected) in [
        (
            "def main()\n  println((1).concat('x'))\nend\n",
            "undefined method 'concat' for integer",
        ),
        (
            "def main()\n  println('x'.missing())\nend\n",
            "undefined method 'missing' for string",
        ),
        (
            "def main()\n  println((1).$.str(1))\nend\n",
            "method '$.str' takes no arguments",
        ),
        (
            "class A\n  def $.str(value)\n    value\n  end\nend\ndef main()\nend\n",
            "special method '$.str' takes no arguments",
        ),
        (
            "def main()\n  println('x'.concat(unknown))\nend\n",
            "undefined variable 'unknown'",
        ),
    ] {
        fs::write(&source, program).unwrap();
        let output = compiler().arg(&source).output().unwrap();
        assert!(!output.status.success(), "{program}");
        let stderr = String::from_utf8(output.stderr).unwrap();
        assert!(stderr.contains("methods.bls:2:"), "{stderr}");
        assert!(stderr.contains(expected), "{stderr}");
        assert!(!dir.path("methods").exists());
    }
}

#[test]
fn rejects_invalid_numbers_and_undefined_variables_before_rustc() {
    let dir = TestDir::new();
    let source = dir.path("invalid.bls");
    for (program, expected) in [
        (
            "def main()\n  println(1__2)\nend\n",
            "underscores must appear singly",
        ),
        (
            "def main()\n  println(9223372036854775808)\nend\n",
            "64-bit signed range",
        ),
        (
            "def main()\n  println(-9223372036854775809)\nend\n",
            "64-bit signed range",
        ),
        (
            "def main()\n  println(18446744073709551616u)\nend\n",
            "64-bit unsigned range",
        ),
        ("def main()\n  println(128i8)\nend\n", "range of i8"),
        ("def main()\n  println(-0u)\nend\n", "cannot be negative"),
        (
            "def main()\n  println(1i128)\nend\n",
            "unsupported integer suffix",
        ),
        (
            "def main()\n  x = missing\n  return\nend\n",
            "undefined variable 'missing'",
        ),
    ] {
        fs::write(&source, program).unwrap();
        let output = compiler().arg(&source).output().unwrap();
        assert!(!output.status.success(), "{program}");
        let stderr = String::from_utf8(output.stderr).unwrap();
        assert!(stderr.contains("invalid.bls:2:"), "{stderr}");
        assert!(stderr.contains(expected), "{stderr}");
        assert!(!dir.path("invalid").exists());
    }
}

#[test]
fn emits_rust_and_accepts_explicit_output() {
    let dir = TestDir::new();
    let source = dir.path("example.bls");
    let executable = dir.path("custom-name");
    fs::write(&source, include_str!("../examples/hello.bls")).unwrap();

    let generated = compiler().arg("--emit-rust").arg(&source).output().unwrap();
    assert_success(&generated);
    let generated = String::from_utf8(generated.stdout).unwrap();
    assert!(generated.contains("fn _bloodstone_function_main(_bloodstone_context:"));
    assert!(generated.contains("println!(\"{}\", String::from(\"Hello world!\"));"));
    assert!(generated
        .contains("fn main() {\n    let _bloodstone_panic_hook = std::panic::take_hook();"));
    assert!(!dir.path("example").exists());
    let output = compiler()
        .arg("-o")
        .arg(&executable)
        .arg(&source)
        .output()
        .unwrap();
    assert_success(&output);
    assert_eq!(run_program(&executable), b"Hello world!\n");
}

#[test]
fn braced_function_bodies_compile_and_run() {
    let dir = TestDir::new();
    let source = dir.path("braced.bls");
    fs::write(
        &source,
        r#"def twice(x: i8) -> i8{ x * 2i8 }
def lookup() -> map_fixed<string, i8>{ return {'x' => 5i8} }
class Example
  def value(){ 3i8 }
end
def main(){
  println(twice(2i8))
  println(Example.new().value())
  println(lookup()['x'])
}
"#,
    )
    .unwrap();
    assert_success(&compiler().arg(&source).output().unwrap());
    assert_eq!(run_program(&dir.path("braced")), b"4\n3\n5\n");

    fs::write(&source, "def main(){ return\n").unwrap();
    let output = compiler().arg(&source).output().unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("expected '}' to close function"));
}

#[test]
fn closures_capture_shared_bindings_and_escape() {
    let dir = TestDir::new();
    let source = dir.path("closures.bls");
    fs::write(
        &source,
        r#"def make(var value)
  def increment(){ value = value + 1; value }
  def read(){ value }
          value = value + 1
  [increment, read]
end
def nested(var value)
  def outer(){ def $_(){ value = value + 1; value } }
  outer()
end
def early()
  callback = def $_() -> i8{ return 7i8 }
  println(callback())
  8
end
def main()
  callbacks = make(10)
  println(callbacks[0]())
  println(callbacks[1]())
  plus = def $_(x: i8) -> i8{ x + 2i8 }
  println(plus(3i8))
  alias = def twice(x){ x * 2 }
  println(alias(4))
  println(twice(5))
  def choose(flag)
    if flag
      choose(false)
    else
      7
    end
  end
  println(choose(true))
  counter = nested(20)
  println(counter())
  println(counter())
  println(early())
end
"#,
    )
    .unwrap();
    assert_success(&compiler().arg(&source).output().unwrap());
    assert_eq!(
        run_program(&dir.path("closures")),
        b"12\n12\n5\n8\n10\n7\n21\n22\n7\n8\n"
    );
}

#[test]
fn closures_keep_and_override_lexical_context() {
    let dir = TestDir::new();
    let source = dir.path("closure_context.bls");
    fs::write(
        &source,
        r#"class Ancestor
  def label(){ 'ancestor' }
end
class Person < Ancestor
  var name = 'default'
  def init(name){ @name = name }
  def context(){ $context }
  def callback(){ def $_(){ @name } }
  def nested(){ def $_(){ def $_(){ self.name } } }
  def parent_label(){ def $_(){ super.label() } }
end
def main()
  ada = Person.new('Ada')
  grace = Person.new('Grace')
  callback = ada.callback()
  println(callback())
  println(callback($context = grace.context()))
  outer = ada.nested()
  inner = outer()
  println(inner())
  parent = ada.parent_label()
  println(parent())
end
"#,
    )
    .unwrap();
    assert_success(&compiler().arg(&source).output().unwrap());
    assert_eq!(
        run_program(&dir.path("closure_context")),
        b"Ada\nGrace\nAda\nancestor\n"
    );
}

#[test]
fn closures_reject_implicit_member_access() {
    let dir = TestDir::new();
    let source = dir.path("closure_members.bls");
    for member in ["name", "greet()"] {
        fs::write(
            &source,
            format!(
                "class Person\n name = 'Ada'\n def greet(){{ name }}\n def callback(){{ def $_(){{ {member} }} }}\nend\ndef main(){{}}\n"
            ),
        )
        .unwrap();
        let output = compiler().arg(&source).output().unwrap();
        assert!(!output.status.success(), "accepted {member}");
        assert!(String::from_utf8_lossy(&output.stderr).contains("undefined"));
    }
}

#[test]
fn closures_use_existing_argument_and_return_rules() {
    let dir = TestDir::new();
    let source = dir.path("closure_arguments.bls");
    fs::write(
        &source,
        r#"def factory(prefix)
  def $_(n: i16, *items: string, suffix = '!') -> string {
    prefix.concat(n, ':', items.length(), suffix)
  }
end
def main()
  f = factory('n=')
  println(f(2i8, 'a', 'b', suffix = '?'))
  println(f(n = 3i8))
end
"#,
    )
    .unwrap();
    assert_success(&compiler().arg(&source).output().unwrap());
    assert_eq!(
        run_program(&dir.path("closure_arguments")),
        b"n=2:2?\nn=3:0!\n"
    );

    fs::write(
        &source,
        "def main()\n f = def $_(x: i8) -> i8 { x }\n println(f('bad'))\nend\n",
    )
    .unwrap();
    assert_success(&compiler().arg(&source).output().unwrap());
    let output = Command::new(dir.path("closure_arguments"))
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("expected i8"));
}

#[test]
fn string_character_and_grapheme_iteration() {
    let dir = TestDir::new();
    let source = dir.path("string_iterators.bls");
    fs::write(
        &source,
        r#"def show_char(value: char)
  println('char:'.concat(value))
end
def show_grapheme(value: string)
  println('grapheme:'.concat(value))
end
def dynamic_iteration(value)
  value.each_grapheme() <- show_grapheme
end
def main()
  ''.each_char() <- def $_(value){ println('unexpected') }
  ''.each_grapheme() <- def $_(value){ println('unexpected') }
  println('Aé😀'.each_char() <- show_char)
  text = "é🇺🇸👩‍💻\r\nZ"
  iterate = text.each_grapheme
  println(iterate(callable = show_grapheme))
  dynamic_iteration('á')
  '😀'.each_char() <- def $_(value: char){ println(value.$.repr()) }
  'xy'.each_char() <- def $_(value: char){
    map: map_mut<char, string> = {}
    map[value] = 'found'
    println(map[value])
  }
  return
end
"#,
    )
    .unwrap();
    let generated = compiler().arg("--emit-rust").arg(&source).output().unwrap();
    assert_success(&generated);
    assert!(String::from_utf8_lossy(&generated.stdout)
        .starts_with("// bloodstone: requires unicode-segmentation 1.12.0\n"));
    assert_success(&compiler().arg(&source).output().unwrap());
    assert_eq!(
        run_program(&dir.path("string_iterators")),
        "char:A\nchar:e\nchar:\u{301}\nchar:😀\nAé😀\ngrapheme:é\ngrapheme:🇺🇸\ngrapheme:👩‍💻\ngrapheme:\r\n\ngrapheme:Z\né🇺🇸👩‍💻\r\nZ\ngrapheme:á\n#<char \"😀\">\nfound\nfound\n".as_bytes()
    );
}

#[test]
fn grapheme_iteration_and_timestamps_share_dependencies() {
    let dir = TestDir::new();
    let source = dir.path("grapheme_timestamp.bls");
    fs::write(
        &source,
        "def main()\n println(std::time::timestamp.new(0, 0))\n 'á'.each_grapheme() <- println\n return\nend\n",
    )
    .unwrap();
    let generated = compiler().arg("--emit-rust").arg(&source).output().unwrap();
    assert_success(&generated);
    assert!(String::from_utf8_lossy(&generated.stdout).starts_with(
        "// bloodstone: requires jiff 1.1.1\n// bloodstone: requires unicode-segmentation 1.12.0\n"
    ));
    assert_success(&compiler().arg(&source).output().unwrap());
    assert_eq!(
        run_program(&dir.path("grapheme_timestamp")),
        "1970-01-01T00:00:00Z\ná\n".as_bytes()
    );
}

#[test]
fn string_iterators_validate_arguments_and_types() {
    let dir = TestDir::new();
    let source = dir.path("string_iterator_errors.bls");
    for (call, expected) in [
        ("'x'.each_char()", "missing argument"),
        ("'x'.each_grapheme() <- 1", "expected callable"),
        ("'x'.each_char(println, println)", "too many positional"),
    ] {
        fs::write(&source, format!("def main()\n {call}\n return\nend\n")).unwrap();
        let output = compiler().arg("--emit-rust").arg(&source).output().unwrap();
        assert!(!output.status.success(), "{call}");
        assert!(
            String::from_utf8_lossy(&output.stderr).contains(expected),
            "{call}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }

    fs::write(
        &source,
        "def main()\n 'x'.each_char() <- def $_(value: string){}\n return\nend\n",
    )
    .unwrap();
    let generated = compiler().arg("--emit-rust").arg(&source).output().unwrap();
    assert_success(&generated);
    assert!(!String::from_utf8_lossy(&generated.stdout).starts_with("// bloodstone: requires"));
    assert_success(&compiler().arg(&source).output().unwrap());
    let output = Command::new(dir.path("string_iterator_errors"))
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("expected string, got char"));
}

#[test]
fn iterator_methods_and_callable_callbacks() {
    let dir = TestDir::new();
    let source = dir.path("iterators.bls");
    fs::write(
        &source,
        r#"class Item
  var value = 0
  def init(value){ @value = value }
end
def apply(value, &callback){ callback(value) }
def apply_function(value, &callback: func){ callback(value) }
def main()
  item = apply(7) <- Item
  println(item.value)
  println(apply(8) <- array<i8>)
  println(apply_function(9) <- def $_(value){ value })
  numbers = [10, 20]
  println(numbers.each() <- def $_(x){ println(x) })
  numbers.each_index(callable = def $_(i){ println(i) })
  [].each() <- Item
  numbers.each() <- Item
  saved = numbers.each_with_index
  saved() <- def $_(x, i){ println(''.concat(x, ':', i)) }
  map: map_mut<string, i8> = {'a' => 1, 'b' => 2, 'c' => 3}
  var first = true
  map.each() <- def $_(key, value){
    println(key)
    println(value)
    if first
      first = false
      map['b'] = 9
      map.remove('c')
    end
  }
  map.each_pair() <- def $_(key, value){ println(key.concat(value)) }
  map.each_key() <- def $_(key){ println(key) }
  map.each_value() <- def $_(value){ println(value) }
  println(map.each_with_index() <- def $_(pair, index){
    println(pair[0].concat(pair[1], ':', index))
  })
end
"#,
    )
    .unwrap();
    assert_success(&compiler().arg(&source).output().unwrap());
    assert_eq!(
        run_program(&dir.path("iterators")),
        b"7\n[8i8]\n9\n10\n20\n[10i8, 20i8]\n0\n1\n10:0\n20:1\na\n1\nb\n9\na1\nb9\na\nb\n1\n9\na1:0\nb9:1\n{\"a\" => 1i8, \"b\" => 9i8}\n"
    );
}

#[test]
fn iterator_methods_validate_and_release_map_iteration() {
    let dir = TestDir::new();
    let source = dir.path("iterator_errors.bls");
    for (call, expected) in [
        ("[1].each()", "missing argument"),
        ("[1].each() <- 1", "expected callable"),
        ("[1].each(callable = println) <- println", "multiple values"),
        ("[1].each(println, println)", "too many positional"),
    ] {
        fs::write(&source, format!("def main()\n {call}\n return\nend\n")).unwrap();
        let output = compiler().arg("--emit-rust").arg(&source).output().unwrap();
        assert!(!output.status.success(), "{call}");
        assert!(
            String::from_utf8_lossy(&output.stderr).contains(expected),
            "{call}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }

    fs::write(
        &source,
        r#"def identity(value){ value }
def main()
  [].each() <- identity(1)
  return
end
"#,
    )
    .unwrap();
    assert_success(&compiler().arg(&source).output().unwrap());
    let output = Command::new(dir.path("iterator_errors")).output().unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("expected callable"));

    fs::write(
        &source,
        r#"def main()
  map: map_mut<string, i8> = {'a' => 1}
  try
    map.each() <- def $_(key, value){ raise exception('stop') }
  catch exception
    map.insert('b', 2)
  end
  println(map.length())
end
"#,
    )
    .unwrap();
    assert_success(&compiler().arg(&source).output().unwrap());
    assert_eq!(run_program(&dir.path("iterator_errors")), b"2\n");

    for insertion in ["map['b'] = 2", "map.insert('b', 2)"] {
        fs::write(
            &source,
            format!("def main()\n map: map_mut<string, i8> = {{'a' => 1}}\n map.each() <- def $_(key, value){{ {insertion} }}\n return\nend\n"),
        )
        .unwrap();
        assert_success(&compiler().arg(&source).output().unwrap());
        let output = Command::new(dir.path("iterator_errors")).output().unwrap();
        assert!(!output.status.success());
        assert!(String::from_utf8_lossy(&output.stderr)
            .contains("cannot add a map key during iteration"));
    }
    fs::write(
        &source,
        r#"def main()
  map: map_mut<string, i8> = {'a' => 1}
  map.each() <- def $_(key, value){
    map.each_key() <- def $_(inner){}
    map.insert('b', 2)
  }
  return
end
"#,
    )
    .unwrap();
    assert_success(&compiler().arg(&source).output().unwrap());
    let output = Command::new(dir.path("iterator_errors")).output().unwrap();
    assert!(!output.status.success());
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("cannot add a map key during iteration")
    );
}

#[test]
fn callback_arguments_work_across_call_targets() {
    let dir = TestDir::new();
    let source = dir.path("callback_arguments.bls");
    fs::write(
        &source,
        r#"def apply(a, &callback, *rest)
  callback(a).concat(':', rest.length())
end
def optional(a, *, &callback = def $_(x){})
  callback(a)
end
def decorate(value){ value.concat('*') }
class Runner
  var output = ''
  def init(a, &callback)
    @output = callback(a)
  end
  def run(a, *, &callback = def $_(x){ x })
    callback(a)
  end
end
def main()
  println(apply('a', 'extra') <- def $_(x){ x.concat('!') })
  println(apply('p', decorate))
  println(apply(a = 'q', callback = decorate))
  call = apply
  println(call('b') <- def $_(x){ x.concat('?') })
  println(optional('ignored'))
  println(optional('r', callback = decorate))
  println(optional('c') <- def $_(x){ x.concat('.') })
  runner = Runner.new('d') <- def $_(x){ x.concat('!') }
  println(runner.output)
  println(runner.run('e'))
  println(runner.run('f') <- def $_(x){ x.concat('?') })
end
"#,
    )
    .unwrap();
    assert_success(&compiler().arg(&source).output().unwrap());
    assert_eq!(
        run_program(&dir.path("callback_arguments")),
        b"a!:1\np*:0\nq*:0\nb?:0\n\nr*\nc.\nd!\ne\nf?\n"
    );
}

#[test]
fn default_expressions_use_call_scope_and_evaluate_on_demand() {
    let dir = TestDir::new();
    let source = dir.path("dynamic_defaults.bls");
    fs::write(
        &source,
        r#"def mark(x)
  println(x)
  x
end
def choose(a, b = mark(a), c = mark(b))
  c
end
def factory(var base)
  def $_(var value = base, callback = def $_(){ value })
    value = value + 1
    callback
  end
end
class Example
  var value = 'context'
  def init(value){ @value = value }
  def context(){ $context }
  def get(a = self.value){ a }
  def get_callback(*, &callback = def $_(){ self.value }){ callback() }
end
class Created
  var value = ''
  def init(prefix, value = prefix.concat('!')){ @value = value }
end
def main()
  println(choose('first'))
  println(choose('unused', 'given', 'provided'))
  println(choose('input', c = mark('supplied')))
  maker = factory(3)
  callback = maker()
  println(callback())
  first = Example.new('first')
  second = Example.new('second')
  println(first.get())
  println(first.get($context = second.context()))
  println(first.get_callback($context = second.context()))
  println(Created.new('built').value)
end
"#,
    )
    .unwrap();
    assert_success(&compiler().arg(&source).output().unwrap());
    assert_eq!(
        run_program(&dir.path("dynamic_defaults")),
        b"first\nfirst\nfirst\nprovided\nsupplied\ninput\nsupplied\n4\nfirst\nsecond\nsecond\nbuilt!\n"
    );
}

#[test]
fn callback_arguments_validate_signatures_and_types() {
    let dir = TestDir::new();
    let source = dir.path("invalid_callback.bls");
    for (program, expected) in [
        ("def f(&a, &b){}\ndef main(){}", "only one callback"),
        ("def f(&a, b){}\ndef main(){}", "last positional parameter"),
        (
            "def f(*, &callback){}\ndef main(){}",
            "keyword-only parameters must have defaults",
        ),
        (
            "def f(&callback: string){}\ndef main(){}",
            "callback parameters must have type callable or func",
        ),
        (
            "def f(a){}\ndef main(){ f(1) <- def $_(){} }",
            "no designated callback parameter",
        ),
        (
            "def f(&callback){}\ndef main(){ f(callback = def $_(){}) <- def $_(){} }",
            "multiple values for argument 'callback'",
        ),
        (
            "def f(&callback){}\ndef main(){ f() <- 1 }",
            "expected callable",
        ),
    ] {
        fs::write(&source, program).unwrap();
        let output = compiler().arg("--emit-rust").arg(&source).output().unwrap();
        assert!(!output.status.success(), "{program}");
        assert!(
            String::from_utf8_lossy(&output.stderr).contains(expected),
            "{program}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }

    fs::write(
        &source,
        "def f(a){ a }\ndef main()\n callback = f\n callback(1) <- def $_(){}\n return\nend\n",
    )
    .unwrap();
    assert_success(&compiler().arg(&source).output().unwrap());
    let output = Command::new(dir.path("invalid_callback")).output().unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("no designated callback"));

    for (call, expected) in [
        ("callback() <- 1", "expected callable"),
        (
            "callback(callback = def $_(){}) <- def $_(){}",
            "multiple values for argument 'callback'",
        ),
    ] {
        fs::write(
            &source,
            format!("def f(&callback){{}}\ndef main()\n callback = f\n {call}\n return\nend\n"),
        )
        .unwrap();
        assert_success(&compiler().arg(&source).output().unwrap());
        let output = Command::new(dir.path("invalid_callback")).output().unwrap();
        assert!(!output.status.success(), "{call}");
        assert!(String::from_utf8_lossy(&output.stderr).contains(expected));
    }
}

#[test]
fn callback_and_default_expressions_follow_call_order() {
    let dir = TestDir::new();
    let source = dir.path("callback_order.bls");
    fs::write(
        &source,
        r#"def mark(value)
  println(value)
  value
end
def make_callback()
  println('arrow')
  def $_(value){ value }
end
def invoke(a, &callback)
  callback(a)
end
def risky(value = 1 // 0)
  value
end
def main()
  println(invoke(mark('argument')) <- make_callback())
  println(risky(7))
end
"#,
    )
    .unwrap();
    assert_success(&compiler().arg(&source).output().unwrap());
    assert_eq!(
        run_program(&dir.path("callback_order")),
        b"argument\narrow\nargument\n7\n"
    );

    fs::write(
        &source,
        "def risky(value = 1 // 0){ value }\ndef main(){ println(risky()) }\n",
    )
    .unwrap();
    assert_success(&compiler().arg(&source).output().unwrap());
    let output = Command::new(dir.path("callback_order")).output().unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("division by zero"));
}

#[test]
fn nested_definition_does_not_change_its_enclosing_call_target() {
    let dir = TestDir::new();
    let source = dir.path("closure_call_order.bls");
    fs::write(
        &source,
        r#"def invoke(callback){ callback() }
def main()
  println(invoke(def invoke(){ 9 }))
  println(invoke())
end
"#,
    )
    .unwrap();
    assert_success(&compiler().arg(&source).output().unwrap());
    assert_eq!(run_program(&dir.path("closure_call_order")), b"9\n9\n");
}

#[test]
fn closures_retain_self_only_when_needed() {
    let dir = TestDir::new();
    let source = dir.path("closure_retention.bls");
    fs::write(
        &source,
        r#"class Holder
  value = 1
  def without_self(){ def $_(){ 2 } }
  def with_self(){ def $_(){ @value } }
          def with_context(){ def $_(){ $context } }
          def with_super(){ def $_(){ super } }
          def nested_self(){ def $_(){ def $_(){ self } } }
          def default_self(){ def $_(callback = def $_(){ self }){ callback } }
          def alias_self()
            owner = self
            def $_(){ owner }
          end
end
def main(){}
"#,
    )
    .unwrap();
    let generated = compiler().arg("--emit-rust").arg(&source).output().unwrap();
    assert_success(&generated);
    let mut rust = String::from_utf8(generated.stdout).unwrap();
    rust.push_str(
        r#"
#[test]
fn retained_receiver() {
    for (method, retained) in [
        ("without_self", false),
        ("with_self", true),
        ("with_context", true),
        ("with_super", true),
        ("nested_self", true),
        ("default_self", true),
        ("alias_self", true),
    ] {
        let owner = _bloodstone_construct_Holder(vec![]);
        let weak = match &owner {
            BloodstoneValue::Object(object) => std::rc::Rc::downgrade(object),
            _ => panic!("expected object"),
        };
        let callback = _bloodstone_apply(_bloodstone_get_member(owner.clone(), method), vec![]);
        drop(owner);
        assert_eq!(weak.upgrade().is_some(), retained);
        drop(callback);
        assert!(weak.upgrade().is_none());
    }
}
"#,
    );
    let rust_source = dir.path("closure_retention.rs");
    let executable = dir.path("closure_retention_test");
    fs::write(&rust_source, rust).unwrap();
    assert_success(
        &Command::new("rustc")
            .arg("--test")
            .arg("--edition=2021")
            .arg(&rust_source)
            .arg("-o")
            .arg(&executable)
            .output()
            .unwrap(),
    );
    assert_success(&Command::new(executable).output().unwrap());
}

#[test]
fn discard_assignment_evaluates_its_value() {
    let dir = TestDir::new();
    let source = dir.path("discard.bls");
    fs::write(
        &source,
        "def discarded() -> null_type { $_ = 42 }\ndef main()\n  $_ = println('evaluated')\n  println(discarded())\nend\n",
    )
    .unwrap();
    assert_success(&compiler().arg(&source).output().unwrap());
    assert_eq!(run_program(&dir.path("discard")), b"evaluated\n\n");
}

#[test]
fn reports_source_and_command_line_errors() {
    let dir = TestDir::new();
    let source = dir.path("broken.bls");
    fs::write(&source, "def main()\n  println(\"\\xff\")\nend\n").unwrap();
    let output = compiler().arg(&source).output().unwrap();
    assert!(!output.status.success());
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(stderr.contains("broken.bls:2:"), "{stderr}");
    assert!(stderr.contains("not valid UTF-8"), "{stderr}");
    assert!(!dir.path("broken").exists());

    fs::write(&source, "def main()\n  println('safe')\nend\n").unwrap();
    let output = compiler()
        .arg("-o")
        .arg(&source)
        .arg(&source)
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert_eq!(
        fs::read_to_string(&source).unwrap(),
        "def main()\n  println('safe')\nend\n"
    );

    #[cfg(unix)]
    {
        let hard_link = dir.path("hard-link");
        fs::hard_link(&source, &hard_link).unwrap();
        let output = compiler()
            .arg("-o")
            .arg(&hard_link)
            .arg(&source)
            .output()
            .unwrap();
        assert!(!output.status.success());
        assert_eq!(
            fs::read_to_string(&source).unwrap(),
            "def main()\n  println('safe')\nend\n"
        );
    }

    fs::write(&source, [0xff]).unwrap();
    let output = compiler().arg(&source).output().unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("cannot read"));

    fs::write(&source, "def main()\n  println('safe')\nend\n").unwrap();
    let output = compiler()
        .env("PATH", &dir.0)
        .arg(&source)
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("cannot start rustc"));

    for args in [
        vec!["--unknown"],
        vec!["-o"],
        vec!["missing.txt"],
        vec!["--emit-rust", "-o", "out", "missing.bls"],
    ] {
        let output = compiler().args(args).output().unwrap();
        assert!(!output.status.success());
        assert!(!output.stderr.is_empty());
    }
}

#[test]
fn error_is_not_a_builtin_exception_alias() {
    let dir = TestDir::new();
    let source = dir.path("error_identifier.bls");
    fs::write(
        &source,
        r#"def error()
  'function'
end
def main()
  println(error())
  error = 'variable'
  println(error)
end
"#,
    )
    .unwrap();
    assert_success(&compiler().arg(&source).output().unwrap());
    assert_eq!(
        run_program(&dir.path("error_identifier")),
        b"function\nvariable\n"
    );

    for (body, expected) in [
        ("$b.error", "undefined built-in 'error'"),
        ("value: error = null", "unknown type 'error'"),
        ("error()", "undefined function"),
    ] {
        fs::write(&source, format!("def main()\n  {body}\nend\n")).unwrap();
        let output = compiler().arg("--emit-rust").arg(&source).output().unwrap();
        assert!(!output.status.success(), "{body}");
        assert!(
            String::from_utf8_lossy(&output.stderr).contains(expected),
            "{body}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
}

#[test]
fn exception_hierarchy_and_handlers() {
    let dir = TestDir::new();
    let source = dir.path("exceptions.bls");
    fs::write(
        &source,
        r#"class BaseFailure < exception
end
class ChildFailure < BaseFailure
end
class PlainException < std::base_exception
end
class BadMessage
  def $.str()
    7
  end
end
def fail()
  raise ChildFailure.new('broken')
end
def return_from_try() -> string
  try
    return 'returned'
  finally
    println('return finally')
  end
  'wrong'
end
def return_from_finally() -> string
  try
    raise exception.new('suppressed')
  finally
    return 'overridden'
  end
end
def main()
  println(exception.new('base'))
  println(std::exception.new('qualified'))
  println(exception.new(42))
  println(std::exception.new(BadMessage.new()))
  try
    fail()
  catch [BaseFailure, ChildFailure] as caught
    println(caught.message)
    println(caught)
  else
    println('wrong else')
  finally
    println('exception finally')
  end
  try
    raise PlainException.new()
  catch std::base_exception as caught
    println(caught)
  end
  try
    raise exception.new('caught error')
  catch std::exception as caught
    println(caught)
  end
  try
    null
  catch [exception]
    println('wrong catch')
  else
    println('else')
  finally
    println('normal finally')
  end
  println(return_from_try())
  println(return_from_finally())
end
"#,
    )
    .unwrap();
    let output = compiler().arg(&source).output().unwrap();
    assert_success(&output);
    assert_eq!(
        run_program(&dir.path("exceptions")),
        b"std::exception: base\nstd::exception: qualified\nstd::exception: 42\nstd::exception: exception message object could not be converted\nbroken\nChildFailure: broken\nexception finally\n#<PlainException>\nstd::exception: caught error\nelse\nnormal finally\nreturn finally\nreturned\noverridden\n"
    );
}

#[test]
fn exception_category_hierarchy() {
    let dir = TestDir::new();
    let source = dir.path("exception_categories.bls");
    fs::write(
        &source,
        r#"def main()
  println(std::argument_error.new('argument'))
  println(std::arithmetic_error.new('arithmetic'))
  println(std::index_error.new('index'))
  println(std::io_error.new('io'))
  println(std::key_error.new('key'))
  println(std::parse_error.new('parse'))
  println(std::range_error.new('range'))
  println(std::type_error.new('type'))
  println(std::zero_division_error.new('zero'))
  println(std::overflow_error.new('overflow'))
  println(std::signal.new())
  println(std::exit.new())
  try
    raise std::zero_division_error.new('divide')
  catch std::arithmetic_error
    println('arithmetic catch')
  end
  try
    raise std::io_error.new('file')
  catch std::exception
    println('exception catch')
  end
end
"#,
    )
    .unwrap();
    let output = compiler().arg(&source).output().unwrap();
    assert_success(&output);
    assert_eq!(
        run_program(&dir.path("exception_categories")),
        b"std::argument_error: argument\nstd::arithmetic_error: arithmetic\nstd::index_error: index\nstd::io_error: io\nstd::key_error: key\nstd::parse_error: parse\nstd::range_error: range\nstd::type_error: type\nstd::zero_division_error: zero\nstd::overflow_error: overflow\n#<std::signal>\n#<std::exit>\narithmetic catch\nexception catch\n"
    );
}

#[test]
fn catch_rejects_non_exception_types() {
    let dir = TestDir::new();
    let source = dir.path("invalid_catch.bls");
    fs::write(
        &source,
        "def main()\n  try\n    raise std::base_exception.new()\n  catch [progression]\n    null\n  end\nend\n",
    )
    .unwrap();
    let output = compiler().arg("--emit-rust").arg(&source).output().unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("not an exception type"));
}

#[test]
fn catch_exception_does_not_handle_base_exceptions() {
    let dir = TestDir::new();
    let source = dir.path("base_exception.bls");
    fs::write(
        &source,
        "def main()\n  try\n    raise std::base_exception.new()\n  catch [exception]\n    println('wrong catch')\n  finally\n    println('finally')\n  end\nend\n",
    )
    .unwrap();
    let compiled = compiler().arg(&source).output().unwrap();
    assert_success(&compiled);
    let output = Command::new(dir.path("base_exception")).output().unwrap();
    assert!(!output.status.success());
    assert_eq!(output.stdout, b"finally\n");
    assert!(String::from_utf8_lossy(&output.stderr).contains("uncaught exception"));
}

#[test]
fn catch_rejects_dynamic_non_exception_types_at_runtime() {
    let dir = TestDir::new();
    let source = dir.path("dynamic_catch.bls");
    fs::write(
        &source,
        "def selector() -> type\n  progression\nend\ndef main()\n  try\n    raise exception.new('failure')\n  catch selector()\n    println('wrong catch')\n  end\nend\n",
    )
    .unwrap();
    let compiled = compiler().arg(&source).output().unwrap();
    assert_success(&compiled);
    let output = Command::new(dir.path("dynamic_catch")).output().unwrap();
    assert!(!output.status.success());
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("not a subtype of 'std::base_exception'")
    );
}
