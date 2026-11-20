use std::io::BufRead;
use std::io::Write;

pub(crate) type AppServerProtocolIo = (Box<dyn BufRead + Send>, Box<dyn Write + Send>);
