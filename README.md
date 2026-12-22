# creed-lsp

Complete, check, and read references to creeds, confessions, and catechisms in your notes:
`2LCF 1.1`, `WLC 108`, `Heidelberg Lord's Day 1`. A language server in Rust with a Neovim plugin,
after [logoxide](https://github.com/Logoxide/logoxide), which does this for the Bible. The texts
are [symbolics.dev](https://symbolics.dev)'s (public domain), built into the server, so it works
offline.

- **Completion**: works (`2l` → `2LCF`), then their chapters or questions, then paragraphs, then
  ranges (`2LCF 2.1-` → `2LCF 2.1-3`) and lists (`2LCF 2.1,`), each with its title or question
  beside it and its text as documentation
- **Hover**: the text, its Scripture proofs, and the same teaching in other works
- **Go to definition**: the whole work in a read-only buffer, at the place
- **Go to references**: the references in the workspace that share a paragraph or question with
  this one, however they're written. It works in a work's buffer too
- **Diagnostics**: a warning for what doesn't exist (`WLC 197`), and a hint on each other
  reference with what it's about
- **Code actions**: reformat a reference (`wlc108` → `WLC 108`), or insert its text
- **Document symbols**, **inlay hints** (off by default), and **links** (`gx` opens symbolics.dev)

## Install

With [lazy.nvim](https://lazy.folke.io) (Neovim 0.11 or later, and [Rust](https://rustup.rs) to build it):

```lua
{
  dir = '~/Dropbox/Development/projects/creed-lsp',
  main = 'creed',
  build = ':CreedBuild',
  ft = { 'markdown', 'text', 'typst' },
  cmd = { 'CreedRead', 'CreedGrep', 'CreedBuild' },
  opts = {
    -- What you call works, by their symbolics.dev ids
    ids = {
      lbcf1689 = '2LCF',             -- how it's written (this one is the default)
      wcf1646 = { 'WCF', 'West' },   -- the first is written, and the others work too
      lbcf1677 = false,              -- leave a work out
    },
  },
}
```

## Scripture proofs

With [logoxide.nvim](https://github.com/Logoxide/logoxide.nvim), its language server also attaches
to works' buffers, so hovering a proof text shows it, and go to definition opens it in your Bible.
The `attach` option names the servers (`{ 'logoxide' }`).

## How references are read

Case and spaces don't matter: `WLC108`, `wlc 108`, and `Westminster Larger Catechism 108` are the
same, and so are `2LCF 1.1`, `2lcf1:1`, `LBCF 1689 1.1`, and `2LCF chapter 1, paragraph 1`. Words
like `Q.`, `ch.`, `art.`, and `§`, Roman chapters (`WCF XXI.5`), ranges, and lists
(`WCF 1.1-3,5; 2.1`) work too, as do the Heidelberg's Lord's Days (`HC LD 7`).

Each work has its symbolics.dev id, abbreviation, title, and other names. Your `ids` come first,
so they can take a name from another work: `BC` is the Belgic Confession, until you say
`bc1695 = 'BC'`. A few names that are ordinary words (`BC`, `the apostles`) need a number after
them.

`WCF`, `2LCF`, `WLC`, and others have an original text and one in modern spelling. The names mean
the original; `modernized = true` makes them mean the modern one.

The built-in works are symbolics.dev's creeds, confessions, and catechisms, not its commentaries.

## Commands

- `:CreedRead 2lcf 1.1` opens a work at a place (`<Tab>` completes it), and `:CreedRead` alone
  chooses one from a list
- `:CreedGrep effectual calling` lists the paragraphs and questions with those words in the
  quickfix list; `"a phrase"` works, and so does a work first: `:CreedGrep wsc effectual calling`
- `:CreedBuild` builds the server

`:help creed` has every setting. `:checkhealth creed` helps if something doesn't work.

## Other editors

`creed-lsp` (`cargo install --path .`) speaks LSP over stdin and stdout, and takes the settings as
initialization options. Go to definition gives `creed://` documents, whose text the editor must
ask for with the `creed/document` request (`{ "uri": "creed://wlc" }` gives `{ title, text }`).

## How it searches

Go to references walks the workspace in parallel, skipping ignored and binary files, and keeps each
file's references in memory by its size and modification time, so the next search reads only what
changed. [topos](https://github.com/MasterTemple/topos-bible) and logoxide-lsp do the same (topos
also keeps them on disk, which pays for EPUBs and PDFs). heurisko's trigram index on disk is for
any words in gigabytes of books; notes don't need it, and the creeds' own texts (2 MB) are searched
whole in well under a tenth of a second.

## Development

- `cargo test` tests the server, and `tests/nvim/run.sh` the plugin in headless Neovim (and its
  menu in blink.cmp, if that's installed)
- `scripts/update-data.py` updates `data/symbolics.json` to symbolics.dev's live release
