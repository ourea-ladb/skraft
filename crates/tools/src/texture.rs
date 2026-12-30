//! An image given to a material as its texture (docs/render/look.md#textures): its real size,
//! its colour. The material box and the control protocol (`model.materials.edit`) both go through
//! here.

use std::sync::LazyLock;

use skraft_model::{Asset, Core, Document, Id, Material, MaterialKind, Operation, Texture};

/// The width a new texture covers (mm), its height as the image's.
const NEW_WIDTH: f64 = 600.0;

/// The width a new core's texture covers (mm): it is seen on a sheet's thickness, a board's end.
const NEW_CORE_WIDTH: f64 = 200.0;

/// Which of a material's two looks: its faces', or its core's (docs/render/look.md#cores).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LookSlot {
    Faces,
    Core,
}

impl LookSlot {
    /// Its texture on `m`.
    pub fn texture(self, m: &Material) -> Option<&Texture> {
        match self {
            LookSlot::Faces => m.texture(),
            LookSlot::Core => m.core().and_then(|c| c.texture.as_ref()),
        }
    }

    /// Its colour as `m` shows it, its faces' when it has no core.
    pub fn color(self, m: &Material) -> [u8; 3] {
        match self {
            LookSlot::Faces => m.color,
            LookSlot::Core => core_look(m).map_or(m.color, |l| l.color),
        }
    }

    /// The operation giving `m` (`material`) `texture` there: `image` its image when it is new,
    /// with its mean colour.
    pub fn set_texture(
        self,
        material: Id,
        m: &Material,
        texture: Option<Texture>,
        image: Option<Asset>,
        color: Option<[u8; 3]>,
    ) -> Operation {
        match self {
            LookSlot::Faces => Operation::SetTexture { material, texture, image, color },
            LookSlot::Core => {
                // Its image taken off, what it showed stays.
                let held = m.core().filter(|_| texture.is_some());
                let color = color.or(held.map(|c| c.color)).unwrap_or_else(|| self.color(m));
                let core = Core { color, texture, tinted: held.is_some_and(|c| c.tinted), uniform: held.is_some_and(|c| c.uniform) };
                Operation::SetCore { material, core: Some(core), image }
            }
        }
    }

    /// The operation colouring `m` (`material`) there, without a texture.
    pub fn set_color(self, material: Id, m: &Material, color: [u8; 3]) -> Operation {
        match self {
            LookSlot::Faces => Operation::EditMaterial { material, name: m.name.clone(), color },
            LookSlot::Core => {
                Operation::SetCore { material, core: Some(Core { color, texture: None, tinted: false, uniform: false }), image: None }
            }
        }
    }
}

/// The texture of `image` given to `material` of `document`, in `slot`: `size` when given, else
/// its size kept when it had one, else 600 mm wide (a core's 200), its height as the image's; its
/// rotation kept. The slot's colour becomes the image's mean.
pub fn texture_op(document: &Document, material: Id, slot: LookSlot, image: Asset, size: Option<[f64; 2]>) -> Option<Operation> {
    let m = document.material(material).ok()?;
    let current = slot.texture(m);
    let size = size.or_else(|| current.map(|t| t.size)).unwrap_or_else(|| {
        let (w, h) = image_size(&image.bytes).unwrap_or((1, 1));
        let width = if slot == LookSlot::Core { NEW_CORE_WIDTH } else { NEW_WIDTH };
        [width, width * h as f64 / w.max(1) as f64]
    });
    let rotation = current.map_or(0.0, |t| t.rotation);
    let texture = Texture { image: image.id(), size, rotation };
    // Its colour the image's mean: a material has a colour or a texture
    // (docs/render/look.md#textures).
    let color = mean_color(&image.bytes);
    Some(slot.set_texture(material, m, Some(texture), Some(image), color))
}

/// How much darker than its faces solid wood's end grain is (linear).
const END_GRAIN_SHADE: f32 = 0.7;

/// A core as shown (docs/render/look.md#cores).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CoreLook {
    /// Its colour (sRGB), its image's mean once tinted.
    pub color: [u8; 3],
    /// What its image is multiplied by (linear): 1 unless tinted.
    pub gain: [f32; 3],
}

