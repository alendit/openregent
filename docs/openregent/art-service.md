# The art service: one lookup for every interface picture

`regent_draw::art` loads, scales, caches and replaces every picture
openregent and `regent_viewer` draw: panels, menus, the quest map and the
game view's sprites. No other code fetches a picture, so one rule (blank
frames, pixel snapping, stand-ins) holds everywhere. Two tests hold that:
`only_the_art_service_loads_interface_art` and
`only_the_art_service_makes_world_sprites` (`regent_draw/tests/art_service.rs`).
Save thumbnails and the minimap are their own textures.

## The design

```text
 draw code ──Want { picture, size, look }──> Art ──> Ready(texture)
                                              │       Pending(stand-in)
                    ┌─────────────────────────┼──────────────────────┐
                    ▼                         ▼                      ▼
             original archives        derived variants          overrides
             (catalogue, frames;      (xBRZ 2/3/4×, shrink,     (user folder)
              blank frames none)       tones, lit look, tiles)
                    └──────────── memory cache ── disk cache ────────┘
```

- **Key:** a typed `Want`: the picture (record, set, slot, frame, or a
  tile, or a derived source such as a map level or portrait), the target
  size in physical pixels, and the look (tone, glow, clip). `Want::of`
  names the source: an `art::ArtSource`, a hash of the archive paths, as
  ids repeat across archives (base and expansion `AP29` differ).
- **Answer:** `Ready(texture)` or `Pending(stand-in)`. The stand-in is
  the held size nearest by area, else the plain picture. A picture cached
  on disk with no stand-in is made at once (`disk::at_once`); otherwise in
  the task pool.
- **Policy in one place:** factor choice (`ui_upscale`), shrink, pixel
  snapping of a placed rect (`Snap::Edges` for menus, `Snap::Corner` for
  panels), the blank-frame rule (`FrameSource`), budgets, invalidation
  (pixel hash plus method version), dropping unused sizes.
- **Sources:** one `art::Art`, a Bevy resource. `Art::take` and `put`
  move one source's `art::Entries` to and from a shelf, so dropping a
  dataset's game art keeps the menus'; the menus' sources are pinned. A
  source's sized textures age only while it is drawn. Pictures are
  decoded again from their catalogue as asked; nothing else holds pixels.
- **Two front ends** over one shared layer: `art::ui` gives egui texture
  ids and window rectangles (`Art::get` takes a `Place`: a page's scale
  and origin); `art::world::Sprites` makes and keeps, per source, each
  tile's materials, each piece's layers, palette swaps (tints, a
  particle's glow, the fog's darkening) and the cursor's images. The
  map's scatter draws through it too.
- **Quest map levels** (`art/levels.rs`): levels ½×–4×, their tiles and
  lit patches are derived sources. A level is one disk file of its tiles
  and patches; the table and the map's own level are made from the
  menus' start, then 2× ahead; up to 2× kept for the session, 4× dropped
  off the map.
- **Disk cache:** LZ4 blocks of egui's pixels in parts of 1024 px behind
  a header (`disk::Header`), read in parallel. openregent gives the
  directory (`Art::cached`). Uploads are capped at 32 MB a frame. A warm
  2× quest map level loads in 12–35 ms.
- **Overrides:** `$XDG_DATA_HOME/openregent/art/`, files named as
  `regent_cli ui-dump` writes them (`regent_core::view::picture_file`),
  replace pictures (`regent_draw::art::over`). Quest map levels take no
  override: downloadable quests paste their buildings at the original
  map's pixels. See [game.md](game.md).
- **Stats:** `art::Stats`, from `Art::stats`. Log lines go through
  `tracing`; openregent sets the subscriber.

The service takes plain numbers, not openregent's types.

## Optional world texture detail

`--enhanced-textures` or the [Enhanced textures setting](enhancements.md) adds an RGB
texture for prepared frames. The game reads cached PNGs off the main
thread and uses original art for missing or damaged entries. Only the
offline command runs inference. No model weights ship with the game.
The shader keeps coverage and special operations on the index page. Palette
variants, translucent effects and UI pictures do not use the RGB page.

### Preprocess with Full x4plus

