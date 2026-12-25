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
- **Settings:** density, the angle of a fill, and the stitch length of a connection if the design sets it.

What doesn't, and Restitcher tells you:

- Embird's fill patterns and underlay
- The directions of the stitches in automatic columns, and the columns in a fill that is sewn as satin: Embird works those out by itself, so they are taken
  from the finished stitches in the file
- The style of an outline: it becomes a running line

## What it writes

> **Not tried in Embird yet.** The files are put together like Embird's own, but nobody has opened one in the program. Save your work, sew a test
> first, and please [say how it went](https://github.com/restitcher/restitcher-plugin-eof/issues).

It writes version 2, the oldest one: it only has shapes and settings, no finished stitches, so **Embird has to make the stitches itself**. The current Embird still
comes with a library of shapes in this version.

- **Fills** with their holes, density and angle; **satins** as columns, with their sides, the directions of the stitches and the density; **lines** as
  connections, with their stitch length; **manual stitches** point by point.
- A normal satin goes across twice where Embird's usual column goes once. It gets half the density number, so it needs as much thread as before.
- Pull compensation of a satin becomes part of its shape. A line that is sewn several times is drawn that often. A stop becomes a change to a second thread of the
  same color.
- Left to Embird, and Restitcher says so: underlay, where an object starts and ends, where the thread is cut, how long a stitch in a fill or satin may be.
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
before the objects is the same as in Embird's own, byte for byte, except what belongs to the design. That shows the files are complete, not that Embird sews
them well.

56 designs from another program were also saved as `.eof`, read back and sewn with Ink/Stitch: 43 pass `restitcher compare` against the same designs without
that detour, and 50 need within 10% as much thread. The rest differ mostly in underlay, thread cuts and stops. Embird took no part in this either.

What is missing: three or more designs saved by a current Embird, best with patterned fills, outlines sewn as satin, and lettering. Files from version 2 and 3
are only checked for shapes, order and colors.

## Tests

`cargo test`. After a change, also sew a design in the program you convert to and compare it with the original: stitch count, thread length and covered area.

## License

[MIT](LICENSE-MIT) or [Apache 2.0](LICENSE-APACHE), as you like.
