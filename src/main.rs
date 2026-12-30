use std::env;
use std::ffi::OsString;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::{self, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};

const USAGE: &str = "Usage: bloodstone [--emit-rust | -o OUTPUT] SOURCE.bls";
const JIFF_MARKER: &str = "// bloodstone: requires jiff 1.1.1\n";
const GRAPHEME_MARKER: &str = "// bloodstone: requires unicode-segmentation 1.12.0\n";

fn main() {
    if let Err(error) = run(env::args_os().skip(1)) {
        eprintln!("bloodstone: {error}");
        process::exit(1);
    }
}

fn run(args: impl Iterator<Item = OsString>) -> Result<(), String> {
    let mut source = None;
    let mut output = None;
    let mut emit_rust = false;
    let mut args = args;
    while let Some(arg) = args.next() {
        if arg == "--help" || arg == "-h" {
            println!("{USAGE}");
            return Ok(());
        } else if arg == "--emit-rust" {
            emit_rust = true;
        } else if arg == "-o" {
            if output.is_some() {
                return Err(format!("output specified more than once\n{USAGE}"));
            }
            output = Some(PathBuf::from(
                args.next()
                    .ok_or_else(|| format!("missing output path\n{USAGE}"))?,
            ));
        } else if arg.to_string_lossy().starts_with('-') {
            return Err(format!(
                "unknown option: {}\n{USAGE}",
                arg.to_string_lossy()
            ));
        } else if source.replace(PathBuf::from(arg)).is_some() {
            return Err(format!("only one source file is supported\n{USAGE}"));
        }
    }
    let source = source.ok_or_else(|| format!("missing source file\n{USAGE}"))?;
    if source
        .extension()
        .is_none_or(|extension| extension != "bls")
    {
        return Err("source file must have the .bls extension".into());
    }
    if emit_rust && output.is_some() {
        return Err("--emit-rust and -o cannot be used together".into());
    }

    let text = fs::read_to_string(&source)
        .map_err(|error| format!("cannot read {}: {error}", source.display()))?;
    let rust =
        bloodstone::compile(&text).map_err(|error| format!("{}:{error}", source.display()))?;
    if emit_rust {
        io::stdout()
            .write_all(rust.as_bytes())
            .map_err(|error| format!("cannot write Rust output: {error}"))?;
        return Ok(());
    }

    let output = output.unwrap_or_else(|| source.with_extension(""));
    if same_file(&source, &output) {
        return Err("output path must not be the source file".into());
    }
    if requires(&rust, JIFF_MARKER) || requires(&rust, GRAPHEME_MARKER) {
        return compile_with_cargo(&rust, &output);
    }
    let mut child = Command::new("rustc")
        .args(["--edition=2021", "--crate-name", "bloodstone_program", "-o"])
        .arg(&output)
        .arg("-")
        .stdin(Stdio::piped())
        .spawn()
        .map_err(|error| format!("cannot start rustc: {error}"))?;
    let write_result = child
        .stdin
        .take()
        .expect("piped stdin must be available")
        .write_all(rust.as_bytes());
    let status = child
        .wait()
        .map_err(|error| format!("cannot wait for rustc: {error}"))?;
    write_result.map_err(|error| format!("cannot send Rust source to rustc: {error}"))?;
    if !status.success() {
        return Err(format!("rustc failed with {status}"));
    }
    Ok(())
}

fn compile_with_cargo(rust: &str, output: &Path) -> Result<(), String> {
    let project = TemporaryProject::new()?;
    let manifest = project.0.join("Cargo.toml");
    let source = project.0.join("main.rs");
    let mut cargo_manifest = String::from(
        "[package]\nname = \"bloodstone_program\"\nversion = \"0.0.0\"\nedition = \"2021\"\n\
         [[bin]]\nname = \"bloodstone_program\"\npath = \"main.rs\"\n\
         [dependencies]\n",
    );
    if requires(rust, JIFF_MARKER) {
        cargo_manifest.push_str(
            "jiff = { version = \"=1.1.1\", default-features = false, features = [\"std\"] }\n",
        );
    }
    if requires(rust, GRAPHEME_MARKER) {
        cargo_manifest.push_str("unicode-segmentation = \"=1.12.0\"\n");
    }
    fs::write(&manifest, cargo_manifest)
        .map_err(|error| format!("cannot write Cargo manifest: {error}"))?;
    fs::write(source, rust).map_err(|error| format!("cannot write Rust source: {error}"))?;
    let target = project.0.join("target");
    let status = Command::new("cargo")
        .args(["build", "--quiet", "--manifest-path"])
        .arg(&manifest)
        .arg("--target-dir")
        .arg(&target)
        .status()
        .map_err(|error| format!("cannot start cargo: {error}"))?;
    if !status.success() {
        return Err(format!("cargo failed with {status}"));
    }
    let executable = target
        .join("debug")
        .join(format!("bloodstone_program{}", env::consts::EXE_SUFFIX));
    fs::copy(&executable, output)
        .map_err(|error| format!("cannot write {}: {error}", output.display()))?;
    Ok(())
}

fn requires(rust: &str, marker: &str) -> bool {
    rust.lines()
        .take_while(|line| line.starts_with("// bloodstone: requires "))
        .any(|line| line == marker.trim_end())
}

struct TemporaryProject(PathBuf);

impl TemporaryProject {
    fn new() -> Result<Self, String> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        for _ in 0..1000 {
            let path = env::temp_dir().join(format!(
                "bloodstone-cargo-{}-{}",
                process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            match fs::create_dir(&path) {
                Ok(()) => return Ok(Self(path)),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(format!("cannot create temporary project: {error}")),
            }
        }
        Err("cannot create temporary project: no available directory".into())
    }
}

impl Drop for TemporaryProject {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn same_file(source: &Path, output: &Path) -> bool {
    let same_path = source == output
        || matches!(
            (fs::canonicalize(source), fs::canonicalize(output)),
            (Ok(source), Ok(output)) if source == output
        );
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        same_path
            || matches!(
                (fs::metadata(source), fs::metadata(output)),
                (Ok(source), Ok(output))
                    if source.dev() == output.dev() && source.ino() == output.ino()
            )
    }
    #[cfg(not(unix))]
    {
        same_path
    }
}
