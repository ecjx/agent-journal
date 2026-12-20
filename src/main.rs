use std::ffi::OsString;
use std::io::ErrorKind;
use std::path::Path;
use std::process::ExitCode;

use agent_journal::tools;

fn main() -> ExitCode {
    let args: Vec<OsString> = std::env::args_os().collect();
    // One binary serves all three tools, so git stores each OS's build once.
    let tool = args
        .first()
        .and_then(|program| Path::new(program).file_stem())
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_default();
    let result = match tool.as_str() {
        "journal" => tools::journal::run(args),
        "read" => tools::read::run(args),
        "search" => tools::search::run(args),
        _ => Err(anyhow::anyhow!(
            "this binary runs as `journal`, `read` or `search`, not `{tool}`"
        )),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) if is_broken_pipe(&error) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{tool}: {error:#}");
            ExitCode::FAILURE
        }
    }
}

/// Output cut short by a reader such as `head` is not a failure.
fn is_broken_pipe(error: &anyhow::Error) -> bool {
    error
        .downcast_ref::<std::io::Error>()
        .is_some_and(|io_error| io_error.kind() == ErrorKind::BrokenPipe)
}
