mod stack;
pub use stack::Event;
use stack::{Close, Effect, Entry, Layers, State};

use crate::layout::tick_marks;
use crate::{Border, Client, Error, Geometry, Result};

use glocal_states::{Buffer, Tabpage, Tabs, Window};

use nvim_rpc_plugin::mp::encode::primitive::Array as Values;
use nvim_rpc_plugin::{Array, FromParams as _, Object, api};
use tokio::sync::Mutex;

use std::sync::LazyLock;

#[derive(Clone, Copy, Debug)]
pub struct Panel {
    pub win: Window,
    pub buf: Buffer,
}

#[derive(Default)]
pub struct Options {
    pub companion: bool,
    pub close_pair: bool,
    pub hide_cursor: bool,
    pub persist: bool,
    pub reuse: Option<Buffer>,
}

#[derive(Clone, Copy)]
pub struct Ui {
    pub plugin: &'static str,
    pub tab: Tabpage,
}

// A single RPC process serves all plugins. Only window identities and focus
// order cross plugin boundaries. No registry guard is held during a call.
static TABS: LazyLock<Mutex<Tabs<State>>> = LazyLock::new(Mutex::default);

impl Ui {
    pub async fn panel(self, companion: bool) -> Option<Panel> {
        TABS.lock()
            .await
            .get(self.tab)?
            .active(self.plugin, companion)
            .map(|e| e.panel)
    }

    pub async fn focus(self, nvim: &Client, companion: bool) -> Result {
        if let Some(panel) = self.panel(companion).await {
            focus(nvim, self.tab, panel.win).await?;
        }
        Ok(())
    }

    pub async fn show(
        self,
        nvim: &Client,
        role: &str,
        border: &Border,
        geom: Geometry,
        opts: Options,
    ) -> Result<Panel> {
        let (existing, zindex) = {
            let tabs = TABS.lock().await;
            let state = tabs.get(self.tab);
            let existing = state.and_then(|s| s.active(self.plugin, opts.companion));
            (existing, stack::frame_zindex(state.map_or(0, State::len)))
        };
        if let Some(entry) = existing {
            focus(nvim, self.tab, entry.panel.win).await?;
            return Ok(entry.panel);
        }

        let frame = border.frame(geom)?;
        let args: Array = nvim
            .request::<api::NvimExecLua, _>((
                "return require('my-ui.native').open(...)",
                (
                    self.tab.id(),
                    self.plugin,
                    role,
                    geom.args(),
                    frame.outer.args(),
                    opts.reuse.unwrap_or_default().id(),
                    if opts.persist { "hide" } else { "wipe" },
                    opts.hide_cursor,
                    &border.normal,
                    &border.focus,
                    zindex,
                    Values(frame.lines),
                    Values(frame.ranges),
                    Values(tick_marks(frame.ticks)),
                ),
            ))
            .await?;

        if args.remaining_len() == 0 {
            return Err(Error::Closed);
        }
        let (win, buf, bg_win, bg_buf, old) =
            <(Window, Buffer, Window, Buffer, Window)>::from_params(args)?;
        let panel = Panel { win, buf };
        let bg = Panel {
            win: bg_win,
            buf: bg_buf,
        };
        let entry = Entry {
            plugin: self.plugin,
            companion: opts.companion,
            close_pair: opts.close_pair,
            panel,
            bg,
            ticks: frame.ticks,
        };

        TABS.lock().await.get_or_default(self.tab).push(entry, old);
        Ok(panel)
    }

    pub async fn close(self, nvim: &Client, companion: bool) -> Result {
        let plan = TABS
            .lock()
            .await
            .get_mut(self.tab)
            .and_then(|state| state.remove(self.plugin, companion));

        if let Some(plan) = plan {
            close(nvim, self.tab, plan).await?;
        }
        Ok(())
    }
}

async fn focus(nvim: &Client, tab: Tabpage, win: Window) -> Result {
    let ok: bool = nvim
        .request::<api::NvimExecLua, _>((
            "return require('my-ui.native').focus(...)",
            (tab.id(), win.id()),
        ))
        .await?;
    if ok { Ok(()) } else { Err(Error::Closed) }
}

async fn close(nvim: &Client, tab: Tabpage, plan: Close) -> Result {
    let wins = Values(
        plan.entries
            .into_iter()
            .rev()
            .map(|e| (e.panel.win.id(), e.bg.win.id())),
    );
    nvim.request::<api::NvimExecLua, Object>((
        "return require('my-ui.native').close(...)",
        (
            tab.id(),
            wins,
            plan.target.unwrap_or_default().id(),
            Values(plan.layers),
        ),
    ))
    .await?;
    Ok(())
}

pub async fn close_all(nvim: &Client, tab: Tabpage) -> Result {
    Event::CloseAll(tab).apply(nvim).await
}

async fn decorate(nvim: &Client, entry: Entry, active: bool, layers: Layers) -> Result {
    let marks = tick_marks(entry.ticks);
    let ticks = if active { marks.as_slice() } else { &[] };

    nvim.request::<api::NvimExecLua, Object>((
        "return require('my-ui.native').decorate(...)",
        (
            entry.bg.win.id(),
            entry.bg.buf.id(),
            active,
            entry.plugin,
            Values(layers),
            Values(ticks.iter().copied()),
        ),
    ))
    .await?;
    Ok(())
}

impl Event {
    pub async fn apply(self, nvim: &Client) -> Result {
        let effect = {
            let mut tabs = TABS.lock().await;
            stack::transition(&mut tabs, self)
        };

        match effect {
            Some(Effect::Focus(tab, win)) => focus(nvim, tab, win).await,
            Some(Effect::Decorate {
                entry,
                active,
                layers,
            }) => decorate(nvim, entry, active, layers).await,
            Some(Effect::Close(tab, plan)) => close(nvim, tab, plan).await,
            None => Ok(()),
        }
    }
}
