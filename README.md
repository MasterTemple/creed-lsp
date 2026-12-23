# creed-lsp

Complete, check, and read references to creeds, confessions, and catechisms as you write:
`2LCF 1.1`, `WLC 108`, `Heidelberg Lord's Day 1`.

It's a language server in Rust with a Neovim plugin. 26 works from
[symbolics.dev](https://symbolics.dev) are built in, so it works offline.

## Features

- **Completion** of works, chapters, paragraphs or questions, ranges (`2LCF 2.1-3`), and lists
  (`2LCF 2.1,3`), with each one's text beside it
- **Hover** for the text, its Scripture proofs, and the same teaching in other works
- **Go to definition** to open the whole work at that place
- **Go to references** to find everywhere your notes cite a paragraph, however it's written
- **Diagnostics** for references that don't exist (`WLC 197`: the WLC has 196 questions)
- **Code actions** to reformat a reference (`wlc108` → `WLC 108`) or insert its text as a quote
- **Document symbols**, **links** to symbolics.dev, and optional **inlay hints**

## Install

You need Neovim 0.11 or later, and [Rust](https://rustup.rs) to build the server. With
[lazy.nvim](https://lazy.folke.io):

```lua
{
  'MasterTemple/creed-lsp',
  main = 'creed',
  build = ':CreedBuild',
  ft = { 'markdown', 'text', 'typst' },
  cmd = { 'CreedRead', 'CreedGrep', 'CreedBuild' },
  opts = {},
}
```

Then type `wsc 1` in a Markdown file. If nothing happens, run `:checkhealth creed`.

## Choose your works

By default every work is suggested under its usual name. `ids` changes what works are called, and
`only_ids` limits suggestions to the works you list there:

```lua
opts = {
  ids = {
    lbcf1689 = '2LCF',            -- write it this way
    wcf1646 = { 'WCF', 'West' },  -- write the first, and recognize the others too
    wsc = true,                   -- keep its usual name
    lbcf1677 = false,             -- leave it out entirely
  },
  only_ids = true,                -- suggest only 2LCF, WCF, and WSC
}
```

`only_ids` affects only completion: a reference to another work, like `HC 1`, still has hover,
diagnostics, and the rest.

<details>
<summary>Every work's id</summary>

| Id | Written | Work |
| --- | --- | --- |
| `lbcf1689` | 2LCF | Second London Baptist Confession of Faith (1689) |
| `lbcf1677` | 2LCF 1677 | Second London Baptist Confession of Faith (first printing) (1677) |
| `phila1742` | PCF | Philadelphia Confession of Faith (1742) |
| `flcf1644` | 1LCF | First London Baptist Confession of Faith (1644) |
| `flcf1646` | flcf1646 | First London Baptist Confession of Faith (second edition) (1646) |
| `augsburg1530` | AC | Augsburg Confession (1530) |
| `articles1571` | 39 Articles | Thirty-Nine Articles (1571) |
| `belgic1561` | BC | Belgic Confession (1561) |
| `dort1619` | CD | Canons of Dort (1619) |
| `wcf1646` | WCF | Westminster Confession of Faith (1646) |
| `wcf1788` | WCF 1788 | Westminster Confession of Faith (American revision, 1788) |
| `savoy1658` | Savoy | Savoy Declaration of Faith and Order (1658) |
| `standard1660` | Standard Confession | Standard Confession (1660) |
| `orthodox1679` | Orthodox Creed | Orthodox Creed (1679) |
| `nhcf1833` | NHCF | New Hampshire Confession of Faith (1833) |
| `aoc1680` | AOC | An Orthodox Catechism (1680) |
| `bc1695` | Baptist Catechism | The Baptist Catechism (1695) |
| `spurgeon1855` | Spurgeon’s Catechism | Spurgeon’s Catechism (1855) |
| `heidelberg` | HC | Heidelberg Catechism (1563) |
| `wlc` | WLC | Westminster Larger Catechism (1647) |
| `wsc` | WSC | Westminster Shorter Catechism (1647) |
| `apostles` | Apostles’ Creed | Apostles’ Creed |
| `athanasian` | Athanasian Creed | Athanasian Creed |
| `nicene` | Creed of Nicaea | Creed of Nicaea (325) |
| `nicene381` | Nicene Creed | Nicene Creed (381) |
| `chalcedon451` | Chalcedonian Definition | Chalcedonian Definition (451) |

`lbcf1689`, `wcf1646`, `savoy1658`, `aoc1680`, `bc1695`, `wlc`, and `wsc` also have a text in modern
spelling, whose id ends in `-modernized` (`wsc-modernized`). `WSC` means the original, unless you
set `modernized = true`.

</details>

`:help creed` has the other settings: how references are written, what hover shows, inlay hints,
and templates for inserted text.

## Commands

| Command | |
| --- | --- |
| `:CreedRead 2lcf 1.1` | Open a work at a place. Without one, choose a work from a list |
| `:CreedGrep effectual calling` | List the paragraphs and questions with all these words |
| `:CreedGrep wsc "effectual calling"` | Search one work, for a phrase |
| `:CreedBuild` | Build the server |

## What it recognizes

- **Any case and spacing**: `WLC108`, `wlc 108`, `Westminster Larger Catechism 108`
- **Any common style**: `2LCF 1.1`, `2lcf1:1`, `2LCF chapter 1, paragraph 1`, `WCF XXI.5`,
  `WLC Q. 108`
- **Ranges and lists**: `WCF 1.1-3,5; 2.1`
- **Lord's Days** of the Heidelberg: `HC LD 7`

Names that are also ordinary words (`BC`, `the apostles`) need a number after them.

## Scripture proofs

If you use [logoxide.nvim](https://github.com/Logoxide/logoxide.nvim), it's attached to the works
you open, so hover and go to definition work on their proof texts too.

## Other editors

Install the server with `cargo install --git https://github.com/MasterTemple/creed-lsp`, and set
your editor to run `creed-lsp`, which speaks LSP over stdin and stdout. Settings are initialization
options, with hyphens in their names:

```json
{ "ids": { "lbcf1689": "2LCF", "wsc": true }, "only-ids": true }
```

Go to definition gives `creed://` documents. To show them, the editor must ask for their text with
the `creed/document` request: `{ "uri": "creed://wlc" }` gives `{ "title", "text" }`.

## Development

- `cargo test` tests the server
- `tests/nvim/run.sh` tests the plugin in headless Neovim
- `scripts/update-data.py` updates the texts from symbolics.dev

## License

[CC0](LICENSE): public domain. So are the texts.
