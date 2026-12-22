-- Finding creed-lsp, and building it with Cargo from the plugin's own folder
local config = require('creed.config')

local M = {}

local exe = 'creed-lsp' .. (vim.fn.has('win32') == 1 and '.exe' or '')

-- The plugin's folder, which is also the server's crate
function M.root()
  return vim.fn.fnamemodify(debug.getinfo(1, 'S').source:sub(2), ':p:h:h:h')
end

-- The configured binary, the plugin's build, or the one on your PATH; nil if there is none
function M.path()
  if config.options.cmd then
    local path = vim.fn.expand(config.options.cmd)
    return vim.fn.executable(path) == 1 and path or nil
  end
  local built = vim.fs.joinpath(M.root(), 'target', 'release', exe)
  if vim.fn.executable(built) == 1 then
    return built
  end
  local found = vim.fn.exepath(exe)
  return found ~= '' and found or nil
end

-- Builds creed-lsp, then runs `done(ok)`
function M.build(done)
  done = done or function() end
  if vim.fn.executable('cargo') == 0 then
    vim.notify('creed: building creed-lsp needs Rust (https://rustup.rs)', vim.log.levels.ERROR)
    return done(false)
  end
  vim.notify('creed: building creed-lsp...')
  -- --target-dir: where M.path() looks, whatever Cargo's configuration says
  local cmd = { 'cargo', 'build', '--release', '--locked', '--target-dir', vim.fs.joinpath(M.root(), 'target') }
  vim.system(cmd, { cwd = M.root(), text = true }, function(result)
    vim.schedule(function()
      if result.code == 0 then
        vim.notify('creed: built creed-lsp')
      else
        local lines = vim.split(result.stderr or '', '\n', { trimempty = true })
        local tail = table.concat(vim.list_slice(lines, math.max(1, #lines - 15)), '\n')
        vim.notify('creed: the build failed:\n' .. tail, vim.log.levels.ERROR)
      end
      done(result.code == 0)
    end)
  end)
end

return M
