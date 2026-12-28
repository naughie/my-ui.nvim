use crate::Client;

use nvim_rpc_plugin::{self as rpc, Object, api};

use std::fmt;
use std::io::{self, Write as _};

pub type Result<T = ()> = std::result::Result<T, Error>;

#[derive(Debug)]
pub enum Error {
    Rpc(rpc::Error),
    Invalid(&'static str),
    Io(io::Error),
    Closed,
}

impl From<rpc::Error> for Error {
    fn from(e: rpc::Error) -> Self {
        Self::Rpc(e)
    }
}

impl From<rpc::DecodeError> for Error {
    fn from(e: rpc::DecodeError) -> Self {
        Self::Rpc(rpc::Error::Decode(e))
    }
}

impl From<io::Error> for Error {
    fn from(e: io::Error) -> Self {
        Self::Io(e)
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Rpc(e) => e.fmt(f),
            Self::Invalid(msg) => f.write_str(msg),
            Self::Io(e) => e.fmt(f),
            Self::Closed => f.write_str("The target window has closed"),
        }
    }
}

fn message(operation: &str, error: Error) -> Option<String> {
    match error {
        Error::Closed => None,
        Error::Rpc(rpc::Error::Remote(Object::Array(mut args))) => {
            let Some(Object::Str(msg)) = args.nth(1) else {
                return Some(format!("{operation}: Neovim rejected the call"));
            };
            Some(format!(
                "{operation}: {}",
                String::from_utf8_lossy(msg.as_slice())
            ))
        }
        error => Some(format!("{operation}: {error}")),
    }
}

pub async fn report(nvim: &Client, operation: &str, result: Result) {
    let Some(msg) = result.err().and_then(|error| message(operation, error)) else {
        return;
    };

    if let Err(e) = nvim
        .notify::<api::NvimExecLua>(("vim.notify(..., vim.log.levels.ERROR)", (msg,)))
        .await
    {
        let _ = writeln!(io::stderr().lock(), "Could not report {operation}: {e}");
    }
}
