-- What the tests share (run by run.sh, which sets REPO, PLUGINS, and WORK)
local M = { work = vim.env.WORK }

vim.opt.rtp:prepend(vim.env.REPO)
vim.cmd('runtime plugin/creed.lua')

function M.setup(opts)
  opts = vim.tbl_extend('force', { cmd = vim.env.REPO .. '/target/debug/creed-lsp', auto_build = false }, opts or {})
  require('creed').setup(opts)
end

function M.eq(what, got, expected)
  if not vim.deep_equal(got, expected) then
    error(('%s: got %s, not %s'):format(what, vim.inspect(got), vim.inspect(expected)), 2)
  end
end

function M.wait(what, condition)
  if not vim.wait(8000, condition, 20) then
    error('timed out: ' .. what, 2)
  end
end

-- Opens the note, with the server attached
function M.open()
  vim.cmd('edit ' .. M.work .. '/ws/open.md')
  M.wait('creed-lsp attaches', function()
    local client = vim.lsp.get_clients({ bufnr = 0, name = 'creed' })[1]
    return client and client.initialized
  end)
end

-- Runs a test (in a coroutine if it types keys), then quits, failing if it did
function M.run(test)
  local ok, err = xpcall(test, debug.traceback)
  vim.fn.writefile(vim.split(ok and 'ok' or tostring(err), '\n'), M.work .. '/out.txt')
  vim.cmd(ok and 'qall!' or 'cquit 1')
end

return M
