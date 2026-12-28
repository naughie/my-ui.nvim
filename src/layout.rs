use crate::{Client, Error, Result, UnicodeWidthStr};

use nvim_rpc_plugin::{Array, FromParams as _, api};

#[derive(Default)]
pub struct Border {
    pub(crate) normal: String,
    pub(crate) focus: String,
    horizontal: String,
    corner: String,
    left: Vec<String>,
    right: Vec<String>,
}

impl Border {
    pub fn decode(args: Array) -> Result<Self> {
        let (normal, focus, horizontal, corner, left, right) =
            <(String, String, String, String, Vec<String>, Vec<String>)>::from_params(args)?;

        if horizontal.width() == 0 || left.is_empty() || right.is_empty() {
            return Err(Error::Invalid("Empty border pattern"));
        }

        if left
            .iter()
            .chain(&right)
            .chain([&horizontal, &corner])
            .any(|s| s.contains(['\n', '\r']))
        {
            return Err(Error::Invalid("Border patterns must fit on one line"));
        }

        Ok(Self {
            normal,
            focus,
            horizontal,
            corner,
            left,
            right,
        })
    }

    fn outer_width(&self, width: usize) -> usize {
        let step = self.horizontal.width().max(1);
        let copies = (width.saturating_add(2) / step).saturating_add(1);
        copies
            .saturating_mul(step)
            .saturating_add(self.corner.width().saturating_mul(2))
    }

    pub(crate) fn frame(&self, geom: Geometry) -> Result<Frame> {
        let width = self.outer_width(geom.width);
        let height = geom.height.saturating_add(4);
        let outer = Geometry {
            width,
            height,
            row: geom.row.saturating_sub(2),
            col: geom
                .col
                .saturating_sub(width.saturating_sub(geom.width) / 2),
        };

        let mut lines = Vec::new();
        let mut ranges = Vec::new();
        let copies = width.saturating_sub(self.corner.width().saturating_mul(2))
            / self.horizontal.width().max(1);
        let edge = format!(
            "{}{}{}",
            self.corner,
            self.horizontal.repeat(copies),
            self.corner
        );
        ranges.push((0, 0, edge.len()));
        lines.push(edge.clone());

        let mut ticks = [(0, 0, 0); 2];
        let [top, bottom] = &mut ticks;
        let left_width = self.left.iter().map(|s| s.width()).max().unwrap_or(0);
        let right_width = self.right.iter().map(|s| s.width()).max().unwrap_or(0);
        if width < left_width.saturating_add(right_width).saturating_add(2) {
            return Err(Error::Invalid("Border is wider than the window"));
        }

        let last = height.saturating_sub(2);
        for (i, (left, right)) in self
            .left
            .iter()
            .cycle()
            .zip(self.right.iter().cycle())
            .take(last)
            .enumerate()
        {
            let gap = width
                .saturating_sub(left.width())
                .saturating_sub(right.width());
            let line = format!("{left}{:gap$}{right}", "");
            let end = line.len().saturating_sub(right.len());
            let row = i.saturating_add(1);

            let left_end = left
                .len()
                .saturating_add(left_width.saturating_sub(left.width()));
            let right_start = end.saturating_sub(right_width.saturating_sub(right.width()));

            if left_end > 0 {
                ranges.push((row, 0, left_end));
            }
            if right_start < line.len() {
                ranges.push((row, right_start, line.len()));
            }
            lines.push(line);

            if row == 1 {
                *top = (row, left.len(), end.saturating_sub(1));
            } else if row == last {
                *bottom = (row, left.len(), end.saturating_sub(1));
            }
        }
        ranges.push((lines.len(), 0, edge.len()));
        lines.push(edge);

        Ok(Frame {
            outer,
            lines,
            ranges,
            ticks,
        })
    }
}

pub(crate) type Ticks = [(usize, usize, usize); 2];

pub(crate) fn tick_marks(ticks: Ticks) -> [(usize, usize, &'static str); 4] {
    let [(top, tl, tr), (bottom, bl, br)] = ticks;
    [
        (top, tl, ""),
        (top, tr, ""),
        (bottom, bl, ""),
        (bottom, br, ""),
    ]
}

pub(crate) struct Frame {
    pub outer: Geometry,
    pub lines: Vec<String>,
    pub ranges: Vec<(usize, usize, usize)>,
    pub ticks: Ticks,
}

#[derive(Clone, Copy)]
pub struct Size {
    pub width: usize,
    pub height: usize,
}

impl Size {
    pub fn new(width: usize, height: usize) -> Self {
        Self { width, height }
    }
}

#[derive(Clone, Copy)]
pub struct Geometry {
    pub width: usize,
    pub height: usize,
    pub row: usize,
    pub col: usize,
}

impl Geometry {
    pub(crate) fn args(self) -> (usize, usize, usize, usize) {
        (self.width, self.height, self.row, self.col)
    }
}

pub struct Layout {
    pub main: Geometry,
    pub companion: Geometry,
}

pub struct Screen {
    pub columns: usize,
    pub lines: usize,
    rows: usize,
}

impl Screen {
    pub async fn read(nvim: &Client) -> Result<Self> {
        let args: Array = nvim
            .request::<api::NvimExecLua, _>((
                "return {vim.o.columns, vim.o.lines, vim.o.cmdheight}",
                (),
            ))
            .await?;
        let (columns, lines, cmd) = <(usize, usize, usize)>::from_params(args)?;

        Ok(Self {
            columns,
            lines,
            rows: lines.saturating_sub(cmd),
        })
    }

    pub fn main(&self) -> Size {
        Size::new(self.columns / 2, self.lines.saturating_mul(4) / 5)
    }

    pub fn layout(&self, border: &Border, main: Size, companion: Size, centered: bool) -> Layout {
        // The frame adds one full copy after floor((width + 2) / step).
        // For k copies that fit, the maximum content width is k * step - 3.
        let step = border.horizontal.width().max(1);
        let room = self
            .columns
            .saturating_sub(border.corner.width().saturating_mul(2));
        let max_width = room.saturating_sub(room % step).saturating_sub(3).max(1);
        let stacked = |size: Size, height: usize, row| {
            let width = size.width.clamp(1, max_width);
            let outer = border.outer_width(width);
            let col = (self.columns.saturating_sub(outer) / 2)
                .saturating_add(outer.saturating_sub(width) / 2);

            Geometry {
                width,
                height,
                col,
                row,
            }
        };

        // Two four-row frames share a horizontal edge when stacked.
        let available = self.rows.saturating_sub(7);
        let h = main.height.min(available.saturating_sub(1)).max(1);
        let ch = companion
            .height
            .min(if centered {
                self.rows.saturating_sub(4)
            } else {
                available.saturating_sub(h)
            })
            .max(1);
        let top = (self.lines.saturating_sub(h.saturating_add(4)) / 2)
            .min(available.saturating_sub(h).saturating_sub(ch));

        // Stacked panels align their frames. An overlay centers its contents
        // even when the frame has an odd number of padding cells.
        let companion = if centered {
            let width = companion.width.clamp(1, max_width);

            Geometry {
                width,
                height: ch,
                col: self.columns.saturating_sub(width) / 2,
                row: self.lines.saturating_sub(ch) / 2,
            }
        } else {
            stacked(companion, ch, top.saturating_add(h).saturating_add(5))
        };

        Layout {
            main: stacked(main, h, top.saturating_add(2)),
            companion,
        }
    }
}
