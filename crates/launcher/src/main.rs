#![cfg_attr(windows, windows_subsystem = "windows")]
use delivery::{Library, Result};
use std::process::ExitCode;
fn main() -> ExitCode {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let automated = args.first().is_some_and(|s| s == "--away");
    let run = || -> Result<()> {
        match args.as_slice() {
            [] => launcher::shell::run(Library::standard(None)?, None, None),
            [input] => launcher::shell::run(Library::standard(None)?, Some(input.clone()), None),
            [flag, value] if flag == "--open" => {
                launcher::shell::run(Library::standard(None)?, Some(value.clone()), None)
            }
            [flag, folder, width, height, seconds] if flag == "--away" => launcher::shell::run(
                Library::standard(Some(folder.into()))?,
                None,
                Some((width.parse()?, height.parse()?, seconds.parse()?)),
            ),
            _ => Err("Open one .rbix file or invitation at a time.".into()),
        }
    };
    if let Err(e) = run() {
        if !automated {
            window::tool::alarm("Rubrix Launcher", &e.to_string());
        }
        eprintln!("{e}");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}
