-- Typing a reference with blink.cmp: the work, then (without a key) its chapters, then paragraphs
vim.opt.rtp:prepend(vim.env.PLUGINS .. '/blink.lib')
vim.opt.rtp:prepend(vim.env.PLUGINS .. '/blink.cmp')
local t = dofile(vim.env.REPO .. '/tests/nvim/helpers.lua')
local eq = t.eq

local co
-- Lets Neovim handle what was typed until `condition`, then goes on
local function wait(what, condition)
  local tries = 0
  local function poll()
    tries = tries + 1
    local ok, met = pcall(condition)
    if ok and met then
      coroutine.resume(co, true)
    elseif tries > 400 then
      coroutine.resume(co, false)
    else
      vim.defer_fn(poll, 20)
    end
  end
  vim.defer_fn(poll, 20)
  if not coroutine.yield() then
    error('timed out: ' .. what .. '; the line is ' .. vim.api.nvim_get_current_line())
  end
end

local function labels()
  return vim.tbl_map(function(item) return item.label end, require('blink.cmp').get_items())
end

local function shows(first)
  wait('the menu shows ' .. first, function()
    return require('blink.cmp').is_visible() and labels()[1] == first
  end)
end

co = coroutine.create(function()
  local ok, err = xpcall(function()
    require('blink.cmp').setup({
      fuzzy = { implementation = 'lua' },
      sources = { default = { 'lsp' } },
      keymap = { preset = 'none', ['<Tab>'] = { 'select_and_accept' } },
    })
    t.setup()
    t.open()
    local function type_keys(keys)
      vim.api.nvim_feedkeys(vim.keycode(keys), 't', false)
    end
    type_keys('Go')
    wait('insert mode', function() return vim.fn.mode() == 'i' end)
    type_keys('2l')
    shows('2LCF')
    type_keys('<Tab>')
    -- The chapters follow by themselves
    shows('2LCF 1')
    eq('accepted', vim.api.nvim_get_current_line(), '2LCF ')
    -- All 32, before the longer names (2LCF 1677)
    eq('chapters', labels()[32], '2LCF 32')
    type_keys('2.')
    shows('2LCF 2.1')
    type_keys('1-')
    shows('2LCF 2.1-2')
    type_keys('<Tab>')
    wait('the range', function() return vim.api.nvim_get_current_line() == '2LCF 2.1-2' end)
    type_keys('<CR>wlc10')
    shows('WLC 10')
    type_keys('8')
    shows('WLC 108')
    type_keys('<Tab>')
    wait('the question', function() return vim.api.nvim_get_current_line() == 'WLC 108' end)
  end, debug.traceback)
  t.run(function() assert(ok, err) end)
end)
vim.schedule(function() coroutine.resume(co) end)
