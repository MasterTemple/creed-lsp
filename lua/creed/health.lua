-- :checkhealth creed
local M = {}

function M.check()
  vim.health.start('creed-lsp')
  local path = require('creed.build').path()
  if path then
    local version = vim.system({ path, '--version' }, { text = true }):wait().stdout or ''
    vim.health.ok(('%s: %s'):format(path, vim.trim(version)))
  else
    vim.health.error('creed-lsp not found', { 'Run :CreedBuild (needs Rust: https://rustup.rs)' })
  end
  if vim.fn.executable('cargo') == 1 then
    vim.health.ok('cargo is available to build with')
  else
    vim.health.warn('cargo not found: :CreedBuild needs Rust (https://rustup.rs)')
  end
  if #vim.lsp.get_clients({ name = 'creed' }) > 0 then
    vim.health.ok('creed-lsp is running')
  else
    local filetypes = require('creed.config').options.lsp.filetypes
    vim.health.info('creed-lsp is not running (it starts with a ' .. table.concat(filetypes, ' or ') .. ' file)')
  end
end

return M
