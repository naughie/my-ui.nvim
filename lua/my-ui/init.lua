local M = {}
local api = vim.api

local defaults = {
    hl_group = "FloatBorder",
    hl_group_on_focus = "Visual",
    pat = {
        hor = "｡o♡｡o｡",
        ver = { left = { "୨୧", ":." }, right = { "୨୧", ".:" } },
        corner = "🎀",
    },
}

function M.border(opts)
    local border = vim.tbl_deep_extend("force", vim.deepcopy(defaults), opts or {})
    local pat = border.pat
    return { border.hl_group, border.hl_group_on_focus, pat.hor, pat.corner, pat.ver.left, pat.ver.right }
end

function M.set_layers(layers)
    for _, layer in ipairs(layers) do
        local back, front, z = unpack(layer)
        if api.nvim_win_is_valid(back) then api.nvim_win_set_config(back, { zindex = z }) end
        if api.nvim_win_is_valid(front) then api.nvim_win_set_config(front, { zindex = z + 1 }) end
    end
end

local tick_ns = api.nvim_create_namespace("NaughieMyUiTicks")

function M.set_ticks(buf, ticks)
    api.nvim_buf_clear_namespace(buf, tick_ns, 0, -1)

    for _, mark in ipairs(ticks) do
        local row, col, text = unpack(mark)
        api.nvim_buf_set_extmark(buf, tick_ns, row, col, {
            virt_text = { { text, "MyUiTick" } },
            virt_text_pos = "overlay",
        })
    end
end

local rpc

function M.setup(opts)
    opts = opts or {}
    local dir = opts.plugin_dir or vim.fn.fnamemodify(debug.getinfo(1, "S").source:sub(2), ":p:h:h:h")

    local client, err = require("nvim-router").register({
        path = dir .. "/rust",
        handlers = { { ns = opts.rpc_ns or "my-ui", handler = "Handler" } },
    })
    if not client then
        vim.notify("my-ui: " .. err, vim.log.levels.ERROR)
        return nil, err
    end

    rpc = client
    local group = api.nvim_create_augroup("NaughieMyUi", { clear = true })
    api.nvim_create_autocmd("WinEnter", {
        group = group,
        callback = function()
            -- A new float is already drawn in front. Its first WinEnter fires
            -- before nvim_open_win returns and the window is marked as managed.
            if vim.w.my_ui then
                rpc.notify("WinEnter", api.nvim_get_current_tabpage(), api.nvim_get_current_win())
            end
        end,
    })
    api.nvim_create_autocmd("WinLeave", {
        group = group,
        callback = function()
            rpc.notify("WinLeave", api.nvim_get_current_tabpage(), api.nvim_get_current_win(), vim.w.my_ui == true)
        end,
    })
    api.nvim_create_autocmd("WinClosed", {
        group = group,
        callback = function(ev) rpc.notify("WinClosed", tonumber(ev.match)) end,
    })
    api.nvim_create_autocmd("BufWipeout", {
        group = group,
        callback = function(ev) rpc.notify("BufWipeout", ev.buf) end,
    })
    api.nvim_create_autocmd("TabClosed", {
        group = group,
        callback = function() rpc.notify("TabClosed", api.nvim_list_tabpages()) end,
    })
end

function M.close_all()
    if rpc then rpc.notify("close_all", api.nvim_get_current_tabpage()) end
end

function M.focus_on_last_active_ui()
    if rpc then rpc.notify("focus_on_last_active_ui", api.nvim_get_current_tabpage()) end
end

function M.focus_on_last_active_win()
    if rpc then rpc.notify("focus_on_last_active_win", api.nvim_get_current_tabpage()) end
end

-- nvim_open_win enters the window before it switches to its target buffer.
local function hide_cursor(buf)
    local saved
    api.nvim_set_hl(0, "MyUiNoCursor", { reverse = true, blend = 100 })
    api.nvim_create_autocmd("BufEnter", {
        buffer = buf,
        callback = function()
            saved = vim.o.guicursor
            vim.o.guicursor = "n:MyUiNoCursor"
        end,
    })
    api.nvim_create_autocmd("BufLeave", {
        buffer = buf,
        callback = function()
            if saved then vim.o.guicursor = saved end
            saved = nil
        end,
    })
end

function M.buffer_bindings(actions, on_buffer)
    local maps = {}

    local function add(role, bindings)
        if not bindings then return end
        maps[role] = vim.list_extend(maps[role] or {}, bindings)
    end

    local function setup_buf(role, buf, hide)
        if not buf or buf == 0 then return end
        if hide then hide_cursor(buf) end

        for _, args in ipairs(maps[role] or {}) do
            local opts = vim.tbl_extend("force", { silent = true }, args[4] or {})
            -- The panel owns the mapping, including when options specify a buffer.
            opts.buf, opts.buffer = buf, nil
            vim.keymap.set(args[1], args[2], actions[args[3]] or args[3], opts)
        end

        if on_buffer then on_buffer(role, buf) end
    end

    return add, setup_buf
end

return M
