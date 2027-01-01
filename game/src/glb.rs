//! What the SDK's glTF loader does not keep: each mesh's material and skeleton.
use anyhow::{Context, Result};
use glam::Mat4;
use serde::Deserialize;
use serde_json::Value;

/// A node that turns to the eye (true: up and down too), hangs so far before it, or fades (`rate` values a second).
#[derive(Clone)]
pub struct Extra {
    pub face: Option<bool>,
    pub ahead: Option<f32>,
    pub alpha: Vec<f32>,
    pub rate: f32,
}

#[derive(Deserialize)]
pub struct Info {
    pub materials: Vec<Value>,
    nodes: Vec<Node>,
    scenes: Vec<Listed>,
    meshes: Vec<Mesh>,
    #[serde(default)]
    skins: Vec<Skin>,
    accessors: Vec<Accessor>,
    #[serde(rename = "bufferViews")]
    views: Vec<View>,
}
#[derive(Deserialize)]
struct Node {
    mesh: Option<usize>,
    skin: Option<usize>,
    #[serde(default)]
    extras: Value,
}
#[derive(Deserialize)]
struct Listed {
    nodes: Vec<usize>,
}
#[derive(Deserialize)]
struct Mesh {
    primitives: Vec<Primitive>,
}
#[derive(Deserialize)]
struct Primitive {
    material: usize,
    /// 0: points.
    mode: Option<u32>,
    #[serde(default)]
    extras: Extras,
}
#[derive(Deserialize, Default)]
struct Extras {
    /// Vertices of the face: which, and their points of the brows and of the mouth.
    #[serde(default)]
    face: Vec<(usize, Option<usize>, Option<usize>)>,
}
#[derive(Deserialize)]
struct Skin {
    joints: Vec<usize>,
    #[serde(rename = "inverseBindMatrices")]
    inverse: usize,
}
#[derive(Deserialize)]
struct Accessor {
    #[serde(rename = "bufferView")]
    view: usize,
}
#[derive(Deserialize)]
struct View {
    #[serde(rename = "byteOffset", default)]
    offset: usize,
}

impl Info {
    pub fn read(bytes: &[u8]) -> Result<Self> {
        let len = bytes.get(12..16).context("short GLB")?;
        let n = u32::from_le_bytes(len.try_into()?) as usize;
        Ok(serde_json::from_slice(bytes.get(20..20 + n).context("short GLB JSON")?)?)
    }

    /// Whether a node is seen: the second scene has the things without a place.
    pub fn shown(&self, node: usize) -> bool {
        !self.scenes.get(1).is_some_and(|s| s.nodes.contains(&node))
    }
    /// What else a node does: see `Extra`.
    pub fn extra(&self, node: usize) -> Option<Extra> {
        let e = &self.nodes.get(node)?.extras;
        let alpha: Vec<_> =
            e["alpha"].as_array().into_iter().flatten().map(|a| a.as_f64().unwrap_or(1.) as f32).collect();
        let face = e["face"].as_str().map(|f| f == "all");
        let ahead = e["ahead"].as_f64().map(|a| a as f32);
        let rate = e["rate"].as_f64().unwrap_or(1.) as f32;
        (face.is_some() || !alpha.is_empty()).then_some(Extra { face, ahead, alpha, rate })
    }

    /// A number the converter noted at a node.
    pub fn number(&self, node: usize, key: &str) -> Option<usize> {
        self.nodes.get(node)?.extras[key].as_u64().map(|n| n as usize)
    }

    /// What the converter noted at the node with the skeleton.
    pub fn garments(&self) -> &Value {
        self.nodes.iter().find(|n| n.skin.is_some()).map_or(&Value::Null, |n| &n.extras)
    }

    pub fn face(&self, node: usize, k: usize) -> &[(usize, Option<usize>, Option<usize>)] {
        let mesh = self.nodes.get(node).and_then(|n| self.meshes.get(n.mesh?));
        mesh.and_then(|m| m.primitives.get(k)).map_or(&[], |p| &p.extras.face)
    }
    pub fn points(&self, node: usize) -> bool {
        let mesh = self.nodes.get(node).and_then(|n| self.meshes.get(n.mesh?));
        mesh.is_some_and(|m| m.primitives.iter().all(|p| p.mode == Some(0)))
    }
    /// The material of part `k` of a node's mesh, and the node's skeleton.
    pub fn part(&self, node: usize, k: usize) -> Result<(usize, Option<usize>)> {
        let n = self.nodes.get(node).context("missing node")?;
        let mesh = n.mesh.and_then(|m| self.meshes.get(m)).context("node without a mesh")?;
        Ok((mesh.primitives.get(k).context("missing part")?.material, n.skin))
    }

    /// Of each skeleton, the nodes and the matrices that bring a vertex to them.
    pub fn skins(&self, bytes: &[u8]) -> Result<Vec<Vec<(usize, Mat4)>>> {
        let json = u32::from_le_bytes(bytes.get(12..16).context("short GLB")?.try_into()?) as usize;
        let bin = bytes.get(28 + json..).context("GLB without data")?;
        let one = |s: &Skin| -> Result<Vec<(usize, Mat4)>> {
            let view = self.accessors.get(s.inverse).and_then(|a| self.views.get(a.view)).context("bad skeleton")?;
            let data = bin.get(view.offset..view.offset + 64 * s.joints.len()).context("short skeleton")?;
            let matrix = |b: &[u8; 64]| {
                let mut m = [0.; 16];
                for (x, b) in m.iter_mut().zip(b.as_chunks::<4>().0) {
                    *x = f32::from_le_bytes(*b);
                }
                Mat4::from_cols_array(&m)
            };
            Ok(s.joints.iter().copied().zip(data.as_chunks::<64>().0.iter().map(matrix)).collect())
        };
        self.skins.iter().map(one).collect()
    }
}
