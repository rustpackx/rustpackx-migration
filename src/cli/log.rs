//! Shows what the library, and the migrations and seeders of the user, log with `tracing`.

use std::fmt;
use std::fs::OpenOptions;
use std::io::{self, Write};
use std::path::Path;
use std::sync::Arc;

use chrono::{Local, SecondsFormat};
use tracing::{Event, Level, Subscriber};
use tracing_subscriber::fmt::format::Writer;
use tracing_subscriber::fmt::writer::{BoxMakeWriter, MakeWriterExt};
use tracing_subscriber::fmt::{FmtContext, FormatEvent, FormatFields};
use tracing_subscriber::registry::LookupSpan;

use crate::config::Config;

/// Follows `log_level`, `log_output` and `log_file`. When the application has its own way to log,
/// that stays.
pub(super) fn start(config: &Config) {
    let level = match config.log_level.as_str() {
        "debug" => Level::DEBUG,
        "warn" => Level::WARN,
        "error" => Level::ERROR,
        _ => Level::INFO,
    };
    let subscriber = tracing_subscriber::fmt()
        .with_max_level(level)
        .with_ansi(false)
        .event_format(Line)
        .with_writer(output(config).with_filter(|metadata| {
            // SQLx also logs, such as every statement. That is not what a migration did.
            !metadata.target().starts_with("sqlx")
        }));
    _ = tracing::subscriber::set_global_default(subscriber.finish());
}

fn output(config: &Config) -> BoxMakeWriter {
    let console = BoxMakeWriter::new(io::stdout);
    if config.log_output == "console" {
        return console;
    }
    let path = Path::new(&config.log_file);
    match OpenOptions::new().create(true).append(true).open(path) {
        Ok(file) if config.log_output == "both" => BoxMakeWriter::new(console.and(Arc::new(file))),
        Ok(file) => BoxMakeWriter::new(Arc::new(file)),
        Err(error) => {
            _ = writeln!(
                io::stderr(),
                "WARNING: open log file {:?}: {error}; logging to the console instead",
                config.log_file
            );
            console
        }
    }
}

/// A line like that of the Go version: `2026-12-27T13:20:48+07:00 [INFO] Running seeder: Users`.
struct Line;

impl<S, N> FormatEvent<S, N> for Line
where
    S: Subscriber + for<'a> LookupSpan<'a>,
    N: for<'a> FormatFields<'a> + 'static,
{
    fn format_event(
        &self,
        context: &FmtContext<'_, S, N>,
        mut writer: Writer<'_>,
        event: &Event<'_>,
    ) -> fmt::Result {
        let time = Local::now().to_rfc3339_opts(SecondsFormat::Secs, true);
        write!(writer, "{time} [{}] ", event.metadata().level())?;
        context.format_fields(writer.by_ref(), event)?;
        writeln!(writer)
    }
}
