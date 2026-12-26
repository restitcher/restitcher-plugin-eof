# restitcher-plugin-eof

Moves Embird Studio designs (`.eof`) to other embroidery programs, and designs from other programs to Embird Studio. A plugin for [Restitcher](https://github.com/restitcher/restitcher).

> **No affiliation.** This is an independent project. It is not affiliated with, endorsed by or supported by the makers of Embird, or any other
> company. Names and trademarks belong to their owners and are only used to say which files are meant.

For your own designs and for designs you may edit.

## Install

1. Download the file for your system from the [releases](https://github.com/restitcher/restitcher-plugin-eof/releases): `windows-x64.exe`, `macos`, `linux-x64`
   or `linux-arm64`. If yours isn't there, build it (below).
2. Drop it on the Restitcher window and choose "Add it".

Without the app: `restitcher add-plugin FILE`, then `restitcher convert design.eof design.svg` or `restitcher convert design.svg design.eof`.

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
- **Settings:** density, pull compensation, the angle of a fill, and the stitch length of an outline or connection if the design sets it.

What doesn't, and Restitcher tells you:

- Embird's fill patterns, and how far an underlay stays from the edge
- The directions of the stitches in automatic columns, and the columns in a fill that is sewn as satin: Embird works those out by itself, so they are taken
  from the finished stitches in the file
- The style of an outline: it becomes a running line, unless it is Embird's single or triple stitch

## What it writes

> **Opened in Embird, not sewn on a machine yet.** Embird 2026 (Studio) opens the files and makes stitches from them, see [below](#how-well-it-does).
> Sew a test first, and please [say how it went](https://github.com/restitcher/restitcher-plugin-eof/issues).

It writes version 2, the oldest one: it only has shapes and settings, no finished stitches, so **Embird makes the stitches itself**. To open a file: in
Embird Editor, Insert > Studio or Sfumato Design, then select everything and generate the stitches.

- **Fills** with their holes, density and angle; **satins** as columns, with their sides, the directions of the stitches and the density; **lines** as
  outlines with a single or triple stitch and their stitch length; **manual stitches** point by point.
- **Place on the hoop:** the middle of the page is the middle of the hoop. A design that was put somewhere else stays there.
- **Underlay:** center, edge and zigzag, with the distance of the zigzag. How far it stays from the edge is up to Embird.
- **Pull compensation**, in steps of 0.1 mm. If the two sides of a satin differ, it becomes part of the shape.
- A satin that isn't one plain column, with branches for example, becomes an automatic column: Embird finds the directions of the stitches.
- A satin of parallel lines becomes a zigzag that needs as much thread. A line that is sewn several times is drawn that often. A stop becomes a change to a
  second thread of the same color.
- **Embird cuts the thread more often:** wherever the next object doesn't start exactly where the last one ended. To avoid a cut, draw a connection there.
- Left to Embird, and Restitcher says so: where an object starts and ends, how long a stitch in a fill or satin may be.
- Up to 540 x 540 mm and 49 threads.

How the files are put together is in [`src/file.rs`](src/file.rs). It was worked out from sample files and
Embird's public manual; no part of the program is used. The samples are not in this repository: the files for the tests are built in code.

## How well it does

Restitcher has a [bar for plugins](https://github.com/restitcher/restitcher/blob/main/docs/PLUGINS.md#the-bar): at least five different designs, sewn before
and after, have to pass `restitcher compare`. **This plugin doesn't pass it yet:** only version 26 files have Embird's own stitches to compare with, and only two
were available (December 2026):

- One passes: 98% of the same area, stitch directions 3 degrees off.
- The other fails in one place: a fill with an Embird pattern has less thread in the middle, because a plain fill is used instead. Restitcher warns about that.

For writing, all 56 sample files of version 2, 3 and 26 were written again and read back: every shape is within 0.012 mm. In files of version 2.0 everything
before the objects is the same as in Embird's own, byte for byte, except what belongs to the design.

**In Embird 2026** we opened a drawing of our own, a satin with branches and six designs from another program (17 to 117 objects). In Embird's own SVG export of the
drawing and the six designs, the number of objects, their order, their colors and the box around each one are the same as in our files. Embird's stitches add up to 0.92
to 1.07 times the length of the original stitches. It cuts the thread 14 to 114 times where the originals have 7 to 41 cuts. We haven't exported stitches from Embird, so
`restitcher compare` hasn't been run on its stitches.

56 designs from another program were also saved as `.eof`, read back and sewn with Ink/Stitch: 43 pass `restitcher compare` against the same designs without
that detour, and 55 need within 10% as much thread (2% off on average). The rest differ mostly in thread cuts and stops.

What is missing: three or more designs saved by a current Embird, best with patterned fills, outlines sewn as satin, and lettering. Files from version 2 and 3
are only checked for shapes, order and colors.

## Tests

`cargo test`. After a change, also sew a design in the program you convert to and compare it with the original: stitch count, thread length and covered area.

## License

[MIT](LICENSE-MIT) or [Apache 2.0](LICENSE-APACHE), as you like.
