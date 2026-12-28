# retro.dll

The classic Windows Media Player visualizers for Backline: Ryan Circelli's
[wmp-legacy-visualizers](https://github.com/ryancircelli/wmp-legacy-visualizers) (MIT, see
`LICENSE-wmp-legacy-visualizers.txt`), run in V8. Backline doesn't link this library: it downloads it from its site the
first time one is picked (`backline/src/ui/retro.rs`), and the release workflow builds it and puts it there.

- `src/lib.rs`: the C interface Backline calls (one thread).
- `retro.js`: the engine and `js/entry.ts` (Backline's bridge) in one script. Generated: don't edit.
- `presets.txt`: every preset the bundle has (family key, number, family, name), which Backline's menu reads. Generated
  with `retro.js`.
- `js/stubs/`: stand-ins for the two files of Goom's folder the rest imports. Goom's port is under the LGPL, so it's left
  out.

## Rebuilding the bundle

Made from the engine at commit `cc79d5f` (2026-11-05). With Node 24 and the TypeScript package (VS Code ships one in
`resources/app/extensions/node_modules/typescript`):

```
node js/bundle.mjs <typescript package folder> <wmp-legacy-visualizers>/visualizers/src retro.js presets.txt
```

Then bump `VERSION` in `src/lib.rs` and in `backline/src/ui/retro.rs` (a new version is a new file on the site and on
disk), and build: `cargo build --release` here.

## The browser's pictures

`thumbs-<n>.zip` holds a still of every preset (`<family key>-<number>.jpg`, 240x135), made once to a real song so
nobody's computer has to make them. The site carries it beside `retro.zip`; Backline takes it the first time its
visualizer browser opens, in over any pictures it made itself, and makes them only when it can't get it. To make a new
set (after a new bundle, say), from `backline/`:

```
ffmpeg -i <a busy song> -f f32le -ac 2 -ar 44100 song.f32
BACKLINE_HOME=<empty folder> BACKLINE_RETRO_DLL=<retro.dll> BACKLINE_THUMB_PCM=song.f32 \
  BACKLINE_RETRO_THUMBS_URL=http://127.0.0.1:9/none cargo test --bin backline makes_every_picture -- --ignored
```

then zip the JPEGs in `<folder>/tools/retro-thumbs-<VERSION>/` as `thumbs-<n+1>.zip` here, remove the old zip, and
bump `THUMB_SET` in `backline/src/ui/retro.rs`. Set 1 was made to Azealia Banks' "Wut U Do". Set 2 is set 1 without Picture Viz, plus Backline's own Rose Garden designs (drawn by the graphics card, not this
engine: taken from test copies at 640x360 with BACKLINE_SPEC_SHOT and scaled down). Set 3 is set 2 with those
taken again after Flyover, Tunnel and Globe were redone.
