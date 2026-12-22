-- The commands, and `creed://` documents; setup() starts the language server
if vim.g.loaded_creed then
  return
end
vim.g.loaded_creed = true

vim.api.nvim_create_user_command('CreedRead', function(args)
  require('creed').read(args.args, args.mods)
end, {
  nargs = '*',
  desc = 'Open a creed, confession, or catechism at a reference',
  complete = function(...)
    return require('creed').complete(...)
  end,
})

vim.api.nvim_create_user_command('CreedGrep', function(args)
  require('creed').grep(args.args)
end, { nargs = '+', desc = 'Search the texts of the creeds, confessions, and catechisms' })

vim.api.nvim_create_user_command('CreedBuild', function()
  require('creed').build()
end, { desc = 'Build creed-lsp' })

vim.api.nvim_create_autocmd('BufReadCmd', {
  group = vim.api.nvim_create_augroup('creed_documents', { clear = true }),
  pattern = 'creed://*',
  callback = function(args)
    require('creed').load(args.buf, args.match)
  end,
})
