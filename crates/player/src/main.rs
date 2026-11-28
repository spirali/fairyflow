//! `fairyflow-player <package> [--twin] [--scene N] [--segment N]`: the player on its own, for a
//! computer without Python.

use std::path::PathBuf;
use std::process::ExitCode;

const USAGE: &str = "usage: fairyflow-player <package> [--twin] [--scene N] [--segment N]";

struct Arguments {
    package: PathBuf,
    twin: bool,
    scene: Option<i64>,
    segment: Option<i64>,
}

/// The number of the option `name`, written as `name=N` or `name N`. Whether it is in range is
/// known once the package is read.
fn number(
    name: &str,
    option: &str,
    given: &mut impl Iterator<Item = std::ffi::OsString>,
) -> Result<i64, String> {
    let value = match option.split_once('=') {
        Some((_, value)) => value.to_string(),
        None => given
            .next()
            .ok_or_else(|| format!("{name} needs a number"))?
            .to_string_lossy()
            .into_owned(),
    };
    value
        .parse()
        .map_err(|_| format!("{name} needs a number, got {value}"))
}

/// The arguments, or what is wrong with them. `None` asks for the help.
fn parse(mut given: impl Iterator<Item = std::ffi::OsString>) -> Result<Option<Arguments>, String> {
    let mut package = None;
    let mut twin = false;
    let mut scene = None;
    let mut segment = None;
    while let Some(argument) = given.next() {
        match argument.to_str() {
            Some("--help" | "-h") => return Ok(None),
            Some("--twin") => twin = true,
            Some(option) if option == "--scene" || option.starts_with("--scene=") => {
                scene = Some(number("--scene", option, &mut given)?);
            }
            Some(option) if option == "--segment" || option.starts_with("--segment=") => {
                segment = Some(number("--segment", option, &mut given)?);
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
        segment,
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
    let Arguments {
        package,
        twin,
        scene,
        segment,
    } = arguments;
    match fairyflow_player::run(&package, twin, scene, segment) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("fairyflow-player: {error}");
            ExitCode::from(error.exit_code() as u8)
        }
    }
}
