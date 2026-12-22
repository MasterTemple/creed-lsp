-- creed-lsp's Neovim plugin (see :help creed)
local build = require('creed.build')
local config = require('creed.config')

local M = {}

local started = false

local function client_config()
  local lsp = config.options.lsp
  return {
    name = 'creed',
    cmd = { build.path() },
    filetypes = lsp.filetypes,
    root_markers = lsp.root_markers,
    init_options = config.lsp_settings(),
    settings = { creed = config.lsp_settings() },
  }
end

local function start_lsp()
  if started or not config.options.lsp.enabled or not build.path() then
    return
  end
  started = true
  vim.lsp.config('creed', client_config())
  vim.lsp.enable('creed')
  if (config.options.settings['inlay-hints'] or 'never') ~= 'never' then
    vim.api.nvim_create_autocmd('LspAttach', {
      group = vim.api.nvim_create_augroup('creed_inlay_hints', { clear = true }),
      callback = function(args)
        local client = vim.lsp.get_client_by_id(args.data.client_id)
        if client and client.name == 'creed' then
          vim.lsp.inlay_hint.enable(true, { bufnr = args.buf })
        end
      end,
    })
  end
end

-- The running client, else one started without a buffer (for the commands, and works' documents)
local function client()
  local running = vim.lsp.get_clients({ name = 'creed' })[1]
  if running then
    return running
  end
  if not build.path() then
    vim.notify('creed: creed-lsp is not built; run :CreedBuild', vim.log.levels.ERROR)
    return nil
  end
  local options = client_config()
  options.root_dir = vim.fs.root(0, options.root_markers) or vim.fn.getcwd()
  local id = vim.lsp.start(options, { attach = false })
  local new = id and vim.lsp.get_client_by_id(id)
  if new and vim.wait(5000, function() return new.initialized end, 10) then
    return new
  end
  vim.notify('creed: creed-lsp did not start', vim.log.levels.ERROR)
  return nil
end

local function request(method, params)
  local c = client()
  if not c then
    return nil
  end
  local response, err = c:request_sync(method, params or vim.empty_dict(), 5000)
  if err or not response or response.err then
    vim.notify('creed: ' .. (err or response and response.err.message or 'no answer'), vim.log.levels.ERROR)
    return nil
  end
  return response.result ~= vim.NIL and response.result or nil
end

-- Attaches the `attach` option's servers to a work's buffer: the running client, else a new one
-- if the server is enabled. One that isn't installed is skipped
local function attach_others(buf)
  for _, name in ipairs(config.options.attach) do
    local running = vim.lsp.get_clients({ name = name })[1]
    if running then
      vim.lsp.buf_attach_client(buf, running.id)
    elseif vim.lsp.is_enabled(name) and vim.lsp.config[name] then
      local options = vim.deepcopy(vim.lsp.config[name])
      -- The buffer isn't in a folder
      options.root_dir = vim.fs.root(vim.fn.getcwd(), options.root_markers or {}) or vim.fn.getcwd()
      vim.lsp.start(options, { bufnr = buf })
    end
  end
end

-- Fills a `creed://` buffer with its work's text (BufReadCmd)
function M.load(buf, uri)
  local document = request('creed/document', { uri = uri })
  vim.bo[buf].modifiable = true
  local text = document and document.text or ('No such work: ' .. uri)
  vim.api.nvim_buf_set_lines(buf, 0, -1, false, vim.split((text:gsub('\n$', '')), '\n'))
  vim.bo[buf].buftype = 'nofile'
  vim.bo[buf].swapfile = false
  vim.bo[buf].modified = false
  vim.bo[buf].modifiable = false
  vim.bo[buf].filetype = 'markdown'
  if document then
    vim.b[buf].creed_title = document.title
    vim.lsp.buf_attach_client(buf, client().id)
    attach_others(buf)
  end
end

-- :CreedRead [reference]: opens a work at a reference, or one chosen from a list
function M.read(reference, mods)
  local function open(uri, line)
    vim.cmd({ cmd = mods and mods ~= '' and 'split' or 'edit', args = { uri }, mods = mods and vim.api.nvim_parse_cmd(mods .. ' split', {}).mods or nil })
    vim.api.nvim_win_set_cursor(0, { line + 1, 0 })
    vim.cmd('normal! zt')
  end
  if reference and vim.trim(reference) ~= '' then
    local location = request('creed/locate', { text = reference })
    if not location then
      return vim.notify('creed: nothing is at ' .. reference, vim.log.levels.WARN)
    end
    return open(location.uri, location.range.start.line)
  end
  vim.ui.select(request('creed/works') or {}, {
    prompt = 'Creeds, confessions, and catechisms',
    format_item = function(work)
      return ('%s · %s%s'):format(work.name, work.title, type(work.year) == 'number' and (' (%d)'):format(work.year) or '')
    end,
  }, function(work)
    if work then
      open(work.uri, 0)
    end
  end)
end

-- :CreedGrep {words}: the paragraphs and questions with all the words, in the quickfix list
function M.grep(query)
  local found = request('creed/search', { text = query })
  if not found then
    return
  end
  if #found == 0 then
    return vim.notify('creed: no text has ' .. query, vim.log.levels.WARN)
  end
  local items = vim.tbl_map(function(item)
    return {
      bufnr = vim.uri_to_bufnr(item.uri),
      lnum = item.line + 1,
      text = item.reference .. ': ' .. item.text,
    }
  end, found)
  vim.fn.setqflist({}, ' ', { title = 'Creeds: ' .. query, items = items })
  vim.cmd('botright copen')
end

-- Completes :CreedRead's reference; the command line replaces only its last word (`lead`)
function M.complete(lead, line, pos)
  local typed = line:sub(1, pos):gsub('^.-CreedRead!?%s+', '')
  local words = #vim.split(typed:sub(1, #typed - #lead), ' ', { trimempty = true })
  local seen, candidates = {}, {}
  for _, label in ipairs(request('creed/complete', { text = typed }) or {}) do
    local rest = table.concat(vim.list_slice(vim.split(label, ' '), words + 1), ' ')
    if rest ~= '' and not seen[rest] then
      seen[rest] = true
      table.insert(candidates, rest)
    end
  end
  return candidates
end

-- Opens blink.cmp's menu here. It can't until it has closed the one a work was chosen from, and an
-- event from the text just completed can close the new one, so this looks again a few times,
-- unless something more is typed
local function show_blink(blink)
  local function place()
    return { vim.api.nvim_get_current_buf(), vim.b.changedtick, vim.api.nvim_win_get_cursor(0) }
  end
  local start = place()
  for _, delay in ipairs({ 0, 40, 120, 300 }) do
    vim.defer_fn(function()
      local is_here = vim.api.nvim_get_mode().mode:find('^i') and vim.deep_equal(place(), start)
      if is_here and not blink.is_visible() then
        blink.show()
      end
    end, delay)
  end
end

-- Opens the completion menu again after a work is completed, for its chapters or questions
-- (blink.cmp and nvim-cmp don't after a space)
local function suggest()
  vim.schedule(function()
    if not vim.api.nvim_get_mode().mode:find('^i') then
      return
    end
    local has_blink, blink = pcall(require, 'blink.cmp')
    if has_blink then
      return show_blink(blink)
    end
    local has_cmp, cmp = pcall(require, 'cmp')
    if has_cmp then
      return cmp.complete()
    end
    vim.lsp.completion.get()
  end)
end

function M.build()
  build.build(function(ok)
    if ok then
      -- A running server is the old build
      for _, running in ipairs(vim.lsp.get_clients({ name = 'creed' })) do
        running:stop()
      end
      started = false
      vim.defer_fn(start_lsp, 500)
    end
  end)
end

function M.setup(opts)
  config.set(opts)
  vim.lsp.commands['creed.suggest'] = suggest
  if not config.options.lsp.enabled then
    return
  end
  if build.path() then
    start_lsp()
  elseif config.options.auto_build then
    build.build(function(ok)
      if ok then
        start_lsp()
      end
    end)
  else
    vim.notify('creed: creed-lsp is not built; run :CreedBuild', vim.log.levels.WARN)
  end
end

return M
