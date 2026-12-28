use my_ui::{Client, Error, Event, Result, report};
use nvim_router::prelude::rpc::{Buffer, Tabpage, Window};
use nvim_router::prelude::{Array, FromParams as _, NeovimHandler, Nil};

use tokio::io::Stdout;

#[derive(Default)]
pub struct Handler {}

fn decode(name: &str, args: Array) -> Result<Event> {
    Ok(match name {
        "WinEnter" => {
            let (tab, win) = <(Tabpage, Window)>::from_params(args)?;
            Event::WinEnter { tab, win }
        }
        "WinLeave" => {
            let (tab, win, managed) = <(Tabpage, Window, bool)>::from_params(args)?;
            Event::WinLeave { tab, win, managed }
        }
        "WinClosed" => Event::WinClosed(<(Window,)>::from_params(args)?.0),
        "BufWipeout" => Event::BufWipeout(<(Buffer,)>::from_params(args)?.0),
        "TabClosed" => Event::TabClosed(<(Vec<Tabpage>,)>::from_params(args)?.0),
        "close_all" => Event::CloseAll(<(Tabpage,)>::from_params(args)?.0),
        "focus_on_last_active_ui" => Event::FocusPrevious(<(Tabpage,)>::from_params(args)?.0),
        "focus_on_last_active_win" => Event::FocusEditor(<(Tabpage,)>::from_params(args)?.0),
        _ => return Err(Error::Invalid("Unknown UI event")),
    })
}

impl NeovimHandler<Stdout> for Handler {
    type Response = std::result::Result<Nil, &'static str>;

    async fn handle_request(&self, _: &str, _: Array, _: Client) -> Self::Response {
        Err("Unknown request")
    }

    async fn handle_notify(&self, name: &str, args: Array, nvim: Client) {
        let result = match decode(name, args) {
            Ok(event) => event.apply(&nvim).await,
            Err(e) => Err(e),
        };

        if result.is_err() {
            report(&nvim, &format!("my-ui::{name}"), result).await;
        }
    }
}
