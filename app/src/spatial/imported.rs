//! Portable imported appearance; textures live once per model by SHA-256.
//! Archive decoding is bounded independently of the source GLB.
use super::*;
use base64::{engine::general_purpose::STANDARD, Engine};
use serde::{Deserializer, Serializer};
use std::{collections::BTreeMap, io::Read};
pub(super) const TEXTURE_BUDGET: usize = 48 << 20;
pub(super) type Textures = BTreeMap<String, Arc<Texture>>;
pub(super) fn read_textures<'de, D: Deserializer<'de>>(d: D) -> Result<Textures, D::Error> {
    struct Visitor;
    impl<'de> serde::de::Visitor<'de> for Visitor {
        type Value = Textures;
        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            write!(f, "SHA-256-addressed imported textures")
        }
        fn visit_map<A: serde::de::MapAccess<'de>>(self, mut map: A) -> Result<Textures, A::Error> {
            use sha2::{Digest, Sha256};
            let mut textures = Textures::new();
            let mut bytes = 0usize;
            while let Some((key, texture)) = map.next_entry::<String, Texture>()? {
                if textures.len() >= 256
                    || key != format!("{:x}", Sha256::digest(&texture.encoded))
                    || textures.contains_key(&key)
                {
                    return Err(serde::de::Error::custom("Invalid or duplicate texture key"));
                }
                let texture = Texture::new(texture.encoded).map_err(serde::de::Error::custom)?;
                bytes = bytes.saturating_add(texture.memory());
                if bytes > TEXTURE_BUDGET {
                    return Err(serde::de::Error::custom("Texture budget exceeded"));
                }
                textures.insert(key, Arc::new(texture));
            }
            Ok(textures)
        }
    }
    d.deserialize_map(Visitor)
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(super) struct Texture {
    #[serde(with = "texture_bytes")]
    pub encoded: Vec<u8>,
    #[serde(skip)]
    pub decoded: std::sync::OnceLock<Option<Decoded>>,
}
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Decoded {
    pub size: [u32; 2],
    pub rgba: Vec<u8>,
}
impl Texture {
    pub fn new(encoded: Vec<u8>) -> Result<Self, String> {
        let decoded = Self::decode(&encoded)?;
        Ok(Self {
            encoded,
            decoded: Some(decoded).into(),
        })
    }
    fn decode(bytes: &[u8]) -> Result<Decoded, String> {
        if bytes.len() > 16 << 20 {
            return Err("Texture encoded size exceeds 16 MiB".into());
        }
        let format = image::guess_format(bytes).map_err(|e| e.to_string())?;
        if !matches!(
            format,
            image::ImageFormat::Png | image::ImageFormat::Jpeg | image::ImageFormat::WebP
        ) {
            return Err("Unsupported texture format: use PNG, JPEG or WebP".into());
        }
        let mut r = image::ImageReader::with_format(std::io::Cursor::new(bytes), format);
        let mut limits = image::Limits::default();
        limits.max_image_width = Some(2048);
        limits.max_image_height = Some(2048);
        limits.max_alloc = Some(32 << 20);
        r.limits(limits);
        let im = r
            .decode()
            .map_err(|e| format!("Texture decode: {e}"))?
            .into_rgba8();
        Ok(Decoded {
            size: [im.width(), im.height()],
            rgba: im.into_raw(),
        })
    }
    pub fn pixels(&self) -> Option<&Decoded> {
        self.decoded
            .get_or_init(|| Self::decode(&self.encoded).ok())
            .as_ref()
    }
    pub fn memory(&self) -> usize {
        self.encoded
            .len()
            .saturating_add(self.pixels().map_or(0, |p| p.rgba.len()))
    }
}
mod texture_bytes {
    use super::*;
    pub fn serialize<S: Serializer>(v: &[u8], s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&STANDARD.encode(v))
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<u8>, D::Error> {
        let s = String::deserialize(d)?;
        if s.len() > (16 << 20) * 4 / 3 + 4 {
            return Err(serde::de::Error::custom("Texture too large"));
        }
        STANDARD.decode(s).map_err(serde::de::Error::custom)
    }
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(super) struct Surface {
    pub start: usize,
    pub count: usize,
    pub texture: Option<String>,
    pub wraps: [u8; 2],
    pub linear: bool,
    pub metallic: f32,
    pub roughness: f32,
    pub alpha: f32,
    pub cutoff: Option<f32>,
    pub unlit: bool,
    #[serde(default)]
    pub emissive: [u8; 3],
    #[serde(default)]
    pub emissive_strength: f32,
    #[serde(default, with = "uv_bytes")]
    pub uv: Option<Arc<Vec<[[f32; 2]; 3]>>>,
    #[serde(default, with = "normal_bytes")]
    pub normals: Option<Arc<Vec<[[f32; 3]; 3]>>>,
}
impl Surface {
    pub fn valid(&self, end: usize, textures: &Textures) -> bool {
        self.count > 0
            && self.start.checked_add(self.count).is_some_and(|n| n <= end)
            && [self.metallic, self.roughness, self.alpha]
                .iter()
                .all(|v| v.is_finite() && (0. ..=1.).contains(v))
            && self
                .cutoff
                .is_none_or(|v| v.is_finite() && (0. ..=1.).contains(&v))
            && self.emissive_strength.is_finite()
            && (0. ..=4.).contains(&self.emissive_strength)
            && self.wraps.iter().all(|v| *v <= 2)
            && self.uv.as_ref().is_none_or(|v| v.len() == self.count)
            && self.normals.as_ref().is_none_or(|v| v.len() == self.count)
            && self
                .texture
                .as_ref()
                .is_none_or(|k| self.uv.is_some() && textures.contains_key(k))
    }
    pub fn material(&self) -> exomotion_raster::world::ImportedMaterial {
        exomotion_raster::world::ImportedMaterial {
            metallic: self.metallic,
            roughness: self.roughness,
            alpha: self.alpha,
            cutoff: self.cutoff,
            unlit: self.unlit,
            emissive: self.emissive,
            emissive_strength: self.emissive_strength,
        }
    }
    pub fn texture<'a>(
        &self,
        textures: &'a Textures,
    ) -> Option<exomotion_raster::world::Texture<'a>> {
        use exomotion_raster::world::{Texture, Wrap};
        let p = textures.get(self.texture.as_ref()?)?.pixels()?;
        Some(Texture {
            rgba: &p.rgba,
            size: p.size,
            wrap: self.wraps.map(|w| match w {
                1 => Wrap::Mirror,
                2 => Wrap::Clamp,
                _ => Wrap::Repeat,
            }),
            linear: self.linear,
        })
    }
}
fn pack<const N: usize, S: Serializer>(
    v: &Option<Arc<Vec<[[f32; N]; 3]>>>,
    s: S,
) -> Result<S::Ok, S::Error> {
    use std::io::Write;
    let Some(v) = v else {
        return s.serialize_none();
    };
    let mut e =
        zstd::stream::write::Encoder::new(Vec::new(), 1).map_err(serde::ser::Error::custom)?;
    e.write_all(&(v.len() as u32).to_le_bytes())
        .map_err(serde::ser::Error::custom)?;
    let mut writer = std::io::BufWriter::new(e);
    for f in v.iter().flatten().flatten() {
        writer
            .write_all(&f.to_le_bytes())
            .map_err(serde::ser::Error::custom)?;
    }
    let compressed = writer
        .into_inner()
        .map_err(serde::ser::Error::custom)?
        .finish()
        .map_err(serde::ser::Error::custom)?;
    s.serialize_some(&STANDARD.encode(compressed))
}
fn unpack<'de, const N: usize, D: Deserializer<'de>>(
    d: D,
) -> Result<Option<Arc<Vec<[[f32; N]; 3]>>>, D::Error> {
    let Some(s) = Option::<String>::deserialize(d)? else {
        return Ok(None);
    };
    let mut decoder =
        zstd::stream::read::Decoder::new(base64::read::DecoderReader::new(s.as_bytes(), &STANDARD))
            .map_err(serde::de::Error::custom)?;
    decoder
        .window_log_max(23)
        .map_err(serde::de::Error::custom)?;
    let mut r = std::io::BufReader::new(decoder);
    let mut word = [0; 4];
    r.read_exact(&mut word).map_err(serde::de::Error::custom)?;
    let count = u32::from_le_bytes(word) as usize;
    if count > MAX_SCENE_FACES {
        return Err(serde::de::Error::custom("Imported surface triangle limit"));
    }
    let mut v = Vec::new();
    for _ in 0..count {
        let mut a = [[0.; N]; 3];
        for f in a.iter_mut().flatten() {
            r.read_exact(&mut word).map_err(serde::de::Error::custom)?;
            *f = f32::from_le_bytes(word);
            if !f.is_finite() {
                return Err(serde::de::Error::custom(
                    "Non-finite imported surface vertex",
                ));
            }
        }
        if v.len() == v.capacity() {
            v.try_reserve_exact((count - v.len()).min(32768))
                .map_err(serde::de::Error::custom)?;
        }
        v.push(a);
    }
    if r.read(&mut [0]).map_err(serde::de::Error::custom)? != 0 {
        return Err(serde::de::Error::custom("Trailing imported surface data"));
    }
    Ok(Some(Arc::new(v)))
}
mod uv_bytes {
    use super::*;
    pub fn serialize<S: Serializer>(
        v: &Option<Arc<Vec<[[f32; 2]; 3]>>>,
        s: S,
    ) -> Result<S::Ok, S::Error> {
        pack(v, s)
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(
        d: D,
    ) -> Result<Option<Arc<Vec<[[f32; 2]; 3]>>>, D::Error> {
        unpack(d)
    }
}
mod normal_bytes {
    use super::*;
    pub fn serialize<S: Serializer>(
        v: &Option<Arc<Vec<[[f32; 3]; 3]>>>,
        s: S,
    ) -> Result<S::Ok, S::Error> {
        pack(v, s)
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(
        d: D,
    ) -> Result<Option<Arc<Vec<[[f32; 3]; 3]>>>, D::Error> {
        unpack(d)
    }
}

pub(super) fn read_surfaces<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<Surface>, D::Error> {
    struct Visitor;
    impl<'de> serde::de::Visitor<'de> for Visitor {
        type Value = Vec<Surface>;
        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            write!(f, "bounded imported surface regions")
        }
        fn visit_seq<A: serde::de::SeqAccess<'de>>(
            self,
            mut seq: A,
        ) -> Result<Self::Value, A::Error> {
            let mut regions = Vec::new();
            let mut count = 0usize;
            while let Some(region) = seq.next_element::<Surface>()? {
                count = count.saturating_add(region.count);
                if count > MAX_SCENE_FACES
                    || regions.len() >= 4096
                    || region.uv.as_ref().is_some_and(|v| v.len() != region.count)
                    || region
                        .normals
                        .as_ref()
                        .is_some_and(|v| v.len() != region.count)
                {
                    return Err(serde::de::Error::custom(
                        "Imported surface region budget exceeded",
                    ));
                }
                regions.push(region)
            }
            Ok(regions)
        }
    }
    d.deserialize_seq(Visitor)
}
pub(super) fn read_parts<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<Part>, D::Error> {
    struct Visitor;
    impl<'de> serde::de::Visitor<'de> for Visitor {
        type Value = Vec<Part>;
        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            write!(f, "bounded scene parts")
        }
        fn visit_seq<A: serde::de::SeqAccess<'de>>(
            self,
            mut seq: A,
        ) -> Result<Self::Value, A::Error> {
            let mut parts = Vec::new();
            let mut count = 0usize;
            while let Some(part) = seq.next_element::<Part>()? {
                count = count.saturating_add(part.imported.iter().map(|s| s.count).sum::<usize>());
                if count > MAX_SCENE_FACES || parts.len() >= studio::MAX_PARTS {
                    return Err(serde::de::Error::custom("Scene part budget exceeded"));
                }
                parts.push(part)
            }
            Ok(parts)
        }
    }
    d.deserialize_seq(Visitor)
}
