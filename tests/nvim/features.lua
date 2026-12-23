local t = dofile(vim.env.REPO .. '/tests/nvim/helpers.lua')
local eq, wait = t.eq, t.wait

local function lsp(method, extra)
  local params = vim.lsp.util.make_position_params(0, 'utf-16')
  local client = vim.lsp.get_clients({ bufnr = 0, name = 'creed' })[1]
  return client:request_sync(method, vim.tbl_extend('force', params, extra or {}), 5000).result
end

t.run(function()
  t.setup({ ids = { lbcf1689 = { 'LBC', 'London' } } })
  t.open()

  -- Diagnostics: the custom id is how it's written
  wait('diagnostics', function() return #vim.diagnostic.get(0) == 3 end)
  local messages = vim.tbl_map(function(d) return d.message end, vim.diagnostic.get(0))
  table.sort(messages)
  eq('diagnostics', messages, {
    'LBC 1.1: The Holy Scripture is the only sufficient, certain, and…',
    'WLC 108: What are the duties required in the second commandment?',
    'WLC 197 does not exist: WLC has 196 questions',
  })

  vim.api.nvim_win_set_cursor(0, { 1, 6 })
  local hover = lsp('textDocument/hover').contents.value
  eq('hover', hover:find('**LBC 1.1** · Second London Baptist Confession of Faith (1689)', 1, true), 1)

  -- References, in other files too, however they're written
  local references = lsp('textDocument/references', { context = { includeDeclaration = true } })
  eq('references', vim.tbl_map(function(l) return vim.fs.basename(vim.uri_to_fname(l.uri)) end, references), { 'open.md', 'other.txt' })

  -- Go to definition opens the whole work there
  vim.lsp.buf.definition()
  wait('definition', function() return vim.api.nvim_buf_get_name(0) == 'creed://lbcf1689' end)
  wait('the cursor', function() return vim.api.nvim_get_current_line():find('**1.1** The Holy Scripture', 1, true) == 1 end)
  eq('document', { vim.bo.buftype, vim.bo.modifiable, vim.bo.filetype }, { 'nofile', false, 'markdown' })
  -- ... where the paragraph under the cursor has a hover and references
  wait('attached', function() return #vim.lsp.get_clients({ bufnr = 0, name = 'creed' }) == 1 end)
  local related = lsp('textDocument/hover').contents.value:match('%*Related:%* [^\n]+')
  assert(related and related:find('· WCF 1.1 ·', 1, true), related)
  eq('document references', #lsp('textDocument/references', { context = { includeDeclaration = true } }), 2)
  -- Back to the note
  vim.cmd('normal! \15')
  wait('back', function() return vim.fs.basename(vim.api.nvim_buf_get_name(0)) == 'open.md' end)

  -- Commands
  vim.cmd('CreedRead wlc108')
  assert(vim.api.nvim_get_current_line():find('**108. What are the duties required', 1, true), 'CreedRead')
  vim.cmd('vertical CreedRead london 2.1')
  eq('split', { #vim.api.nvim_list_wins(), vim.api.nvim_buf_get_name(0) }, { 2, 'creed://lbcf1689' })
  vim.cmd('only')
  eq('CreedRead completion', vim.fn.getcompletion('CreedRead lbc 2.', 'cmdline'), { '2.1', '2.2', '2.3' })
  vim.cmd('CreedGrep wsc "effectual calling"')
  local list = vim.fn.getqflist({ title = 1, items = 1 })
  eq('CreedGrep', list.title, 'Creeds: wsc "effectual calling"')
  assert(#list.items > 1 and list.items[1].text:find('^WSC %d+: '), 'CreedGrep items')
  vim.cmd('cfirst')
  eq('CreedGrep opens', vim.api.nvim_buf_get_name(0), 'creed://wsc')

  -- `only_ids` reaches the server: only the works in `ids` are suggested
  local config = require('creed.config')
  eq('every work', vim.fn.getcompletion('CreedRead heid', 'cmdline'), { 'HC' })
  config.options.only_ids = true
  local client = vim.lsp.get_clients({ name = 'creed' })[1]
  client:notify('workspace/didChangeConfiguration', { settings = { creed = config.lsp_settings() } })
  eq('only ids', vim.fn.getcompletion('CreedRead heid', 'cmdline'), {})
  eq('an id', vim.fn.getcompletion('CreedRead lon', 'cmdline'), { 'LBC' })

  -- Without a server running yet, a command starts one
  vim.lsp.enable('creed', false)
  for _, client in ipairs(vim.lsp.get_clients({ name = 'creed' })) do client:stop(true) end
  wait('stopped', function() return #vim.lsp.get_clients({ name = 'creed' }) == 0 end)
  vim.cmd('CreedRead nicene creed')
  eq('starts', vim.api.nvim_buf_get_name(0), 'creed://nicene381')
end)
