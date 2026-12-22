-- Works' Scripture proofs with logoxide.nvim's language server and a small Bible
vim.opt.rtp:prepend(vim.env.LOGOXIDE)
local t = dofile(vim.env.REPO .. '/tests/nvim/helpers.lua')
local wait = t.wait

local function attached(name)
  local client = vim.lsp.get_clients({ bufnr = 0, name = name })[1]
  return client and client.initialized
end

local function hover()
  local found = {}
  for id, answer in pairs(vim.lsp.buf_request_sync(0, 'textDocument/hover', function(client)
    return vim.lsp.util.make_position_params(0, client.offset_encoding)
  end, 5000)) do
    if answer.result then
      found[vim.lsp.get_client_by_id(id).name] = answer.result.contents.value
    end
  end
  return found
end

t.run(function()
  local bible = t.work .. '/BSB'
  vim.fn.mkdir(bible)
  vim.fn.writefile({
    '<usx version="3.0"><book code="ROM" style="id">x</book>',
    '<chapter number="11" style="c" sid="ROM 11"/>',
    '<para style="p"><verse number="36" style="v" sid="ROM 11:36"/>For from Him and through Him.<verse eid="ROM 11:36"/></para>',
    '<chapter eid="ROM 11"/></usx>',
  }, bible .. '/ROM.usx')
  vim.cmd('runtime plugin/logoxide.lua')
  require('logoxide').setup({
    bible = bible,
    auto_build = false,
    cmd = { lsp = vim.env.LOGOXIDE .. '/build/bin/logoxide-lsp', cli = vim.env.LOGOXIDE .. '/build/bin/topos' },
  })
  t.setup()

  -- Without a note open, so neither server is running yet
  vim.cmd('CreedRead wsc 1')
  wait('both servers', function() return attached('creed') and attached('logoxide') end)
  assert(vim.fn.search('Romans 11:36') > 0, 'the proof')
  local found
  wait('the proof hover', function()
    found = hover()
    return found.logoxide
  end)
  assert(found.logoxide:find('For from Him and through Him', 1, true), found.logoxide)
  t.eq('creed-lsp leaves the proof', found.creed, nil)
  vim.lsp.buf.definition()
  wait('definition', function() return vim.api.nvim_buf_get_name(0) == 'logoxide://BSB/ROM' end)
  assert(vim.api.nvim_get_current_line():find('For from Him', 1, true))

  -- Another work uses the same client
  vim.cmd('CreedRead wlc 1')
  wait('both servers again', function() return attached('creed') and attached('logoxide') end)
  t.eq('one logoxide', #vim.lsp.get_clients({ name = 'logoxide' }), 1)
end)
