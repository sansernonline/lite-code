//! How an argument list becomes a child process. `cmd` does not read the `\"` that Rust's quoting
//! adds, so a command line goes to it as typed: what runs is exactly what the user approved.
use std::io;
use std::process::Command;

const CMD_LINE: [&str; 4] = ["cmd", "/D", "/S", "/C"];

/// The argument list that runs `line` in the platform's shell.
pub fn shell_argv(line: &str) -> Vec<String> {
    let shell: &[&str] = if cfg!(windows) {
        &CMD_LINE
    } else {
        &["sh", "-c"]
    };
    shell
        .iter()
        .copied()
        .chain([line])
        .map(String::from)
        .collect()
}

pub fn command_of(argv: &[String]) -> io::Result<Command> {
    let (program, args) = argv.split_first().ok_or(io::ErrorKind::InvalidInput)?;
    let mut child = Command::new(program);
    #[cfg(windows)]
    if let [head @ .., line] = argv {
        if head == CMD_LINE {
            use std::os::windows::process::CommandExt;
            // `/S` drops exactly the outer pair of quotes and keeps the rest as it is.
            child
                .args(&args[..args.len() - 1])
                .raw_arg(format!("\"{line}\""));
            return Ok(child);
        }
    }
    child.args(args);
    Ok(child)
}
