-- The plugin's options and their defaults (see :help creed-setup)
local M = {}

M.defaults = {
  -- What to call works, by their symbolics.dev ids: a name, several (the first is how it's
  -- written, the others are recognized too), or false to leave the work out
  ids = {},
  -- Completion suggests only the works in `ids` (`wsc = true` adds one without renaming it)
  only_ids = false,
  -- `WCF`, `WLC`, ... mean the texts in modern spelling, for works that have both
  modernized = false,
  -- creed-lsp's other settings (see :help creed-settings)
  settings = {},
  lsp = {
    enabled = true,
    filetypes = { 'markdown', 'text', 'typst' },
    -- The folder go to references searches
    root_markers = { '.git', '.obsidian' },
  },
  -- Other language servers to attach to works' buffers, by their vim.lsp.config names: a Bible's,
  -- for the Scripture proofs (Neovim attaches servers only to files by itself)
  attach = { 'logoxide' },
  -- The path to creed-lsp; nil uses the plugin's own build, then your PATH
  cmd = nil,
  -- Build creed-lsp when setup can't find it (needs Rust)
  auto_build = true,
}

M.options = vim.deepcopy(M.defaults)

function M.set(opts)
  M.options = vim.tbl_deep_extend('force', vim.deepcopy(M.defaults), opts or {})
end

-- What creed-lsp is sent
function M.lsp_settings()
  return vim.tbl_extend('force', {
    ids = M.options.ids,
    ['only-ids'] = M.options.only_ids,
    modernized = M.options.modernized,
    ['suggest-command'] = 'creed.suggest',
  }, M.options.settings)
end

return M
