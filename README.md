# restitcher-plugin-eof

Opens Embird Studio designs (`.eof`) in [Restitcher](https://github.com/restitcher/restitcher), which can then save them for other embroidery programs.

> **No affiliation.** This is an independent project. It is not affiliated with, endorsed by or supported by the makers of Embird, or any other
> company. Names and trademarks belong to their owners and are only used to say which files are meant.

For your own designs and for designs you may edit.

## Install

1. Download the file for your system from the [releases](https://github.com/restitcher/restitcher-plugin-eof/releases): `windows-x64.exe`, `macos`, `linux-x64`
   or `linux-arm64`. If yours isn't there, build it (below).
2. Drop it on the Restitcher window and choose "Add it".

Without the app: `restitcher add-plugin FILE`, then `restitcher convert design.eof design.svg`.

The downloads are not signed. `SHA256SUMS.txt` on the release page shows whether one arrived intact.

**To build it,** put the Restitcher sources next to this folder, in a folder called `restitcher`, and run `cargo build --release`. The program is then in
`target/release`.

## Which files

| Version of the file | |
| --- | --- |
| 2 and 3 | yes |
| 6 | no, its shapes are stored in a way that isn't known |
| 26 (current) | yes, but only two sample files were available, so expect surprises |

The first line of the file says which version it is. If you have a current Embird, open an older design there and save it again.

## What comes over

- **Fills, columns, outlines, connections and manual stitches** as shapes you can edit and resize, in the order they are sewn, with their colors.
- **Settings:** density, the angle of a fill, and the stitch length of a connection if the design sets it.

What doesn't, and Restitcher tells you:

- Embird's fill patterns and underlay
- The directions of the stitches in automatic columns, and the columns in a fill that is sewn as satin: Embird works those out by itself. In version 26 they are
  taken from the finished stitches in the file. Version 2 and 3 have none, so check the angles of columns there.
- The style of an outline: it becomes a running line

It only reads; it can't save `.eof` files. How the files are put together is in [`src/file.rs`](src/file.rs). It was worked out from sample files and
Embird's public manual; no part of the program is used. The samples are not in this repository: the files for the tests are built in code.

## How well it does

Restitcher has a [bar for plugins](https://github.com/restitcher/restitcher/blob/main/docs/PLUGINS.md#the-bar): at least five different designs, sewn before
and after, have to pass `restitcher compare`. **This plugin doesn't pass it yet:** only version 26 files have Embird's own stitches to compare with, and only two
were available (December 2026):

- One passes: 98% of the same area, stitch directions 3 degrees off.
- The other fails in one place: a fill with an Embird pattern has less thread in the middle, because a plain fill is used instead. Restitcher warns about that.

What is missing: three or more designs saved by a current Embird, best with patterned fills, outlines sewn as satin, and lettering. Files from version 2 and 3
are only checked for shapes, order and colors.

## Tests

`cargo test`. After a change, also sew a design in the program you convert to and compare it with the original: stitch count, thread length and covered area.

## License

[MIT](LICENSE-MIT) or [Apache 2.0](LICENSE-APACHE), as you like.
