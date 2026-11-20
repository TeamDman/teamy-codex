use eyre::Context;
use eyre::Result;
use eyre::bail;
use std::ffi::OsString;

#[derive(Debug, Default, PartialEq)]
pub struct TrayOptions {
    pub port: Option<u16>,
    pub events_file: Option<String>,
    pub log_file: Option<String>,
}

impl TrayOptions {
    /// Parse the explicit tray executable's small argument surface.
    /// # Errors
    /// Returns an error for unknown, repeated, missing or non-Unicode arguments.
    pub fn parse(args: impl IntoIterator<Item = OsString>) -> Result<Self> {
        let mut result = Self::default();
        let mut args = args.into_iter();
        while let Some(arg) = args.next() {
            let arg = arg
                .into_string()
                .map_err(|_argument| eyre::eyre!("tray argument is not Unicode"))?;
            let value = args
                .next()
                .ok_or_else(|| eyre::eyre!("missing value for {arg}"))?
                .into_string()
                .map_err(|_value| eyre::eyre!("tray argument value is not Unicode"))?;
            match arg.as_str() {
                "--port" if result.port.is_none() => {
                    result.port = Some(value.parse().wrap_err("invalid port")?);
                }
                "--events-file" if result.events_file.is_none() => result.events_file = Some(value),
                "--log-file" if result.log_file.is_none() => result.log_file = Some(value),
                _ => {
                    bail!("unknown or repeated tray option: {arg}");
                }
            }
        }
        Ok(result)
    }
}