/// What the core of `m` shows: a tinted one's image brought from its mean to the faces' colour,
/// a little darker.
pub fn core_look(m: &Material) -> Option<CoreLook> {
    let core = m.core()?;
    if !core.tinted || core.texture.is_none() {
        return Some(CoreLook { color: core.color, gain: [1.0; 3] });
    }
    let shown = m.color.map(|c| skraft_theme::linear(c) * END_GRAIN_SHADE);
    // A mean of 0 has nothing to bring up.
    let gain = std::array::from_fn(|k| shown[k] / skraft_theme::linear(core.color[k]).max(0.001));
    Some(CoreLook { color: shown.map(skraft_theme::srgb_byte), gain })
}

/// A core ready to use, for the materials of a type.
pub struct ReadyCore {
    /// Its name in the control protocol, and in the catalogs (`panel.materials.core.<key>`).
    pub key: &'static str,
    pub kind: MaterialKind,
    pub core: Core,
    pub image: Option<Asset>,
}

impl ReadyCore {
    /// The operation giving it to `material`.
    pub fn op(&self, material: Id) -> Operation {
        Operation::SetCore { material, core: Some(self.core.clone()), image: self.image.clone() }
    }
}

/// The cores ready to use for `kind`, in the order they are offered. Their images are files, not
/// drawn at run time: an image's id tells which one a material has, in any version.
pub fn ready_cores(kind: MaterialKind) -> impl Iterator<Item = &'static ReadyCore> {
    static CORES: LazyLock<Vec<ReadyCore>> = LazyLock::new(|| {
        let image = |key, kind, color, bytes: &'static [u8], size| {
            let image = Asset::new(bytes.to_vec());
            let texture = image.as_ref().map(|i| Texture { image: i.id(), size, rotation: 0.0 });
            ReadyCore { key, kind, core: Core { color, texture, tinted: kind == MaterialKind::Solid, uniform: key == "chipboard" }, image }
        };
        let (sheet, solid) = (MaterialKind::Sheet, MaterialKind::Solid);
        vec![
            image("chipboard", sheet, CHIPBOARD, include_bytes!("../assets/cores/chipboard.jpg"), [90.0, 90.0]),
            ReadyCore {
                key: "mdf",
                kind: sheet,
                core: Core { color: [164, 128, 88], texture: None, tinted: false, uniform: false },
                image: None,
            },
            // 14 plies of 1.4 mm.
            image("plywood", sheet, PLYWOOD, include_bytes!("../assets/cores/plywood.jpg"), [160.0, 19.6]),
            image("end_grain", solid, END_GRAIN, include_bytes!("../assets/cores/end_grain.jpg"), [240.0, 240.0]),
        ]
    });
    CORES.iter().filter(move |c| c.kind == kind)
}

/// The ready images' mean colours ([`mean_color`]).
const CHIPBOARD: [u8; 3] = [190, 160, 116];
const PLYWOOD: [u8; 3] = [203, 169, 126];
const END_GRAIN: [u8; 3] = [184, 142, 97];

/// An image's size in pixels, read from its header.
pub fn image_size(bytes: &[u8]) -> Option<(u32, u32)> {
    image::ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format().ok()?.into_dimensions().ok()
}

