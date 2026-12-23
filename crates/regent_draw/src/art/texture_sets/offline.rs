//! Offline Real-ESRGAN cache. Inputs use the same palette and edge fill as play.
use super::{ground_rgb, sprite_rgb};
use regent_core::content::{
    dataset::{Bytecode, Datasets, Install},
    imagery,
    terrain::Terrain,
    unit::Unit,
};
use regent_core::data::{
    catalogue::{Catalogue, Library},
    desc::UnitKind,
    fnv,
};
use regent_core::view::{Sprite, raster::blend};
use std::{
    collections::{BTreeMap, BTreeSet},
    io::{Cursor, Write},
    path::Path,
    process::{Command, Stdio},
};

const VERSION: u8 = 1;
pub const DEFAULT_SET: &str = "enhanced";
const SETS: &str = "texture-sets";

fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.trim() == name
        && !matches!(name, "." | "..")
        && !name.contains(['/', '\\', ':'])
        && !name.chars().any(char::is_control)
}

pub(super) fn directory(cache: &Path, name: &str) -> Result<std::path::PathBuf, String> {
    if !valid_name(name) {
        return Err("Use a nonempty texture set name without path separators, surrounding whitespace or control characters".into());
    }
    Ok(cache.join(SETS).join(name))
}

// A completion marker alone can survive a manually emptied cache. Validate
// one real frame; each remaining frame is checked on demand.
pub(super) fn available(dir: &Path) -> Option<Manifest<Dimensions>> {
    let manifest = Manifest::<Dimensions>::read(dir).ok()?;
    if manifest.completed.is_empty() || !matches!(manifest.recipe.scale, 2 | 4) {
        return None;
    }
    let factor = usize::from(manifest.recipe.scale);
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .any(|entry| {
            let file = entry.file_name();
            let Some((hash, shape)) = file
                .to_str()
                .and_then(|s| s.strip_suffix(".png"))
                .and_then(|s| s.split_once('-'))
            else {
                return false;
            };
            if hash.len() != 16 || u64::from_str_radix(hash, 16).is_err() {
                return false;
            }
            let Some((w, h)) = shape.split_once('x') else {
                return false;
            };
            let (Ok(w), Ok(h)) = (w.parse::<usize>(), h.parse::<usize>()) else {
                return false;
            };
            (1..=2048).contains(&w)
                && (1..=2048).contains(&h)
                && load(&entry.path(), w, h, factor).is_some()
        })
        .then_some(manifest)
}

