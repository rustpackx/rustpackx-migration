use std::fmt;
use std::io::{self, Write};
use std::sync::{Mutex, PoisonError};

use crate::{Error, Result};

/// Where the SQL goes that does not run.
pub(crate) struct DryRun(Mutex<Box<dyn Write + Send>>);

impl DryRun {
    pub(crate) fn new(output: impl Write + Send + 'static) -> Self {
        Self(Mutex::new(Box::new(output)))
    }

    pub(crate) fn comment(&self, text: &str) -> Result<()> {
        self.write(format_args!("-- {text}\n"))
    }

    pub(crate) fn statement(&self, sql: &str) -> Result<()> {
        self.write(format_args!("{sql};\n"))
    }

    fn write(&self, text: fmt::Arguments<'_>) -> Result<()> {
        let mut output = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let written: io::Result<()> = output.write_fmt(text).and_then(|()| output.flush());
        written.map_err(Error::DryRun)
    }
}

impl fmt::Debug for DryRun {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DryRun").finish_non_exhaustive()
    }
}
