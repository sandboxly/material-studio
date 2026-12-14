# Material Studio

A node-based editor for procedural, tileable PBR materials, with a live 3D preview drawn by
Langsommar's own renderer (its shaders, sun, sky, fog and grade), so a material looks there as it
will in the game. An MCP server lets an agent build and edit graphs while you watch.

| Crate | What it is |
|---|---|
| `ms-graph` | the graph's data model and its `.msgraph` file, no GPU or UI code |
| `ms-engine` | evaluates a graph on the GPU with wgpu compute shaders, cached by content hash; `collect_maps` gives the finished maps |
| `ms-export` | writes a material out: Langsommar's map set, or a Godot `.tres` with its PNGs |
| `ms-preview` | the live preview, through [langsommar-render](https://github.com/sandboxly/langsommar-render)'s `ls_render` |
| `ms-backend` | the application's logic with no Qt in it: workers, the preview's lifecycle, settings |
| `ms-mcp` | the MCP server |
| `ms-app` | the window (Qt, through cxx-qt) |
| `ms-uitest` | interface tests |

Arbor Studio bakes `.msgraph` documents through `ms-graph` and `ms-engine`.

## Building

`ms-preview` links the renderer by path, so check the repositories out side by side:

    dev/src/material-studio
    dev/src/gamedev/langsommar      # github.com/sandboxly/langsommar-render

then `cargo build --release`. `ms-app` also needs Qt 6.

## Licence

MIT or Apache-2.0, at your option (`LICENSE-MIT`, `LICENSE-APACHE`).