Run `openregent preprocess-textures` before starting the game. It reads
the base and expansion archives from the configured HD installation.
The default is all eligible world art. To populate one category, run
one of these commands.

```sh
openregent preprocess-textures --category terrain
openregent preprocess-textures --category buildings
openregent preprocess-textures --category heroes+monsters
openregent preprocess-textures --category trees+decorations
```

Use `--name` to create a separate set or extend an existing one.
The default name is `enhanced`. For example, these two runs prepare
a single set with terrain and buildings.

```sh
openregent preprocess-textures --name landscape --category terrain
openregent preprocess-textures --name landscape --category buildings
```

The character category includes every character's world animations.
Trees and decorations use the general unit records. The default `all`
also includes eligible solid frames from projectiles, overlays and particles.
The command follows attached effects and shares identical inputs between
categories. Interface art, palette effects and translucent rendering
keep their existing paths.

Use `--preview` to compare the original Royal Palace, Royal Gardens,
Day of Reckoning, Magic Bazaar and Wizards Guild crops with one recipe.
The preview uses the same filter on rendered RGB, so it approximates
the result of filtering individual textures before composition.
It writes `preview.png` in the current directory and caches the captures
under `preview-v1/` in the upscale cache. No source checkout is required.
Capturing scenes uses the embedded screenshot helper with Bash on macOS
or Bash, cage, wlr-randr and timeout on Linux. Windows users can run the
preprocessor without preview.

```sh
openregent preprocess-textures --preview --model anime-6b --strength 125 --scale 2 --passes 2 --sharpen 25
```

Replace `--preview` with `--name my-set` to prepare those settings for play.
Use the same settings when extending a set. Strength and sharpening take
percentages from 0 to 200 (defaults 100 and 0). Scale is 2 or 4 (default 4).
A second pass downsamples the first prediction to input size before rerunning.

The worker downloads the selected official Real-ESRGAN checkpoint
(`x4plus` by default, `anime-6b` or `realesr-animevideov3`) from GitHub
on first use and reuses it under `models/` in the upscale cache.
Pass `--weights FILE.pth` to supply it locally. Both paths check SHA-256.
Install [uv](https://docs.astral.sh/uv/) on PATH before preprocessing.
The first run needs network access to provision PyTorch, NumPy and Pillow.
With those packages cached, set `UV_OFFLINE=1` and supply the official
checkpoint with `--weights` or reuse the verified download. The worker
uses Metal FP16 when available and CPU FP32 otherwise. Gameplay needs
none of these dependencies.

By default Full x4plus runs once at 100% strength and stores the native 4×
RGB prediction as a lossless PNG. Allow several GiB for a full set.
Under the game cache, `upscale/texture-sets/<name>/manifest.toml` records
the format version, settings and completed categories. Adjacent PNGs
are keyed by input RGB hash and dimensions. Rerun with the same options
after an interruption to reuse completed files. The original game
archives are untouched.

Other tools can supply a set. The renderer reads only the version,
completed categories and output scale. For example, a 2× terrain set uses

```toml
version = 1
completed = ["terrain"]

[recipe]
scale = 2
```

Save 8-bit RGB PNGs at 2× or 4× the source dimensions, named
`<hash>-<width>x<height>.png` using the **source** dimensions. The hash is
64-bit FNV-1a in 16 lowercase hex digits over the original row-major RGB
bytes. For indexed sprites use the same palette and edge fill as
`art::texture_sets::sprite_rgb`. The built-in worker also records model
settings to check that resumed runs match.

The game scans for completed sets containing usable images
at startup. If none are available, the Enhancements tab omits both
texture controls. A single category is enough to enable them.

Choose a texture set, check Enhanced textures, save and
restart. The game saves the alias as `texture_set` in `[enhancements]`.
If the saved alias is absent the game uses `enhanced` when available,
otherwise the first available alias in alphabetical order. Disabling
textures leaves both the selection and cached files intact. Use
`--enhanced-textures=false` to disable the setting for one run.

The renderer restores alpha and special operations from the source art.
Terrain detail drops to 2× or lower for distant views to fit the sheet
budget. Missing frames use the original art. A terrain-only set leaves
sprites on the ordinary rendering path.
