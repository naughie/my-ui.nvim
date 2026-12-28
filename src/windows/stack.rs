use crate::layout::Ticks;

use super::Panel;

use glocal_states::{Buffer, Tabpage, Tabs, Window};

use std::mem;

#[derive(Clone, Copy)]
pub(super) struct Entry {
    pub(super) plugin: &'static str,
    pub(super) companion: bool,
    pub(super) close_pair: bool,
    pub(super) panel: Panel,
    pub(super) bg: Panel,
    pub(super) ticks: Ticks,
}

#[derive(Default)]
pub(super) struct State {
    editor: Option<Window>,
    stack: Vec<Entry>,
}

// Each frame sits immediately below its contents. The first foreground
// uses Neovim's default float z-index of 50.
pub(super) fn frame_zindex(index: usize) -> usize {
    49usize.saturating_add(index.saturating_mul(2))
}

pub(super) type Layers = Vec<(i64, i64, usize)>;

impl State {
    pub(super) fn active(&self, plugin: &'static str, companion: bool) -> Option<Entry> {
        self.stack
            .iter()
            .find(|e| e.plugin == plugin && e.companion == companion)
            .copied()
    }

    fn previous(&self, plugin: &'static str) -> Option<Window> {
        self.stack
            .iter()
            .rev()
            .find(|e| e.plugin != plugin && !e.companion)
            .map(|e| e.panel.win)
            .or(self.editor)
    }

    fn layers_from(&self, first: usize) -> Layers {
        self.stack
            .iter()
            .enumerate()
            .skip(first)
            .map(|(i, e)| (e.bg.win.id(), e.panel.win.id(), frame_zindex(i)))
            .collect()
    }

    pub(super) fn remove(&mut self, plugin: &'static str, companion: bool) -> Option<Close> {
        let both = !companion || self.active(plugin, true).is_some_and(|e| e.close_pair);
        let remove = |e: &Entry| e.plugin == plugin && (both || e.companion);
        let first = self.stack.iter().position(remove)?;

        // position found first in this stack, so first.. is in bounds.
        let entries = self.stack.extract_if(first.., |e| remove(e)).collect();
        let target = self
            .active(plugin, false)
            .map(|entry| entry.panel.win)
            .or_else(|| self.previous(plugin));

        Some(Close {
            entries,
            layers: self.layers_from(first),
            target,
        })
    }

    fn closed(&mut self, matches: impl Fn(&Entry) -> bool) -> Option<Close> {
        let entry = self.stack.iter().find(|entry| matches(entry))?;
        let mut close = self.remove(entry.plugin, entry.companion)?;
        // Neovim has already selected a window after an external close.
        close.target = None;
        Some(close)
    }

    fn clear(&mut self) -> Close {
        Close {
            entries: mem::take(&mut self.stack),
            layers: Vec::new(),
            target: self.editor,
        }
    }

    pub(super) fn len(&self) -> usize {
        self.stack.len()
    }

    pub(super) fn push(&mut self, entry: Entry, old: Window) {
        if !self
            .stack
            .iter()
            .any(|e| e.panel.win == old || e.bg.win == old)
        {
            self.editor = Some(old);
        }
        self.stack.push(entry);
    }

    fn leave(&mut self, win: Window, managed: bool) -> Option<Entry> {
        let entry = self.stack.iter().find(|e| e.panel.win == win).copied();
        if !managed && entry.is_none() {
            self.editor = Some(win);
        }
        entry
    }

    fn enter(&mut self, win: Window) -> Option<(Entry, Layers)> {
        if let Some(&entry) = self.stack.last().filter(|e| e.panel.win == win) {
            return Some((entry, Vec::new()));
        }

        let idx = self.stack.iter().position(|e| e.panel.win == win)?;
        // position returned an index in this unchanged stack.
        let entry = self.stack.remove(idx);
        self.stack.push(entry);
        Some((entry, self.layers_from(idx)))
    }
}

/// Changes to the shared window stack and focus in Neovim.
pub enum Event {
    WinEnter {
        tab: Tabpage,
        win: Window,
    },
    WinLeave {
        tab: Tabpage,
        win: Window,
        managed: bool,
    },
    WinClosed(Window),
    BufWipeout(Buffer),
    TabClosed(Vec<Tabpage>),
    CloseAll(Tabpage),
    FocusPrevious(Tabpage),
    FocusEditor(Tabpage),
}

pub(super) struct Close {
    pub(super) entries: Vec<Entry>,
    pub(super) layers: Layers,
    pub(super) target: Option<Window>,
}

pub(super) enum Effect {
    Focus(Tabpage, Window),
    Decorate {
        entry: Entry,
        active: bool,
        layers: Layers,
    },
    Close(Tabpage, Close),
}

pub(super) fn transition(tabs: &mut Tabs<State>, event: Event) -> Option<Effect> {
    match event {
        Event::TabClosed(live) => {
            tabs.retain(|tab, _| live.contains(&tab));
            None
        }
        Event::CloseAll(tab) => Some(Effect::Close(tab, tabs.get_mut(tab)?.clear())),
        Event::FocusEditor(tab) => Some(Effect::Focus(tab, tabs.get(tab)?.editor?)),
        Event::FocusPrevious(tab) => {
            let state = tabs.get(tab)?;
            let plugin = state.stack.last()?.plugin;
            Some(Effect::Focus(tab, state.previous(plugin)?))
        }
        Event::WinEnter { tab, win } => {
            let (entry, layers) = tabs.get_mut(tab)?.enter(win)?;
            Some(Effect::Decorate {
                entry,
                active: true,
                layers,
            })
        }
        Event::WinLeave { tab, win, managed } => {
            let entry = tabs.get_or_default(tab).leave(win, managed)?;
            Some(Effect::Decorate {
                entry,
                active: false,
                layers: Vec::new(),
            })
        }
        Event::WinClosed(win) => tabs.iter_mut().find_map(|(tab, state)| {
            if state.editor == Some(win) {
                state.editor = None;
            }
            let close = state.closed(|e| e.panel.win == win || e.bg.win == win)?;
            Some(Effect::Close(tab, close))
        }),
        Event::BufWipeout(buf) => tabs.iter_mut().find_map(|(tab, state)| {
            let close = state.closed(|e| e.panel.buf == buf || e.bg.buf == buf)?;
            Some(Effect::Close(tab, close))
        }),
    }
}