#[must_use]
pub fn names(cache: &Path) -> Vec<String> {
    let mut names = vec![DEFAULT_SET.to_owned()];
    for entry in std::fs::read_dir(cache.join(SETS))
        .into_iter()
        .flatten()
        .flatten()
    {
        if let Ok(name) = entry.file_name().into_string()
            && name != DEFAULT_SET
            && valid_name(&name)
        {
            names.push(name);
        }
    }
    names[1..].sort();
    names.retain(|name| directory(cache, name).is_ok_and(|dir| available(&dir).is_some()));
    names
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
#[cfg_attr(feature = "clap", derive(clap::ValueEnum))]
pub enum Category {
    All,
    Terrain,
    Buildings,
    #[cfg_attr(feature = "clap", value(name = "heroes+monsters"))]
    #[serde(rename = "heroes+monsters")]
    HeroesMonsters,
    #[cfg_attr(feature = "clap", value(name = "trees+decorations"))]
    #[serde(rename = "trees+decorations")]
    TreesDecorations,
}

pub(super) fn filename(rgb: &[[u8; 3]], w: usize) -> String {
    let hash = fnv::fold(fnv::START, rgb.as_flattened().iter().copied());
    format!("{hash:016x}-{w}x{}.png", rgb.len() / w)
}

pub(super) fn load(path: &Path, w: usize, h: usize, factor: usize) -> Option<Vec<[u8; 4]>> {
    let bytes = std::fs::read(path).ok()?;
    let mut reader = png::Decoder::new(Cursor::new(bytes)).read_info().ok()?;
    let info = reader.info();
    if info.width as usize != factor * w
        || info.height as usize != factor * h
        || info.color_type != png::ColorType::Rgb
        || info.bit_depth != png::BitDepth::Eight
    {
        return None;
    }
    let mut buf = vec![0; w * h * factor * factor * 3];
    reader.next_frame(&mut buf).ok()?;
    reader.finish().ok()?;
    Some(
        buf.as_chunks::<3>()
            .0
            .iter()
            .map(|p| [p[0], p[1], p[2], 255])
            .collect(),
    )
}

/// Same-size frames share a GPU dispatch, with a separate batch dimension.
type Batch = BTreeMap<(usize, usize), Vec<(String, Vec<[u8; 3]>)>>;

fn collect(
    cat: &Catalogue<'_>,
    category: Category,
    mut add: impl FnMut(usize, Vec<[u8; 3]>),
) -> Result<(), String> {
    if matches!(category, Category::All | Category::Terrain) {
        let mut archives = BTreeSet::new();
        for (at, _) in cat.tagged(b"DTRN") {
            let terrain = Terrain::at(cat, at).map_err(|e| e.to_string())?;
            if let Some(t) = terrain.tileset
                && archives.insert(t.archive)
            {
                for i in 0..cat.chunk_len(t.archive, b"TILE") {
                    if let Some(Ok(f)) = Sprite::at(cat, t.archive, i)
                        && (f.width, f.height) == crate::terrain::CELL
                    {
                        add(usize::from(f.width), ground_rgb(&f.rgba()));
                    }
                }
            }
        }
    }
    if category == Category::Terrain {
        return Ok(());
    }
    let mut tiles = BTreeSet::new();
    let codes: BTreeSet<_> = cat.tagged(b"DUNT").map(|(_, r)| r.id).collect();
    for code in codes {
        let Some(unit) = Unit::find(cat, code) else {
            continue;
        };
        let unit = unit.map_err(|e| format!("{code}: {e}"))?;
        let group = match unit.kind {
            Some(UnitKind::Character) => Category::HeroesMonsters,
            Some(UnitKind::Building) => Category::Buildings,
            Some(UnitKind::General) => Category::TreesDecorations,
            _ => Category::All,
        };
        if category != Category::All && group != category {
            continue;
        }
        for set in &unit.animations {
            if !crate::map::sheet::world(set.kind) {
                continue;
            }
            for pose in &set.poses {
                tiles.extend(pose.frames.iter().filter_map(imagery::FrameSource::tile));
                for entry in &pose.effects {
                    if let Some(effect) = imagery::effect(cat, entry) {
                        for p in &effect.poses {
                            tiles.extend(p.frames.iter().filter_map(imagery::FrameSource::tile));
                        }
                    }
                }
            }
        }
    }
    for (archive, index) in tiles {
        let Some(frame) = Sprite::at(cat, archive, index) else {
            continue;
        };
        let f = frame.map_err(|e| e.to_string())?;
        if let Some((image, palette)) = crate::texture::indices(&f)
            && blend::alphas(f.mode, f.level, palette).is_none()
            && let Some(rgb) = sprite_rgb(
                image.data.as_deref().unwrap(),
                usize::from(f.width),
                palette,
            )
        {
            add(usize::from(f.width), rgb);
        }
    }
    Ok(())
}

#[derive(Clone, Debug)]
#[cfg_attr(feature = "clap", derive(clap::Args))]
pub struct Options {
    /// Write preview.png in the current directory without modifying any texture set
    #[cfg_attr(feature = "clap", arg(long))]
    pub preview: bool,
    /// Official checkpoint to use instead of downloading
    #[cfg_attr(feature = "clap", arg(long))]
    pub weights: Option<std::path::PathBuf>,
    #[cfg_attr(feature = "clap", command(flatten))]
    recipe: Recipe,
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "clap", derive(clap::Args))]
pub(super) struct Recipe {
    #[cfg_attr(feature="clap", arg(long, default_value="x4plus", value_parser=["x4plus","anime-6b","realesr-animevideov3"]))]
    pub model: String,
    /// Enhancement strength in percent
    #[cfg_attr(feature="clap", arg(long, default_value_t=100, value_parser=clap::value_parser!(u8).range(0..=200)))]
    pub strength: u8,
    /// Output scale, 2 or 4
    #[cfg_attr(feature = "clap", arg(long, default_value_t = 4))]
    pub scale: u8,
    #[cfg_attr(feature="clap", arg(long, default_value_t=1, value_parser=clap::value_parser!(u8).range(1..=2)))]
    pub passes: u8,
    /// Unsharp mask amount in percent
    #[cfg_attr(feature="clap", arg(long, default_value_t=0, value_parser=clap::value_parser!(u8).range(0..=200)))]
    pub sharpen: u8,
}

// Rendering only needs the scale. Other generators may record different settings.
#[derive(serde::Deserialize)]
pub(super) struct Dimensions {
    pub scale: u8,
}

#[derive(serde::Serialize, serde::Deserialize)]
pub(super) struct Manifest<R> {
    version: u8,
    pub recipe: R,
    pub completed: Vec<Category>,
}

impl<R: serde::de::DeserializeOwned> Manifest<R> {
    fn read(dir: &Path) -> Result<Self, String> {
        let path = dir.join("manifest.toml");
        let text =
            std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let data: Self = toml::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
        if data.version != VERSION {
            return Err(format!("Unsupported texture set at {}", dir.display()));
        }
        Ok(data)
    }
}