/// The mean colour of an image (sRGB), averaged in linear light on a small copy of it.
pub fn mean_color(bytes: &[u8]) -> Option<[u8; 3]> {
    let small = image::load_from_memory(bytes).ok()?.thumbnail(64, 64).to_rgb8();
    let table: Vec<f64> = (0..=255u8).map(|c| skraft_theme::linear(c) as f64).collect();
    let mut sum = [0.0; 3];
    for p in small.pixels() {
        for k in 0..3 {
            sum[k] += table[p.0[k] as usize];
        }
    }
    let n = (small.width() * small.height()).max(1) as f64;
    Some(sum.map(|s| skraft_theme::srgb_byte((s / n) as f32)))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A PNG of `w` × `h`, its left half black, its right half white.
    pub(crate) fn png(w: u32, h: u32) -> Vec<u8> {
        let img = image::RgbImage::from_fn(w, h, |x, _| if x < w / 2 { image::Rgb([0, 0, 0]) } else { image::Rgb([255, 255, 255]) });
        let mut png = Vec::new();
        image::DynamicImage::ImageRgb8(img).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        png
    }

    #[test]
    fn an_image_mean_colour_is_averaged_in_linear_light() {
        // Half black, half white: a mid grey of light, 188, not 128.
        assert_eq!(mean_color(&png(64, 64)), Some([188, 188, 188]));
        assert_eq!(mean_color(b"not an image"), None);
    }

    #[test]
    fn a_new_texture_is_600_wide_its_height_the_images() {
        let mut doc = Document::new();
        let add = Operation::AddMaterial { name: "Chêne".into(), color: [1, 2, 3], kind: None, spec: None };
        let skraft_model::Prepared::Done(a) = doc.prepare(&add).unwrap() else { panic!() };
        let material = a.outcome.material.unwrap();
        doc = a.document;
        let image = Asset::new(png(64, 32)).unwrap();
        let Operation::SetTexture { texture: Some(t), color, .. } =
            texture_op(&doc, material, LookSlot::Faces, image.clone(), None).unwrap()
        else {
            panic!()
        };
        assert_eq!((t.size, color), ([600.0, 300.0], Some([188, 188, 188])));
        let Operation::SetTexture { texture: Some(t), .. } =
            texture_op(&doc, material, LookSlot::Faces, image, Some([1000.0, 200.0])).unwrap()
        else {
            panic!()
        };
        assert_eq!(t.size, [1000.0, 200.0]);
    }

    #[test]
    fn the_ready_cores_have_their_images_mean_colour_and_go_on_their_type() {
        let both = || ready_cores(MaterialKind::Sheet).chain(ready_cores(MaterialKind::Solid));
        let means: Vec<_> = both().filter_map(|c| Some((c.key, mean_color(&c.image.as_ref()?.bytes)?))).collect();
        let held: Vec<_> = both().filter(|c| c.image.is_some()).map(|c| (c.key, c.core.color)).collect();
        assert_eq!(held, means);
        for kind in [MaterialKind::Sheet, MaterialKind::Solid] {
            let mut doc = Document::new();
            let add = Operation::AddMaterial { name: "M".into(), color: [1, 2, 3], kind: Some(kind), spec: None };
            let skraft_model::Prepared::Done(a) = doc.prepare(&add).unwrap() else { panic!() };
            let material = a.outcome.material.unwrap();
            doc = a.document;
            assert!(ready_cores(kind).count() >= 1);
            for c in ready_cores(kind) {
                assert_eq!(c.image.is_some(), c.core.texture.is_some(), "{}", c.key);
                let skraft_model::Prepared::Done(a) = doc.prepare(&c.op(material)).unwrap() else { panic!() };
                assert_eq!(a.document.material(material).unwrap().core(), Some(&c.core));
            }
        }
        assert_eq!(ready_cores(MaterialKind::Generic).count(), 0);
    }

    /// A tinted core follows its faces' colour, darker; its image taken off, what it showed stays.
    #[test]
    fn a_tinted_core_follows_the_faces_colour() {
        let mut m = Material::of_kind("Noyer".into(), [90, 60, 40], Some(MaterialKind::Solid));
        let ready = ready_cores(MaterialKind::Solid).next().unwrap();
        m.spec.set_core(Some(ready.core.clone()));
        let dark = core_look(&m).unwrap();
        assert!((0..3).all(|k| dark.color[k] < m.color[k] && dark.gain[k] < 1.0), "{dark:?}");
        m.color = [230, 200, 160];
        let light = core_look(&m).unwrap();
        assert!((0..3).all(|k| light.color[k] > dark.color[k]), "{light:?}");
        let Operation::SetCore { core: Some(plain), .. } = LookSlot::Core.set_texture(Id(1), &m, None, None, None) else { panic!() };
        assert_eq!(plain, Core { color: light.color, texture: None, tinted: false, uniform: false });
        // Not tinted: as its image is.
        m.spec.set_core(Some(Core { tinted: false, ..ready.core.clone() }));
        assert_eq!(core_look(&m).unwrap(), CoreLook { color: ready.core.color, gain: [1.0; 3] });
    }
}
