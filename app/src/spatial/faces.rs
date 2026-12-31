//! Camera and transform edits share the same immutable mesh. Large worlds use
//! a versioned, lossless stream to avoid millions of JSON and XML nodes.
use super::{Face, MAX_AUTHORED_VERTEX, MAX_SCENE_FACES, MAX_TRIANGLES};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde::{Serialize, Serializer};
use std::{
    io::{self, Read, Write},
    ops::{Deref, DerefMut},
    sync::{Arc, OnceLock},
};

const PREFIX: &str = "exo-mesh-v1:";
#[derive(Clone, Debug, Default)]
pub(super) struct Mesh {
    data: Arc<Vec<Face>>,
    packed: Arc<OnceLock<String>>,
    blocks: Arc<OnceLock<exomotion_raster::world::Blocks>>,
}
impl PartialEq for Mesh {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.data, &other.data) || self.data == other.data
    }
}
impl From<Vec<Face>> for Mesh {
    fn from(data: Vec<Face>) -> Self {
        Self {
            data: Arc::new(data),
            ..Self::default()
        }
    }
}
impl Deref for Mesh {
    type Target = Vec<Face>;
    fn deref(&self) -> &Self::Target {
        &self.data
    }
}
impl DerefMut for Mesh {
    fn deref_mut(&mut self) -> &mut Self::Target {
        if self.packed.get().is_some() || Arc::strong_count(&self.packed) > 1 {
            self.packed = Arc::default();
        }
        if self.blocks.get().is_some() || Arc::strong_count(&self.blocks) > 1 {
            self.blocks = Arc::default();
        }
        Arc::make_mut(&mut self.data)
    }
}
impl IntoIterator for Mesh {
    type Item = Face;
    type IntoIter = std::vec::IntoIter<Face>;
    fn into_iter(self) -> Self::IntoIter {
        Arc::unwrap_or_clone(self.data).into_iter()
    }
}
impl Mesh {
    pub(super) fn blocks(&self) -> Option<&exomotion_raster::world::Blocks> {
        (self.len() >= 4096).then(|| {
            self.blocks
                .get_or_init(|| exomotion_raster::world::Blocks::build(&self.data))
        })
    }
    pub(super) fn prepare(&self) -> io::Result<()> {
        if self.len() <= MAX_TRIANGLES || self.packed.get().is_some() {
            return Ok(());
        }
        let mut encoder = zstd::stream::write::Encoder::new(Vec::new(), 1)?;
        encoder.write_all(&(self.len() as u32).to_le_bytes())?;
        let mut out = io::BufWriter::with_capacity(65536, encoder);
        for (tri, rgb) in self.iter() {
            for v in tri.iter().flatten() {
                out.write_all(&v.to_le_bytes())?;
            }
            out.write_all(rgb)?;
        }
        let compressed = out.into_inner().map_err(|e| e.into_error())?.finish()?;
        let mut encoded = String::from(PREFIX);
        STANDARD.encode_string(compressed, &mut encoded);
        let _ = self.packed.set(encoded);
        Ok(())
    }
    pub(super) fn unpack(input: &str) -> io::Result<Self> {
        let invalid = || io::Error::other("Invalid packed world geometry");
        let raw = input.strip_prefix(PREFIX).ok_or_else(invalid)?;
        let bytes = base64::read::DecoderReader::new(raw.as_bytes(), &STANDARD);
        let mut decoder = zstd::stream::read::Decoder::new(bytes)?;
        decoder.window_log_max(23)?;
        let mut reader = io::BufReader::with_capacity(65536, decoder);
        let mut word = [0; 4];
        reader.read_exact(&mut word)?;
        let count = u32::from_le_bytes(word) as usize;
        if !(1..=MAX_SCENE_FACES).contains(&count) {
            return Err(invalid());
        }
        let mut faces = Vec::new();
        for _ in 0..count {
            let mut tri = [[0.; 3]; 3];
            for v in tri.iter_mut().flatten() {
                reader.read_exact(&mut word)?;
                *v = f32::from_le_bytes(word);
                if !v.is_finite() || v.abs() > MAX_AUTHORED_VERTEX {
                    return Err(invalid());
                }
            }
            let mut rgb = [0; 3];
            reader.read_exact(&mut rgb)?;
            if faces.len() == faces.capacity() {
                faces
                    .try_reserve_exact((count - faces.len()).min(32768))
                    .map_err(io::Error::other)?;
            }
            faces.push((tri, rgb));
        }
        if reader.read(&mut [0])? != 0 {
            return Err(invalid());
        }
        let result = Self::from(faces);
        let _ = result.packed.set(input.to_owned());
        Ok(result)
    }
}
impl Serialize for Mesh {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        self.prepare().map_err(serde::ser::Error::custom)?;
        match self.packed.get() {
            Some(data) => s.serialize_str(data),
            None => self.as_slice().serialize(s),
        }
    }
}

#[test]
fn packed_mesh_preserves_vertices_and_invalidates_on_mutation() {
    let tri = ([[0.125, -0.223, 0.1]; 3], [22, 31, 45]);
    let a = Mesh::from(vec![tri; MAX_TRIANGLES + 1]);
    a.prepare().unwrap();
    let mut b = a.clone();
    assert!(Arc::ptr_eq(&a.data, &b.data));
    b[0].1 = [0, 0, 0];
    assert_ne!(a[0], b[0]);
    b.prepare().unwrap();
    let encoded = b.packed.get().unwrap();
    assert_eq!(Mesh::unpack(encoded).unwrap(), b);
    assert!(Mesh::unpack(&encoded[..encoded.len() / 2]).is_err());
    b[0].0[0][0] = f32::NAN;
    b.prepare().unwrap();
    assert!(Mesh::unpack(b.packed.get().unwrap()).is_err());
    assert_eq!(Mesh::unpack(a.packed.get().unwrap()).unwrap()[0], tri);
}