impl Manifest<Recipe> {
    fn save(&self, dir: &Path) -> Result<(), String> {
        let text = toml::to_string(self).map_err(|e| e.to_string())?;
        super::super::disk::store(&dir.join("manifest.toml"), text.as_bytes())
    }
}

fn worker(cache: &Path, options: &Options) -> Command {
    let recipe = &options.recipe;
    let factor = recipe.scale;
    let selected = format!(
        "{factor} {} {} {} {}",
        recipe.model, recipe.strength, recipe.passes, recipe.sharpen
    );
    let worker = include_str!("../../../../../tools/preprocess_textures.py");
    let mut cmd = Command::new("uv");
    cmd.args([
        "run",
        "--no-project",
        "--with",
        "torch>=2.6",
        "--with",
        "numpy",
        "--with",
        "pillow>=10.1",
        "python",
        "-I",
        "-B",
        "-c",
    ])
    .arg(worker)
    .arg(cache.join("models"))
    .arg(options.weights.as_deref().unwrap_or(Path::new("")))
    .arg(&selected);

    cmd
}

/// Prepare both datasets. A complete PNG is the unit of resumption.
///
/// # Errors
/// Returns an error for incompatible sets, unreadable game data or worker failures.
pub fn preprocess(
    hd: &Path,
    cache: &Path,
    category: Category,
    options: &Options,
    name: &str,
) -> Result<(), String> {
    let recipe = &options.recipe;
    let factor = usize::from(recipe.scale);
    if !matches!(factor, 2 | 4) {
        return Err("Expected scale 2 or 4".into());
    }
    let mut cmd = worker(cache, options);
    if options.preview {
        let status = cmd
            .arg("--preview")
            .env(
                "OPENREGENT_SHOT_SCRIPT",
                include_str!("../../../../../tools/shot.sh"),
            )
            .arg(std::env::current_exe().map_err(|e| e.to_string())?)
            .env("MAJESTY_HD", hd)
            .status()
            .map_err(|e| format!("Cannot start uv ({e}). Install uv and check PATH."))?;
        return if status.success() {
            Ok(())
        } else {
            Err(format!("Preview failed ({status})"))
        };
    }
    let dir = directory(cache, name)?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let mut manifest = if dir
        .join("manifest.toml")
        .try_exists()
        .map_err(|e| e.to_string())?
    {
        let data = Manifest::<Recipe>::read(&dir)?;
        if data.recipe != *recipe {
            return Err(format!(
                "Set {name} has different settings. Choose another --name."
            ));
        }
        data
    } else {
        let data = Manifest {
            version: VERSION,
            recipe: recipe.clone(),
            completed: Vec::new(),
        };
        data.save(&dir)?;
        data
    };
    let mut seen = BTreeSet::new();
    let mut batches = Batch::new();
    for dataset in [Datasets::Base, Datasets::Expansion] {
        let files = Install::new(hd, Bytecode::Install)
            .files(dataset)
            .map_err(|e| e.to_string())?
            .archives;
        let library = Library::from_files(&files).map_err(|e| e.to_string())?;
        let cat = library.catalogue().map_err(|e| e.to_string())?;
        collect(&cat, category, |w, rgb| {
            let h = rgb.len() / w;
            let name = filename(&rgb, w);
            if seen.insert(name.clone()) && load(&dir.join(&name), w, h, factor).is_none() {
                batches.entry((w, h)).or_default().push((name, rgb));
            }
        })?;
    }
    let total: usize = batches.values().map(Vec::len).sum();
    let pixels: usize = batches.iter().map(|((w, h), v)| w * h * v.len()).sum();
    println!(
        "{name} · {category:?}: {} unique, {total} missing ({pixels} input pixels), {}",
        seen.len(),
        dir.display()
    );
    if seen.is_empty() {
        return Err("No matching textures found".into());
    }
    if total > 0 {
        let mut child = cmd
            .arg(&dir)
            .arg(total.to_string())
            .stdin(Stdio::piped())
            .spawn()
            .map_err(|e| format!("Cannot start uv ({e}). Install uv and check PATH."))?;
        let sent = send(
            child.stdin.take().ok_or("Worker input unavailable")?,
            batches,
        );
        let status = child.wait().map_err(|e| e.to_string())?;
        if !status.success() {
            return Err(format!(
                "Texture preprocessing failed ({status}). Rerun to resume."
            ));
        }
        sent.map_err(|e| e.to_string())?;
    }
    if category == Category::All {
        manifest.completed = vec![Category::All];
    } else if !manifest.completed.contains(&Category::All)
        && !manifest.completed.contains(&category)
    {
        manifest.completed.push(category);
    }
    manifest.save(&dir)
}

