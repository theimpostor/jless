use std::fs::File;
use std::io;
use std::io::{IsTerminal, Read};
use std::path::Path;
use std::process::ExitCode;

use clap::Parser;
use termion::cursor::HideCursor;
use termion::input::MouseTerminal;
use termion::raw::IntoRawMode;
use termion::screen::IntoAlternateScreen;

mod app;
mod flatjson;
mod highlighting;
mod input;
mod jsonparser;
mod jsonstringunescaper;
mod jsontokenizer;
mod lineprinter;
mod options;
mod screenwriter;
mod search;
mod terminal;
mod truncatedstrview;
mod types;
mod viewer;
mod yamlparser;

use app::App;
use options::{DataFormat, Opt};

fn main() -> ExitCode {
    match run(Opt::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("{err}");
            ExitCode::FAILURE
        }
    }
}

fn run(opt: Opt) -> Result<(), Box<dyn std::error::Error>> {
    let (input, filename) =
        get_input_and_filename(&opt).map_err(|err| format!("Unable to get input: {err}"))?;
    let format = determine_data_format(opt.data_format(), &filename);

    if !io::stdout().is_terminal() && format == DataFormat::Yaml {
        // Preserve the original YAML text when piping to another command.
        print!("{input}");
        return Ok(());
    }

    let data = match format {
        DataFormat::Json => flatjson::parse_top_level_json(input),
        DataFormat::Yaml => flatjson::parse_top_level_yaml(input),
    }
    .map_err(|err| format!("Unable to parse input: {err}"))?;

    if !io::stdout().is_terminal() {
        print!("{}", data.pretty_printed());
        return Ok(());
    }

    let stdout = io::stdout().into_raw_mode()?.into_alternate_screen()?;
    let output = MouseTerminal::from(HideCursor::from(stdout));
    let mut app = App::new(&opt, data, filename, output)?;
    app.run(Box::new(input::get_input()?));
    Ok(())
}

fn get_input_and_filename(opt: &Opt) -> io::Result<(String, String)> {
    let mut input = String::new();
    if let Some(path) = opt.input.as_deref().filter(|path| *path != Path::new("-")) {
        File::open(path)?.read_to_string(&mut input)?;
        let filename = path.file_name().unwrap_or(path.as_os_str());
        return Ok((input, filename.to_string_lossy().into_owned()));
    }
    if opt.input.is_none() && io::stdin().is_terminal() {
        return Err(io::Error::other(
            "Missing filename (\"jless --help\" for help)",
        ));
    }
    io::stdin().read_to_string(&mut input)?;
    Ok((input, "STDIN".to_owned()))
}

fn determine_data_format(format: Option<DataFormat>, filename: &str) -> DataFormat {
    format.unwrap_or_else(|| {
        match std::path::Path::new(filename)
            .extension()
            .and_then(std::ffi::OsStr::to_str)
        {
            Some("yml") | Some("yaml") => DataFormat::Yaml,
            _ => DataFormat::Json,
        }
    })
}
