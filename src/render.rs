use crate::{Client, Error, Panel, Result};

use nvim_rpc_plugin::{Buffer, Window, api, mp::encode::primitive::ArrayIter};

use std::borrow::Cow;
use std::ops::Range;

struct Text {
    row: usize,
    col: usize,
    chunks: Range<usize>,
    position: &'static str,
    id: usize,
}

/// Rows and columns are zero-based. Columns count bytes in the buffer.
#[derive(Default)]
pub struct Document<'a> {
    pub lines: Vec<Cow<'a, str>>,
    ranges: Vec<(usize, usize, usize, usize, &'a str)>,
    text: Vec<Text>,
    chunks: Vec<(Cow<'a, str>, &'a str)>,
    selection: Option<(usize, usize, usize, &'a str)>,
    below: Vec<(usize, Cow<'a, str>, &'a str)>,
}

impl<'a> Document<'a> {
    pub fn push(&mut self, text: impl Into<Cow<'a, str>>) -> usize {
        let row = self.lines.len();
        self.lines.push(text.into());
        row
    }

    pub fn highlight(&mut self, row: usize, cols: Range<usize>, group: &'a str) {
        if !cols.is_empty() {
            self.ranges.push((row, cols.start, row, cols.end, group));
        }
    }

    /// Extends the background of each row through the right edge of the window.
    pub fn highlight_lines(&mut self, rows: Range<usize>, group: &'a str) {
        if !rows.is_empty() {
            self.ranges.push((rows.start, 0, rows.end, 0, group));
        }
    }

    pub fn text(
        &mut self,
        row: usize,
        col: usize,
        text: impl Into<Cow<'a, str>>,
        group: &'a str,
        pos: &'static str,
    ) {
        let start = self.chunks.len();
        self.chunks.push((text.into(), group));
        self.text.push(Text {
            row,
            col,
            chunks: start..self.chunks.len(),
            position: pos,
            id: 0,
        });
    }

    pub fn numbered(&mut self, row: usize, text: &'a str, group: &'a str, id: usize) {
        self.prefix(row, id, [(text, group)]);
    }

    /// Draws ordered chunks in one inline mark. Reuse the ID to update the whole prefix.
    pub fn prefix(
        &mut self,
        row: usize,
        id: usize,
        chunks: impl IntoIterator<Item = (&'a str, &'a str)>,
    ) {
        let start = self.chunks.len();
        self.chunks.extend(
            chunks
                .into_iter()
                .map(|(s, group)| (Cow::Borrowed(s), group)),
        );
        self.text.push(Text {
            row,
            col: 0,
            chunks: start..self.chunks.len(),
            position: "inline",
            id,
        });
    }

    pub fn select(&mut self, row: usize, range: Range<usize>, group: &'a str) {
        self.selection = Some((row, range.start, range.end, group));
    }

    pub fn below(&mut self, row: usize, text: impl Into<Cow<'a, str>>, group: &'a str) {
        self.below.push((row, text.into(), group));
    }

    /// Replaces the lines and decorations in one Neovim event-loop turn.
    pub async fn draw(&self, nvim: &Client, panel: Panel, editable: bool) -> Result {
        self.apply(nvim, panel.buf, Some(panel.win), editable, true)
            .await
    }

    /// Replaces the contents of a persistent buffer, even while its panel is hidden.
    pub async fn draw_buffer(&self, nvim: &Client, buf: Buffer, editable: bool) -> Result {
        self.apply(nvim, buf, None, editable, true).await
    }

    /// Changes only the decorations with the supplied IDs.
    pub async fn update(&self, nvim: &Client, panel: Panel) -> Result {
        self.apply(nvim, panel.buf, Some(panel.win), false, false)
            .await
    }

    async fn apply(
        &self,
        nvim: &Client,
        buf: Buffer,
        win: Option<Window>,
        editable: bool,
        replace: bool,
    ) -> Result {
        let lines = ArrayIter(self.lines.iter().map(|s| s.as_ref()));
        let ranges = ArrayIter(self.ranges.iter().copied());
        let text = ArrayIter(self.text.iter().map(|t| {
            // Each range was recorded after appending its chunks. The list only grows.
            let chunks = &self.chunks[t.chunks.clone()];
            let chunks = ArrayIter(chunks.iter().map(|(s, group)| (s.as_ref(), *group)));
            (t.row, t.col, chunks, t.position, t.id)
        }));
        let below = ArrayIter(self.below.iter().map(|(r, s, g)| (*r, s.as_ref(), *g)));

        let ok: bool = nvim
            .request::<api::NvimExecLua, _>((
                "return require('my-ui.native').apply(...)",
                (
                    win.unwrap_or_default().id(),
                    buf.id(),
                    replace,
                    editable,
                    lines,
                    ranges,
                    text,
                    below,
                    ArrayIter(self.selection.into_iter()),
                ),
            ))
            .await?;

        if !ok {
            return Err(Error::Closed);
        }
        Ok(())
    }
}