fn send(mut input: impl Write, batches: Batch) -> std::io::Result<()> {
    for ((w, h), items) in batches {
        for chunk in items.chunks((65536 / (w * h)).clamp(1, 32)) {
            write!(input, "{w} {h}")?;
            for (name, _) in chunk {
                write!(input, " {name}")?;
            }
            writeln!(input)?;
            for (_, rgb) in chunk {
                input.write_all(rgb.as_flattened())?;
            }
        }
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::art::texture_sets::TextureSet;

    #[test]
    fn only_a_ready_profile_selects_fourfold_rgb_and_preserves_coverage() {
        let root = crate::art::disk::tests().join(format!("offline-{}", std::process::id()));
        let dir = directory(&root, DEFAULT_SET).unwrap();
        let mut manifest = Manifest {
            version: VERSION,
            recipe: Recipe {
                scale: 4,
                model: "x4plus".into(),
                strength: 100,
                passes: 1,
                sharpen: 0,
            },
            completed: vec![Category::All],
        };
        std::fs::create_dir_all(&dir).unwrap();
        let rgb = [[10, 20, 30], [50, 60, 70]];
        let path = dir.join(filename(&rgb, 2));
        let mut data = Vec::new();
        {
            let mut encoder = png::Encoder::new(&mut data, 8, 4);
            encoder.set_color(png::ColorType::Rgb);
            encoder.set_depth(png::BitDepth::Eight);
            encoder
                .write_header()
                .unwrap()
                .write_image_data(&[42; 96])
                .unwrap();
        }
        std::fs::write(&path, &data).unwrap();
        assert!(TextureSet::named(&root, DEFAULT_SET).is_none());
        assert!(load(&path, 1, 2, 4).is_none());
        manifest.save(&dir).unwrap();
        assert_eq!(names(&root), ["enhanced"]);
        let terrain = directory(&root, "terrain only").unwrap();
        std::fs::create_dir_all(&terrain).unwrap();
        // An external generator only needs to describe its output.
        std::fs::write(
            terrain.join("manifest.toml"),
            r#"version = 1
completed = ["terrain"]
[recipe]
scale = 4
"#,
        )
        .unwrap();
        assert!(Manifest::<Recipe>::read(&terrain).is_err());
        assert_eq!(names(&root), ["enhanced"]);
        std::fs::write(terrain.join(filename(&rgb, 2)), &data).unwrap();
        assert_eq!(names(&root), ["enhanced", "terrain only"]);
        let partial = TextureSet::named(&root, "terrain only").unwrap();
        assert!(!partial.has_sprites() && partial.has_terrain());
        assert!(partial.ground(&[0; 8], 2).is_none());
        assert!(TextureSet::named(&root, "absent").is_none());
        assert!(directory(&root, "../other").is_err());
        assert!(directory(&root, "").is_err());
        manifest.completed = vec![Category::Terrain];
        manifest.recipe.scale = 2;
        manifest.save(&terrain).unwrap();
        assert!(TextureSet::named(&root, "terrain only").is_none());
        let mut two = Vec::new();
        {
            let mut encoder = png::Encoder::new(&mut two, 4, 2);
            encoder.set_color(png::ColorType::Rgb);
            encoder.set_depth(png::BitDepth::Eight);
            encoder
                .write_header()
                .unwrap()
                .write_image_data(&[42; 24])
                .unwrap();
        }
        std::fs::write(terrain.join(filename(&rgb, 2)), two).unwrap();
        let partial = TextureSet::named(&root, "terrain only").unwrap();
        assert_eq!(partial.scale(), 2);
        assert_eq!(
            partial
                .ground(&[10, 20, 30, 17, 50, 60, 70, 230], 2)
                .unwrap()
                .len(),
            32
        );
        std::fs::remove_dir_all(terrain).unwrap();
        let textures = TextureSet::named(&root, DEFAULT_SET).unwrap();
        let pixels = textures
            .ground(&[10, 20, 30, 17, 50, 60, 70, 230], 2)
            .unwrap();
        assert_eq!(pixels.len(), 128);
        for (i, p) in pixels.as_chunks::<4>().0.iter().enumerate() {
            assert_eq!(*p, [42, 42, 42, if i % 8 < 4 { 17 } else { 230 }]);
        }
        std::fs::write(&path, &data[..data.len() / 2]).unwrap();
        assert!(load(&path, 2, 1, 4).is_none());
        assert!(textures.load_rgb(&rgb, 2).is_none());
        assert_eq!(names(&root), Vec::<String>::new());
        std::fs::remove_dir_all(root).unwrap();
    }
}
