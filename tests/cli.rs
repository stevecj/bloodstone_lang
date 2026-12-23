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
fn defines_classes_with_declared_members_and_methods() {
    let dir = TestDir::new();
    let source = dir.path("classes.bls");
    fs::write(
        &source,
        r#"class Person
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
  def to_s()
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
        r#"class Holder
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
original = Holder.new(1.0f32)
wrapper = Holder.new(original)
println(wrapper.item.item)
receiver(wrapper).item = replacement()
println(wrapper.item)
println(original.item)
println(original.clear())
println(original.item)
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
        "class A\n def B_c()\n  'first'\n end\nend\n\
         class A_B\n def c()\n  'second'\n end\nend\n\
         println(A.new().B_c())\nprintln(A_B.new().c())",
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
        r#"class Child < Parent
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
child = Child.new('Ada')
parent: Parent = child
println(parent.name)
println(child.label)
println(parent.greeting())
println(parent.identity().name)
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
        r#"class Root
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
child = Child.new()
println(child.via_super())
println(child.via_inherited_super())
println(child.description())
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
        r#"class Base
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
        r#"mixin BaseMessage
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
        r#"class Legacy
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
legacy = Legacy.new()
println(legacy.value)
legacy.initialize('manual')
println(legacy.value)
current = Current.new('constructed')
println(current.value)
current.initialize('manual')
println(current.value)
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
        ("class bad\nend", "class names must start"),
        ("class A\nend\nclass A\nend", "already defined"),
        (
            "class A\n x = 1\n x = 2\nend",
            "member 'x' is already defined",
        ),
        (
            "class A\n def f()\n end\n def f()\n end\nend",
            "method 'f' is already defined",
        ),
        (
            "class A\n def f()\n @missing = 1\n end\nend",
            "undefined member 'missing'",
        ),
        (
            "class A\n def f()\n missing\n end\nend",
            "undefined member 'missing'",
        ),
        (
            "class A\n x = 1\n def f()\n self.x = 2\n end\nend",
            "use '@x' to assign",
        ),
        (
            "class A\n x = 1\n def f()\n @x = 2\n end\nend",
            "cannot assign to immutable member 'x'",
        ),
        ("true = 1", "cannot assign to 'true'"),
        ("false = 1", "cannot assign to 'false'"),
        ("null = 1", "cannot assign to 'null'"),
        ("var true = 1", "cannot declare variable 'true'"),
        ("var null = 1", "cannot declare variable 'null'"),
        ("def f(true)\nend", "invalid parameter name 'true'"),
        ("def f(null)\nend", "invalid parameter name 'null'"),
        ("def null()\nend", "cannot define function 'null'"),
        ("if true\n  1", "expected 'end' to close conditional"),
        ("if\n  1\nend", "expected a string, number"),
        (
            "class A\n x = println('bad')\nend",
            "class member defaults must be literals",
        ),
        (
            "class A\n metaclass\n  println('bad')\n end\nend",
            "expected '='",
        ),
        (
            "class A\n metaclass\n  x = 1\n end\nend\nA.x = 2",
            "cannot assign to immutable class member 'x' of A",
        ),
        (
            "class A\n include Missing\nend",
            "undefined mixin 'Missing'",
        ),
        (
            "mixin A\n include B\nend\nmixin B\n include A\nend",
            "mixin inclusion cycle",
        ),
        (
            "mixin State\n x = 1\nend\nclass A\n x = 2\n include State\nend",
            "conflicts with a member of class 'A'",
        ),
        (
            "mixin MissingMember\n def read()\n  @missing\n end\nend\nclass A\n include MissingMember\nend",
            "undefined member 'missing' for mixin",
        ),
        (
            "mixin MissingSuper\n def call()\n  super.missing()\n end\nend\nclass A\n include MissingSuper\nend",
            "undefined superclass method 'missing' after mixin",
        ),
        (
            "mixin ParentMethod\n def call(value)\n end\nend\nmixin ChildMethod\n def call()\n  super.call()\n end\nend\nclass A\n include ParentMethod\n include ChildMethod\nend",
            "superclass method 'call' expects 1 argument(s), got 0",
        ),
        ("class A\n println('bad')\nend", "expected '='"),
        ("class A < B\nend", "undefined parent class 'B'"),
        (
            "class A < i32\nend",
            "cannot inherit from built-in type 'i32'",
        ),
        ("class A < Missing\nend", "undefined parent class 'Missing'"),
        (
            "class A < B\nend\nclass B < A\nend",
            "inheritance cycle involving class",
        ),
        (
            "class A < B < C\nend",
            "expected a newline or ';' after class header",
        ),
        (
            "class A\nend\nA.new(1)",
            "expects 0 constructor argument(s), got 1",
        ),
        (
            "class A\n def init(x)\n end\nend\nA.new()",
            "expects 1 constructor argument(s), got 0",
        ),
        (
            "class A\n def initialize(x)\n end\nend\nA.new(1)",
            "expects 0 constructor argument(s), got 1",
        ),
        ("Missing.new()", "undefined class 'Missing'"),
        ("@name = 1", "only available inside methods"),
        (
            "class A\n def f()\n missing()\n end\nend",
            "undefined function or method 'missing'",
        ),
        (
            "class A\n def f(x)\n end\n def g()\n f()\n end\nend",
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
            "class A\n x = 1\nend\na = A.new()\nprintln(a.missing)",
            "undefined member 'missing' for A",
        ),
        (
            "class A\n x = 1\nend\na = A.new()\na.x = 2",
            "cannot assign to immutable member 'x'",
        ),
        (
            "class A\n x = 1\nend\na = A.new()\na.missing = 2",
            "undefined member 'missing' for A",
        ),
        (
            "class A\nend\nA.new().missing()",
            "undefined method 'missing' for A",
        ),
        (
            "class A\n def f(x)\n end\nend\nA.new().f()",
            "method 'f' expects 1 argument(s), got 0",
        ),
        (
            "class A\n def to_s()\n 1\n end\nend\nprintln(A.new())",
            "to_s must return a string",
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
        r#"println(identity('forward'))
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
println(identity(7).to_s())
println(empty())
println(printing('side effect'))
println(println('nested print'))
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
    fs::write(&source, "println(println('inner'))").unwrap();
    assert_success(&compiler().arg(&source).output().unwrap());
    assert_eq!(run_program(&dir.path("nested_print")), b"inner\n\n");

    fs::write(&source, "def unused()\n 1\nend").unwrap();
    let output = compiler().arg(&source).output().unwrap();
    assert_success(&output);
    assert!(
        output.stderr.is_empty(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );

    fs::write(&source, "def repeat(value)\n repeat(value)\nend").unwrap();
    assert_success(&compiler().arg(&source).output().unwrap());
}

#[test]
fn reports_invalid_function_definitions_and_calls() {
    let dir = TestDir::new();
    let source = dir.path("functions.bls");
    for (program, expected) in [
        ("missing()", "undefined function 'missing'"),
        ("def f(a)\n a\nend\nf()", "expects 1 argument(s), got 0"),
        ("def f(a)\n a\nend\nf(1, 2)", "expects 1 argument(s), got 2"),
        ("def f(a, a)\nend", "duplicate parameter 'a'"),
        (
            "def f(value)\n value = 'changed'\nend",
            "cannot reassign immutable variable 'value'",
        ),
        ("def f()\nend\ndef f()\nend", "already defined"),
        ("def f()\n 1", "expected 'end'"),
        ("return 1", "only allowed inside a function"),
        ("end", "unexpected 'end'"),
        ("def f()\n def g()\n end\nend", "nested function"),
        (
            "outer = 1\ndef f()\n outer\nend",
            "undefined variable 'outer'",
        ),
        ("def f(a = 1)\n a\nend", "expected ')'"),
        (
            "def println(x)\n x\nend",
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
            "def f(x)\n x.concat('!')\nend\nf(1)",
            "undefined method 'concat' for integer",
        ),
        (
            "def f(x)\n x.to_s()\nend\nf('x')",
            "undefined method 'to_s' for string",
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
        r##"println('Hello world!')
println("quotes: \" \\ \n\t \u{1F600} \xC3\xA9")
println('single: \' \\ \n')
println("{} {danger} # and 😀")
println("nul:\0end")
println('multiple
lines')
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
    let mut program = String::from("println(\"");
    for ch in value.chars() {
        if matches!(ch, '\\' | '"' | '#') {
            program.push('\\');
        }
        program.push(ch);
    }
    program.push_str("\")");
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
        r#"println(0)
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
println = "still callable"
println(println)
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
        r#"var value = 1
value = 'changed'
println(value)
def replace(var argument)
  argument = 2.5
end
println(replace('original'))
"#,
    )
    .unwrap();
    assert_success(&compiler().arg(&source).output().unwrap());
    assert_eq!(
        run_program(&dir.path("binding_mutability")),
        b"changed\n2.5\n"
    );

    for (program, expected) in [
        ("value = 1\nvalue = 2", "immutable variable 'value'"),
        (
            "def replace(value)\n value = 2\nend",
            "immutable variable 'value'",
        ),
        ("var value = 1\nvar value = 2", "already defined"),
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
        r#"var value = 127
println(value.to_s())
value = 128
println(value)
value = -129s
println(value)
value = 255u
println(value)
value = 256u
println(value)
value = 18446744073709551615u
println(value.to_s())
println(-32768i16)
println(-2147483648i32)
println(-9223372036854775808i64)
println('types: '.concat(-128i8, ',', 1i16, ',', 1i32, ',', 1i64, ',', 255u8, ',', 1u16, ',', 1u32, ',', 1u64))
"#,
    )
    .unwrap();
    let generated = compiler().arg("--emit-rust").arg(&source).output().unwrap();
    assert_success(&generated);
    let generated = String::from_utf8(generated.stdout).unwrap();
    for expected in [
        "let mut _bloodstone_0 = BloodstoneValue::from(127i8);",
        "_bloodstone_0 = BloodstoneValue::from(128i16);",
        "_bloodstone_0 = BloodstoneValue::from(-129i16);",
        "_bloodstone_0 = BloodstoneValue::from(255u8);",
        "_bloodstone_0 = BloodstoneValue::from(256u16);",
        "_bloodstone_0 = BloodstoneValue::from(18446744073709551615u64);",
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
        r#"if false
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

def choose(value)
  if value
    'chosen'
  else
    'fallback'
  end
end
println(choose(false))
println(choose('anything'))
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
fn conditional_truthiness_preserves_effects_without_cloning_bindings() {
    let dir = TestDir::new();
    let source = dir.path("truthiness.bls");
    fs::write(
        &source,
        r#"def mark(value)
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
"#,
    )
    .unwrap();
    let generated = compiler().arg("--emit-rust").arg(&source).output().unwrap();
    assert_success(&generated);
    let generated = String::from_utf8(generated.stdout).unwrap();
    assert!(generated.contains("_bloodstone_truthy(&_bloodstone_0)"));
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
        "if null\n  println('wrong')\nelif ''\n  println('yes')\nend\n",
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
        r#"def identity(value: i16) -> i16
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
println(changing.to_s())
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
fn typed_conflicts_are_reported_before_rustc() {
    let dir = TestDir::new();
    let source = dir.path("type_errors.bls");
    for program in [
        "x: i8 = 1i16",
        "var x: i8 = 1\nx = 'bad'",
        "x = 1i16\ndef f(x: i8)\nend\nf(x)",
        "def f() -> bool\n  'bad'\nend",
        "def f() -> bool\n  return null\nend",
        "def f() -> bool\n  if true\n    true\n  else\n    1\n  end\nend",
        "class A\nend\nx: A = null",
        "class A\n var x: bool = false\nend\na = A.new()\na.x = 1",
        "class A\n def init(x: bool)\n end\nend\nA.new(1)",
        "class A\n def f(x: bool)\n end\nend\na = A.new()\na.f(1)",
        "def f(x: i8)\n y: i8 = x.to_s()\nend",
        "def f(x) -> bool\n y: i8 = x\nend",
        "use_it(1i16)\ndef use_it(x: i8)\nend",
        "value = get()\ndef get() -> i16\n 1\nend\ndef use_it(x: i8)\nend\nuse_it(value)",
        "class A\nend\nclass B\nend\nvalue = A.new()\ndef use_it(x: B)\nend\nuse_it(value)",
        "def f() -> Missing\n null\nend",
        "x: Unknown = 1",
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
        r#"println(identity(1i16))
def identity(value: i16) -> i16
  value
end
def alternate value: i8 -> i8
  value
end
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
m: null = null
"#,
    )
    .unwrap();
    assert_success(&compiler().arg(&source).output().unwrap());
    assert_eq!(run_program(&dir.path("type_literals")), b"1\n2\n");

    fs::write(&source, "\n\n  value: i8 = 1i16\n").unwrap();
    let output = compiler().arg("--emit-rust").arg(&source).output().unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr)
        .contains(":3:3: type mismatch: expected i8, got i16"));
}

#[test]
fn any_to_typed_boundaries_are_checked_at_runtime() {
    let dir = TestDir::new();
    let source = dir.path("dynamic_types.bls");
    for (program, expected) in [
        (
            "def f(x: i8)\n x\nend\ndef call(x)\n f(x)\nend\ncall('bad')",
            "expected i8",
        ),
        ("def f(x)\n y: i8 = x\nend\nf('bad')", "expected i8"),
        ("def f(x) -> i8\n x\nend\nf('bad')", "expected i8"),
        (
            "class A\n var x: i8 = 1\nend\ndef f(a, x)\n a.x = x\nend\nf(A.new(), 'bad')",
            "expected i8",
        ),
        (
            "def f(var x: i8, y)\n x = y\nend\nf(1, 'bad')",
            "expected i8",
        ),
        (
            "def f(x: i8)\n x\nend\ndef call(x)\n f(x)\nend\ncall(128i16)",
            "expected i8, got i16",
        ),
        (
            "class A\nend\nclass B\nend\ndef f(x)\n y: A = x\nend\nf(B.new())",
            "expected A",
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
        r#"class Box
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
def convert(value) -> f64
  value
end
println(convert(123i32))
println(convert(1.5f32))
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
        "x: i8 = 1i16",
        "x: u8 = 1i8",
        "x: i8 = 1u8",
        "x: f32 = 1i32",
        "x: f32 = 1u32",
        "x: f64 = 1i64",
        "x: f64 = 1u64",
        "x: f32 = 1f64",
        "x: i64 = 1f32",
        "class A\n x: f32 = 1i32\nend",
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
        let program = format!("def convert(value) -> {target}\n value\nend\nconvert({value})");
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
        r#"println(2 + 3 * 4)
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
println((1 + 2).to_s())
def get_left()
  println('left')
  2
end
def get_right()
  println('right')
  3
end
println(get_left() + get_right())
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
println(signed())
println(unsigned())
println(mixed())
println(f32_result())
println(f64_result())
println(power_result())
println(quotient_result())
def add(a, b)
  a + b
end
println(add(1u8, 2i16))
println(add(2f32, 3i64))
println(127i8 + 1i16)
println(4294967295u32 + 1u64)
println(-128i8 % -1i8)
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
fn arithmetic_rejects_invalid_known_types() {
    let dir = TestDir::new();
    let source = dir.path("arithmetic_static_errors.bls");
    for program in [
        "println('a' + 'b')",
        "println(true * 2)",
        "println(-false)",
        "println(1.0 // 2)",
        "println(1 % 2.0)",
        "println(1i8 + 1u8)",
        "println(1u16 - 1i8)",
        "println(1i64 * 1u64)",
        "println(1i8 / 1u8)",
        "println(1i8 ** 1u8)",
        "def f(x)\n x + 'bad'\nend",
        "def f(x)\n x % 1f32\nend",
        "value: i8 = 1i8 + 1i16",
        "value: f32 = 1i8 ** 2i8",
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
            "def f(a,b)\n a+b\nend\ndef neg(a)\n -a\nend\ndef product(a,b)\n a*b\nend\ndef quotient(a,b)\n a/b\nend\ndef floor(a,b)\n a//b\nend\ndef modulo(a,b)\n a%b\nend\ndef power(a,b)\n a**b\nend\n{expression}"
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
        r#"i8 = 8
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
println((3.75 as i8 as f64).to_s())
def convert(value) -> i8
  value as i8
end
println(convert(12.9))
def effect()
  println('once')
  12.9
end
println(effect() as i16)
def consume(a, b, c, d, e, f, g, h, i, j)
  null
end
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
println(((1e308 * 1e308) as f32).to_s())
var infinity = 1e308 * 1e308
println((infinity - infinity) as f32)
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
        "println('hello' as i8)",
        "println(true as i8)",
        "println(null as i8)",
        "println(1 as string)",
        "println(1 as any)",
        "println(1 as Missing)",
        "class A\nend\nprintln(A.new() as i8)",
        "println(1 as)",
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
        let program = format!("def convert(value)\n value as i8\nend\n{expression}");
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
        "nil = 'ordinary identifier'\nprintln(nil)\nprintln(null)\n",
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
        r#"println(true)
println(false)
println(true.to_s())
println(false.to_s())
var enabled = true
enabled = false
println(enabled)
println('values: '.concat(true, ',', false))
class Switch
  var enabled = true
end
println(Switch.new().enabled)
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
        r#"println(1.)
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
println((1).to_s())
println(1i8.to_s())
println(1.0.to_s())
println(1f32.to_s())
println(1..to_s())
var value = 1.0
saved = value
value = -3.25f32
println(value.to_s())
println('values: '.concat(saved, ',', value, ',', 2))
value = 'changed'
println(saved)
value = 7
println(value.to_s())
value = 2.5
println(value.to_s())
var unused = 3.4028235e38f32
unused = 1.7976931348623157e308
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
        ("println(1.to_s())", "use parentheses"),
        (
            "println(1e+_)",
            "expected digits in floating-point exponent",
        ),
        ("println(1e9999)", "outside the range of f64"),
        ("println(1e39f32)", "outside the range of f32"),
        ("println(1.0f16)", "unsupported floating-point suffix"),
    ] {
        fs::write(&source, program).unwrap();
        let output = compiler().arg(&source).output().unwrap();
        assert!(!output.status.success(), "{program}");
        let stderr = String::from_utf8(output.stderr).unwrap();
        assert!(stderr.contains("invalid_float.bls:1:"), "{stderr}");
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
        r#"        var original = 'hello'
alias = original
var result = original.concat(', ', '世界', ' ', 42, -5, '!')
println(result)
println(original)
println(alias)
println('empty'.concat())
println(''.concat('', 0, ''))
println('x'.concat('y'.concat('z', 1), (-2).to_s(),))
println('x'.concat(
    "\n", # control characters and a UTF-8 argument
    '😀', "\0", 9_223_372_036_854_775_807
))
println('chain'.concat().concat(7))
println((123).to_s().concat('!', 0))
println((-9_223_372_036_854_775_808).to_s())
original = original.concat(original)
println(original)
println(alias)
saved = result
result = 99
println(saved.concat(result))
'discarded'.concat(' value')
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
fn reports_invalid_method_calls_before_rustc() {
    let dir = TestDir::new();
    let source = dir.path("methods.bls");
    for (program, expected) in [
        (
            "println((1).concat('x'))",
            "undefined method 'concat' for integer",
        ),
        (
            "println('x'.missing())",
            "undefined method 'missing' for string",
        ),
        ("println((1).to_s(1))", "takes no arguments"),
        (
            "println('x'.concat(unknown))",
            "undefined variable 'unknown'",
        ),
    ] {
        fs::write(&source, program).unwrap();
        let output = compiler().arg(&source).output().unwrap();
        assert!(!output.status.success(), "{program}");
        let stderr = String::from_utf8(output.stderr).unwrap();
        assert!(stderr.contains("methods.bls:1:"), "{stderr}");
        assert!(stderr.contains(expected), "{stderr}");
        assert!(!dir.path("methods").exists());
    }
}

#[test]
fn rejects_invalid_numbers_and_undefined_variables_before_rustc() {
    let dir = TestDir::new();
    let source = dir.path("invalid.bls");
    for (program, expected) in [
        ("println(1__2)", "underscores must appear singly"),
        ("println(9223372036854775808)", "64-bit signed range"),
        ("println(-9223372036854775809)", "64-bit signed range"),
        ("println(18446744073709551616u)", "64-bit unsigned range"),
        ("println(128i8)", "range of i8"),
        ("println(-0u)", "cannot be negative"),
        ("println(1i128)", "unsupported integer suffix"),
        ("x = missing", "undefined variable 'missing'"),
    ] {
        fs::write(&source, program).unwrap();
        let output = compiler().arg(&source).output().unwrap();
        assert!(!output.status.success(), "{program}");
        let stderr = String::from_utf8(output.stderr).unwrap();
        assert!(stderr.contains("invalid.bls:1:"), "{stderr}");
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
    assert_eq!(
        String::from_utf8(generated.stdout).unwrap(),
        "fn main() {\n    println!(\"{}\", String::from(\"Hello world!\"));\n}\n"
    );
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
fn reports_source_and_command_line_errors() {
    let dir = TestDir::new();
    let source = dir.path("broken.bls");
    fs::write(&source, "\nprintln(\"\\xff\")").unwrap();
    let output = compiler().arg(&source).output().unwrap();
    assert!(!output.status.success());
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(stderr.contains("broken.bls:2:"), "{stderr}");
    assert!(stderr.contains("not valid UTF-8"), "{stderr}");
    assert!(!dir.path("broken").exists());

    fs::write(&source, "println('safe')").unwrap();
    let output = compiler()
        .arg("-o")
        .arg(&source)
        .arg(&source)
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert_eq!(fs::read_to_string(&source).unwrap(), "println('safe')");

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
        assert_eq!(fs::read_to_string(&source).unwrap(), "println('safe')");
    }

    fs::write(&source, [0xff]).unwrap();
    let output = compiler().arg(&source).output().unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("cannot read"));

    fs::write(&source, "println('safe')").unwrap();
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
