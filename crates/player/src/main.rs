//! `fairyflow-player <package> [--twin] [--scene N]`: the player on its own, for a computer without
//! Python.

use std::path::PathBuf;
use std::process::ExitCode;

const USAGE: &str = "usage: fairyflow-player <package> [--twin] [--scene N]";

struct Arguments {
    package: PathBuf,
    twin: bool,
    scene: Option<i64>,
}

/// The arguments, or what is wrong with them. `None` asks for the help.
fn parse(mut given: impl Iterator<Item = std::ffi::OsString>) -> Result<Option<Arguments>, String> {
    let mut package = None;
    let mut twin = false;
    let mut scene = None;
    while let Some(argument) = given.next() {
        match argument.to_str() {
            Some("--help" | "-h") => return Ok(None),
            Some("--twin") => twin = true,
            Some(option) if option == "--scene" || option.starts_with("--scene=") => {
                let value = match option.strip_prefix("--scene=") {
                    Some(value) => value.to_string(),
                    None => given
                        .next()
                        .ok_or("--scene needs a number")?
                        .to_string_lossy()
                        .into_owned(),
                };
                // Whether it is in range is known once the package is read.
                let number = value
                    .parse()
                    .map_err(|_| format!("--scene needs a number, got {value}"))?;
                scene = Some(number);
            }
            Some(option) if option.starts_with('-') => {
                return Err(format!("unknown option {option}"));
            }
            _ if package.is_none() => package = Some(PathBuf::from(argument)),
            _ => return Err("only one package can be played".to_string()),
        }
    }
    let package = package.ok_or("which package?")?;
    Ok(Some(Arguments {
        package,
        twin,
        scene,
    }))
}

fn main() -> ExitCode {
    let arguments = match parse(std::env::args_os().skip(1)) {
        Ok(Some(arguments)) => arguments,
        Ok(None) => {
            println!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        Err(message) => {
            eprintln!("fairyflow-player: {message}\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    match fairyflow_player::run(&arguments.package, arguments.twin, arguments.scene) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("fairyflow-player: {error}");
            ExitCode::from(error.exit_code() as u8)
        }
    }
}
