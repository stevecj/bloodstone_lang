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
value = 1_234
saved = value
value = "hello 😀"
println(value)
println(saved)
saved = value
value = -2
println(saved)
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
fn selects_integer_types_and_executes_all_widths() {
    let dir = TestDir::new();
    let source = dir.path("integer_types.bls");
    fs::write(
        &source,
        r#"value = 127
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
        "let _bloodstone_0 = 127i8;",
        "let _bloodstone_0 = 128i16;",
        "let _bloodstone_0 = -129i16;",
        "let _bloodstone_0 = 255u8;",
        "let _bloodstone_0 = 256u16;",
        "let _bloodstone_0 = 18446744073709551615u64;",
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
value = 1.0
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
unused = 3.4028235e38f32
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
        r#"original = 'hello'
alias = original
result = original.concat(', ', '世界', ' ', 42, -5, '!')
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
