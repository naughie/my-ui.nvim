-- Each batch applies the supplied layout or decorations in one Neovim event-loop turn.
local M = {}
local api = vim.api
local ui = require("my-ui")

local content = api.nvim_create_namespace("NaughieMyUiContent")
local numbers = api.nvim_create_namespace("NaughieMyUiNumbers")
local cursor = api.nvim_create_namespace("NaughieMyUiCursor")

local function frame_ns(plugin, active)
    return api.nvim_create_namespace("MyUiFrame" .. plugin .. tostring(active))
end

local function float(buf, geometry, enter, z)
    local width, height, row, col = unpack(geometry)
    local win = api.nvim_open_win(buf, enter, {
        relative = "editor",
        width = width,
        height = height,
        row = row,
        col = col,
        style = "minimal",
        border = "none",
        focusable = enter,
        zindex = z,
    })
    vim.wo[win].winfixbuf = true
    vim.w[win].my_ui = true
    return win
end

local function frame(buf, plugin, normal, focus, lines, ranges, ticks)
    vim.bo[buf].bufhidden = "wipe"
    api.nvim_buf_set_lines(buf, 0, -1, false, lines)
    vim.bo[buf].modifiable = false

    -- Keep both groups live so focus adds to the user's normal border style.
    local ns = frame_ns(plugin, true)
    local highlight = api.nvim_get_hl(0, { name = focus, link = false })
    api.nvim_set_hl(frame_ns(plugin, false), "MyUiFrame", {})
    api.nvim_set_hl(ns, "MyUiFrame", { link = focus })
    api.nvim_set_hl(ns, "MyUiTick", { fg = highlight.bg or 0 })

    local groups = { normal, "MyUiFrame" }
    for _, range in ipairs(ranges) do
        local row, start, stop = unpack(range)
        api.nvim_buf_set_extmark(buf, ns, row, start, { end_col = stop, hl_group = groups })
    end
    ui.set_ticks(buf, ticks)
    return ns
end

function M.open(tab, plugin, role, fg, bg, buf, hidden, hide, normal, focus, z, lines, ranges, ticks)
    if api.nvim_get_current_tabpage() ~= tab then return {} end
    local old = api.nvim_get_current_win()
    local fresh = buf == 0 or not api.nvim_buf_is_valid(buf)

    local back, bw, fw
    local ok, err = pcall(function()
        if fresh then
            buf = api.nvim_create_buf(false, true)
            vim.bo[buf].bufhidden = hidden
            require(plugin).setup_buf(role, buf, hide)
        end

        back = api.nvim_create_buf(false, true)
        local ns = frame(back, plugin, normal, focus, lines, ranges, ticks)
        bw = float(back, bg, false, z)
        api.nvim_win_set_hl_ns(bw, ns)
        fw = float(buf, fg, true, z + 1)
    end)
    if not ok then
        if back then pcall(api.nvim_buf_delete, back, { force = true }) end
        if fresh and buf > 0 then pcall(api.nvim_buf_delete, buf, { force = true }) end
        error(err)
    end
    return { fw, buf, bw, back, old }
end

function M.decorate(win, buf, active, plugin, layers, ticks)
    ui.set_layers(layers)
    if not api.nvim_win_is_valid(win) then return end
    api.nvim_win_set_hl_ns(win, frame_ns(plugin, active))
    ui.set_ticks(buf, ticks)
end

function M.focus(tab, win)
    if api.nvim_get_current_tabpage() ~= tab or not api.nvim_win_is_valid(win) then return false end
    api.nvim_set_current_win(win)
    return true
end

function M.close(tab, wins, target, layers)
    if target > 0 then M.focus(tab, target) end
    for _, pair in ipairs(wins) do
        for _, win in ipairs(pair) do
            if api.nvim_win_is_valid(win) then api.nvim_win_close(win, true) end
        end
    end
    ui.set_layers(layers)
end

local function replace_lines(buf, lines, editable)
    api.nvim_buf_clear_namespace(buf, cursor, 0, -1)
    api.nvim_buf_clear_namespace(buf, numbers, 0, -1)
    api.nvim_buf_clear_namespace(buf, content, 0, -1)
    vim.bo[buf].modifiable = true
    local ok, err = pcall(api.nvim_buf_set_lines, buf, 0, -1, false, lines)
    vim.bo[buf].modifiable = editable
    if not ok then error(err) end
end

function M.apply(win, buf, replace, editable, lines, ranges, text, below, selection)
    if win == 0 then
        if not api.nvim_buf_is_loaded(buf) then return false end
    elseif not api.nvim_win_is_valid(win) or api.nvim_win_get_buf(win) ~= buf then
        return false
    end
    if replace then replace_lines(buf, lines, editable) end

    for _, range in ipairs(ranges) do
        local row, col, end_row, end_col, group = unpack(range)
        api.nvim_buf_set_extmark(buf, content, row, col, {
            end_row = end_row,
            end_col = end_col,
            hl_group = group,
            hl_eol = end_row ~= row,
        })
    end
    for _, mark in ipairs(text) do
        local row, col, chunks, position, id = unpack(mark)
        api.nvim_buf_set_extmark(buf, id > 0 and numbers or content, row, col, {
            virt_text = chunks,
            virt_text_pos = position,
            id = id > 0 and id or nil,
            right_gravity = false,
        })
    end
    for _, range in ipairs(selection) do
        local row, start, stop, group = unpack(range)
        api.nvim_buf_set_extmark(buf, cursor, row, start, { id = 1, end_col = stop, hl_group = group, priority = 50 })
    end
    for _, line in ipairs(below) do
        local row, value, group = unpack(line)
        api.nvim_buf_set_extmark(buf, content, row, 0, { virt_lines = { { { value, group } } } })
    end
    return true
end

return M
