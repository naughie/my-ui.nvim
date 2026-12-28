use crate::{Result, close_all};

use nvim_rpc_plugin::mp::encode::primitive::Array;
use nvim_rpc_plugin::{Buffer, Neovim, Object, Tabpage, Window, api};

use tokio::io::Stdout;

pub type Client = Neovim<Stdout>;

pub async fn lines(nvim: &Client, buf: Buffer) -> Result<Vec<String>> {
    Ok(nvim
        .request::<api::NvimBufGetLines, _>((buf, 0, -1, false))
        .await?)
}

pub async fn replace(nvim: &Client, buf: Buffer, lines: &[String]) -> Result {
    nvim.request::<api::NvimBufSetLines, ()>((buf, 0, -1, false, Array(lines)))
        .await?;
    Ok(())
}

pub async fn cursor(nvim: &Client, win: Window) -> Result<usize> {
    let (row, _): (usize, usize) = nvim.request::<api::NvimWinGetCursor, _>((win,)).await?;
    Ok(row)
}

pub async fn move_to(nvim: &Client, win: Window, row: usize, col: usize) -> Result {
    nvim.request::<api::NvimWinSetCursor, ()>((win, (row, col)))
        .await?;
    Ok(())
}

/// Executes a mode or motion command only while its window has focus.
pub async fn command(nvim: &Client, win: Window, cmd: &str) -> Result {
    nvim.request::<api::NvimExecLua, Object>((
        r#"
local win, cmd = ...
if vim.api.nvim_get_current_win() == win then vim.api.nvim_command(cmd) end
"#,
        (win.id(), cmd),
    ))
    .await?;
    Ok(())
}

pub async fn open_file(
    nvim: &Client,
    tab: Tabpage,
    path: &str,
    force: bool,
    row: Option<u64>,
) -> Result {
    close_all(nvim, tab).await?;
    nvim.request::<api::NvimExecLua, Object>((
        r#"
local tab, path, force, row = ...
local api = vim.api
if api.nvim_get_current_tabpage() ~= tab then return end
api.nvim_cmd({
    cmd = "edit",
    bang = force,
    args = { path },
    magic = { file = false, bar = false },
}, {})
if row > 0 then api.nvim_win_set_cursor(0, { row, 0 }) end
"#,
        (tab.id(), path, force, row.unwrap_or_default()),
    ))
    .await?;
    Ok(())
}

pub async fn delete_buffer(nvim: &Client, buf: Buffer) -> Result {
    nvim.request::<api::NvimExecLua, Object>((
        r#"
local buf = ...
if vim.api.nvim_buf_is_valid(buf) then vim.api.nvim_buf_delete(buf, { force = true }) end
"#,
        (buf.id(),),
    ))
    .await?;
    Ok(())
}
