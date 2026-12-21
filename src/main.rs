use std::env;
use std::ffi::OsString;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::{self, Command, Stdio};

const USAGE: &str = "Usage: bloodstone [--emit-rust | -o OUTPUT] SOURCE.bls";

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
