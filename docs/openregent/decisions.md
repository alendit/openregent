# Structural decisions

- **Archive bytes are leaked, once per file.** `view` borrows; a Bevy
  `Resource` must be `'static`. `regent_draw::data::archives` reads each
  file once and leaks it, so a `Catalogue<'static>` is `Send + Sync`, and a
  corpus opened again reads nothing; the corpus's own index is freed with
  it. Videos and sounds stay on disk, read as they play
  ([formats/README.md](../formats/README.md#what-openregent-holds-in-memory)). The GPL `Program` is leaked the same way, once per image list, as
  `Vm` borrows it. A game's own state is owned: `Game` holds its `Vm` and
  a `sim::host::Held` world. No `unsafe`, no self-referential crate, no `Arc` rework.
- **The camera owns magnification.** [`aim`](../../crates/regent_draw/src/stage.rs)
  writes `pan` into the world camera's translation and `1 / zoom` into its
  orthographic scale; everything else spawns at true position, scale one. So
  the map view rewrites no transforms per frame, the painter's cursor goes
  through one transform, and zoom-about-pointer is four lines.
- **Marker component, not `With<Camera2d>`.** Two cameras exist (world,
  egui); Bevy skips a system whose `Single` is ambiguous, with no warning.
  `Without<EguiContext>` is ambiguous before `bevy_egui` inserts it. Tested
  windowless: both cameras, one system; only the marked camera follows the pan.
- **The world camera is 3D, its picture the 2D one's.** A `Camera3d`
  (`stage::eye`): orthographic with 2D's depth range, no MSAA,
  tonemapping, deband dither or HDR; so is the tracking window's. It is
  unturned: x, y the screen's, z the draw depth, as 2D's. The ground's
  meshes are flat, at their rung; culled by their screen footprint
  (`redraw::grounded`).
  Order and pixels are 2D's: no pixel differed against a 2D build
  over the cases compared. Bevy 3D keeps a transparent item's mesh
  centre from its queue, as 2D kept its z: `sort::rekey` moves it each
  frame. Hit point bars are a sprite and a 3D quad at once: the 3D world
  camera draws the quad, the 2D shown camera the sprite, its key the
  queue's z, moved each frame too (`sort::rekey_2d`), so a frame never
  draws over its fill. The shown, EASU and egui cameras stay 2D: they
  draw quads and panels, not the world.
  Cost: with Bevy 0.20's indirect draws a frame costs far more than 2D's,
  as each sprite, its own material, is its own batch, and GPU culling
  pays buffer writes, bind groups and compute passes per batch. The 3D
  cameras draw without them (`NoIndirectDrawing`), and light clusters
  are worked out on the CPU (`stage::clusters`): about 1.2 to 1.3 times
  2D. Bevy's CPU instance builder would match 2D, but draws no binned
  (opaque, cutout) mesh unless `GpuPreprocessingSupport` is forced to
  `None` each frame (**Inferred**: a Bevy 0.20 bug).
- **Screen↔world are a pair on `View`**, both from the camera's `pan` and
  `zoom`. Windowless tests: they invert; zoom about a point holds it still at
  three positions and three factors; zoom reaches the camera as the scale's
  reciprocal; a drag holds its grab point at four magnifications either side of
  1 (at 1, adding screen pixels to a world pan is wrong but invisible).
- **Labels are egui's.** Drawing systems give a world position; the panel pass
  projects and paints it at a real point size, dark then light. Countering zoom
  on a `Text2d` blurs or re-rasterises.
- **Panel widths are arithmetic**: characters × glyph width from the font.
  `WIDEST_ROW` = 74 columns (detail tables, art layer cell-count line);
  `MAP_COLUMNS` = 37 for the map panel. One panel id per subject: egui stores
  width per id.
- **A widget truncates only to the width offered.** `selectable_label` extends
  instead of wrapping, and the scroll area and panel follow. `TextWrapMode::Truncate`
  alone does nothing: the row must be two columns, one fixed, one taking the
  rest, with the wrap mode set inside the scroll area so prose above still wraps.
- A wrong shader and a wrong decode look alike; a stock `Image` is the plain-RGBA
  reference for the indexed material.
- Exported images are game assets; keep them out of the repository.
- **Rust readers, not Kaitai.** Rust is the reimplementation language, so
  no spec-to-code gap. Kaitai cannot dispatch a payload type on the owning
  chunk's tag, as `.cam` needs, nor express GPL bytecode; its Rust target
  is immature; zero-copy matters for the 92 MB `maindata.cam`. Lost: a
  language-neutral spec, which the markdown covers.
- **Save compatibility is not a goal.** openregent writes and loads its
  own saves only ([saves.md](saves.md)); the `.gmp` reader stays as a
  format reference.
- **Bevy for anything that draws** ([game.md](game.md)).
- **The map generator reproduces HD only**: it is held to Windows-made maps.
- **The VM runs `.bcd`, with no second IR.** An operator's result depends
  on the type of the slot it writes to, and the compiler picks those
  types, so an IR without them computes other numbers. `.bcd` is also what
  the engine runs, and it runs images shipped without source. Records are
  decoded once into an execution form: operands resolved, jumps as
  indices, source lines kept. An IR, if needed, goes inside the compiler,
  between the AST and `emit`, where byte identity proves it.
