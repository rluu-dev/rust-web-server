use fern::Dispatch;
use fern::colors::{Color, ColoredLevelConfig};
use std::error::Error;

const DEFAULT_LOG_FILE: &str = "app.log";

use crate::config::LogDestination;

// level_from_verbosity gets the logging level based on
// the verbosity count passed in.
fn level_from_verbosity(v: u8) -> log::LevelFilter {
    match v {
        0 => log::LevelFilter::Info,
        1 => log::LevelFilter::Debug,
        _ => log::LevelFilter::Trace,
    }
}

// default_color_config returns a default color config
// for each log level.
fn default_color_config() -> ColoredLevelConfig {
    ColoredLevelConfig::new()
        .trace(Color::Blue)
        .debug(Color::Magenta)
        .info(Color::Green)
        .warn(Color::Yellow)
        .error(Color::Red)
}

// setup_app_logger constructs an app logger based on the
// configurations a user wants to specify.
pub fn setup_app_logger(
    verbosity: u8,
    log_dest: LogDestination,
    log_file: &str,
) -> Result<(), Box<dyn Error>> {
    // Setup colored portion.
    let colors_config = default_color_config();
    let verbosity_config = level_from_verbosity(verbosity);

    // Build the base dispatch
    let base_dispatch =
        Dispatch::new()
            .level(verbosity_config)
            .format(move |out, message, record| {
                out.finish(format_args!(
                    "[{} {} {}] {}",
                    humantime::format_rfc3339_seconds(std::time::SystemTime::now()),
                    colors_config.color(record.level()),
                    record.target(),
                    message
                ))
            });

    // Build the final logger by consuming the base dispatch
    let logger = match log_dest {
        LogDestination::Stdout => base_dispatch.chain(std::io::stdout()),
        LogDestination::Stderr => base_dispatch.chain(std::io::stderr()),
        LogDestination::File => {
            let mut final_log_file : String = log_file.into();
            if log_file.is_empty() {
                final_log_file = DEFAULT_LOG_FILE.into();
            }
            base_dispatch.chain(fern::log_file(final_log_file)?)
        },
    };
    logger.apply()?;

    Ok(())
}
