//! One arena and up to four fighters, resident only while used. Fighters are skinned here, four bones a vertex, on the
//! bones the fight has.
use crate::four::{Columns, Four};
use crate::{
    Arena, Catalog, Page, Session,
    cloth::Garments,
    data::Bones,
    fight::{Fx, PUFFS, Phase, Puff, REST, SHAKE, Shapes},
    glb::{Extra, Info},
    ground::Post,
    read,
    seen::{self, Bounds, Seen},
};
use anyhow::{Context, Result, anyhow, ensure};
use glam::{Mat3, Mat4, Quat, Vec2, Vec3, Vec3Swizzles, Vec4};
use kumite_assets::console::formats::gltf_model::{self as model, ModelData, Track};
use kumite_sdk::{
    self as sdk,
    scene::{self, Filter, Light, Scene, Shadow, Surface, Vertex},
};
use ok_doa3_converter::{
    character::{BONE_NAMES, NBONES},
    xpr::finer,
};
use serde::Deserialize;

const PER_SLOT: u32 = 4096;
/// How far after a mesh is the one of the same thing seen through, for what stands before a fighter.
const FAINT: u32 = PER_SLOT / 2;
/// How much of such a thing is seen then, and what it loses in a frame.
const HARDLY: f32 = 0.22;
/// The same of branches, which are many over each other.
const THIN: f32 = 0.04;
const FADES: f32 = 0.07;
/// The clip with what is there for some of the time only.
const GOING: &str = "coming and going";
/// The effects' sheet and the mesh of what is drawn with it over the picture.
const SHEET: u32 = SLOTS as u32 * PER_SLOT;
/// The arena's, one for each fighter, and the one of the pieces of what breaks there.
const SLOTS: usize = 6;
const PIECES: usize = 5;
const SHEET_SIZE: Vec2 = Vec2::new(512., 832.);
/// So many vertices of an arena's things may move: the smallest go first.
const MOST: usize = 16_000;
/// Of the bones.
const HEAD: usize = 1;
/// Who leaves the portrait's box as they stand and sway: the part of that motion that stays in it.
const CALM: [(&str, u16, u16); 4] =
    [("Zack", 0, 58), ("Brad Wong", 281, 352), ("Jann Lee", 175, 235), ("Leifang", 258, 541)];
/// Arenas with a polished floor, and how much it mirrors.
pub const POLISHED: [(&str, f32); 9] = [
    ("cas", 0.3),
    ("cas4", 0.25),
    ("hon", 0.35),
    ("hn2", 0.25),
    ("hn3", 0.25),
    ("cav", 0.45),
    ("pan", 0.3),
    ("oct", 0.2),
    ("sea", 0.35),
];

pub(crate) fn pictures(data: &mut Catalog) -> Result<()> {
    for (i, name) in crate::ui::PICTURES.iter().enumerate() {
        let file =
            &data.pictures.iter().find(|p| p.name == *name).with_context(|| format!("Missing picture {name}"))?.file;
        let img = image::load_from_memory_with_format(&read(file)?, image::ImageFormat::Png)?.into_rgba8();
        ensure!(sdk::texture(i as u32 + 1, [img.width(), img.height()], true, &img), "Cannot load {file}");
        data.sizes.push([img.width() as f32, img.height() as f32]);
    }
    let last = data.fighters.last().and_then(|f| f.costumes.first()).context("no fighters")?;
    ensure!(sdk::texture(crate::ui::GENRA, FACE.map(|n| n as u32), true, &face(&read(last)?)?), "Cannot make a face");
    // darker corners, as a lens has them
    let corner = |i: i32| {
        let [x, y] = [i % 64, i / 64].map(|k| (k as f32 - 31.5) / 32.);
        let far = ((x * x + y * y).sqrt() - 0.75).max(0.) / 0.65;
        [0, 0, 0, (70. * far * far.min(1.)).min(255.) as u8]
    };
    let corners: Vec<u8> = (0..64 * 64).flat_map(corner).collect();
    ensure!(sdk::texture(crate::ui::CORNERS, [64, 64], true, &corners), "Cannot load the corners");
    let sheet = &data.pictures.iter().find(|p| p.name == "effects").context("Missing the effects")?.file;
    let img = image::load_from_memory_with_format(&read(sheet)?, image::ImageFormat::Png)?.into_rgba8();
    ensure!((img.width(), img.height()) == (SHEET_SIZE.x as u32, SHEET_SIZE.y as u32), "Another sheet of effects");
    ensure!(scene::material(SHEET, [img.width(), img.height()], Filter::Smooth, &img), "Cannot load the effects");
    // (dust is two pictures, one over into the other)
    let indices: Vec<u32> = (0..2 * PUFFS as u32).flat_map(|q| [0, 1, 2, 0, 2, 3].map(|k| 4 * q + k)).collect();
    let none = vec![Vertex::default(); 8 * PUFFS];
    ensure!(scene::mesh(SHEET, SHEET, Surface::Translucent, true, &none, &indices), "Cannot load the effects");
    Ok(())
}

/// The size of a made face: twice a cell of the character select.
pub const FACE: [usize; 2] = [120, 96];
/// The limbs: the bone each turns about, and those that turn with it.
const LIMBS: [[usize; 3]; 4] = [[8, 4, 5], [14, 10, 11], [6, 7, 3], [12, 13, 9]];

/// The outermost points of a fighter's body, without clothes that hang off it, each in its bone's space.
pub fn outline(m: &ModelData, joints: &[(usize, Mat4)], bones: &[usize]) -> Vec<(usize, Vec3)> {
    let rest = model::rest_globals(&m.nodes);
    let mut all = vec![vec![]; bones.len()];
    for v in &m.vertices {
        let Some(k) = (0..4).find(|&k| v.weights[k] > 0.6) else { continue };
        let Some(&(node, bind)) = joints.get(v.joints[k] as usize) else { continue };
        let Some(b) = bones.iter().position(|&n| n == node) else { continue };
        let at = bind.transform_point3(v.pos.into());
        // (to where the next bone of a limb begins)
        let next = LIMBS.iter().flat_map(|l| l.windows(2)).find(|w| w[0] == b).map(|w| rest[bones[w[1]]].w_axis);
        let to = next.map_or(Vec3::ZERO, |n| bind.transform_point3(n.truncate()));
        let along = (at.dot(to) / to.length_squared().max(1e-6)).clamp(0., 1.);
        if at.distance(to * along) < if next.is_some() { 0.13 } else { 0.26 } {
            all[b].push(at);
        }
    }
    let side = |n: usize| [-1., 0., 1.][n % 3];
    let ways: Vec<_> = (0..27).map(|n| Vec3::new(side(n), side(n / 3), side(n / 9))).collect();
    let mut out = vec![];
    for (b, points) in all.iter().enumerate() {
        let mut far: Vec<_> =
            ways.iter().filter_map(|w| points.iter().copied().max_by(|p, q| p.dot(*w).total_cmp(&q.dot(*w)))).collect();
        far.sort_by(|p, q| p.to_array().map(f32::to_bits).cmp(&q.to_array().map(f32::to_bits)));
        far.dedup();
        out.extend(far.into_iter().map(|p| (b, p)));
    }
    out
}

/// The bones of somebody who would be in the floor: lifted until the body lies on it, arms and legs turned out of it.
pub fn rest_on(bones: &Bones, skin: &[(usize, Vec3)], floor: f32) -> Bones {
    let mut out = *bones;
    let lowest = |b: &Bones, of: &[usize]| {
        let points = skin.iter().filter(|p| of.contains(&p.0)).map(|p| b[p.0].1 + b[p.0].0 * p.1);
        points.min_by(|p, q| p.y.total_cmp(&q.y)).filter(|p| p.y < floor)
    };
    let mut lift = lowest(&out, &[0, 1, 2]).map_or(0., |p| floor - p.y);
    for limb in &LIMBS {
        if let Some(p) = lowest(&out, limb) {
            // (who stands on it is lifted by it)
            let steep = -(p - out[limb[0]].1).normalize_or_zero().y;
            lift = lift.max((floor - p.y) * ((steep - 0.5) / 0.3).clamp(0., 1.));
        }
    }
    out.iter_mut().for_each(|b| b.1.y += lift);
    // (twice: then another point of it may be the lowest)
    for limb in LIMBS.iter().chain(&LIMBS) {
        let from = out[limb[0]].1;
        let Some(off) = lowest(&out, limb).map(|p| p - from) else { continue };
        let up = (floor - from.y).clamp(-off.length(), off.length());
        let flat = Vec2::new(off.x, off.z).normalize_or(Vec2::Y) * (off.length_squared() - up * up).max(0.).sqrt();
        let turn = Quat::from_rotation_arc(off.normalize_or_zero(), Vec3::new(flat.x, up, flat.y).normalize_or_zero());
        for &b in limb {
            out[b] = ((turn * out[b].0).normalize(), from + turn * (out[b].1 - from));
        }
    }
    out
}

/// A picture of a fighter's face, from the model as it stands: the disc has only a question mark for Genra.
pub fn face(bytes: &[u8]) -> Result<Vec<u8>> {
    let info = Info::read(bytes)?;
    let m = ModelData::from_glb(bytes).map_err(|e| anyhow!("a face: {e}"))?;
    let head = m.nodes.iter().position(|n| n.name == BONE_NAMES[HEAD]).context("no head")?;
    let head = model::rest_globals(&m.nodes)[head].w_axis.truncate() + Vec3::Y * 0.08;
    let [w, h] = FACE.map(|n| n as f32);
    // (seen from a little to the side; 0.22 m high)
    let turn = Mat3::from_rotation_y(-0.35);
    let mut far = vec![f32::MIN; FACE[0] * FACE[1]];
    let mut out: Vec<u8> =
        (0..far.len()).flat_map(|i| [0, 0, 0, 255].map(|c: u8| c.max((40 + i / FACE[0] / 2) as u8))).collect();
    for p in m.prims.iter().filter(|p| info.shown(p.node as usize)) {
        let Some(im) = p.texture.and_then(|t| m.images.get(t)) else { continue };
        let ix = m.indices.get(p.first_index as usize..).and_then(|i| i.get(..p.count as usize)).context("bad part")?;
        for t in ix.as_chunks::<3>().0 {
            let v = t.map(|i| &m.vertices[i as usize]);
            let at = v.map(|v| {
                turn * (Vec3::from(v.pos) - head) * Vec3::new(1., -1., 1.) * (h / 0.22) + Vec3::new(w, h, 0.) * 0.5
            });
            let [a, b, c] = at.map(|p| p.truncate());
            let area = (b - a).perp_dot(c - a);
            let (low, high) = (a.min(b).min(c).max(Vec2::ZERO), a.max(b).max(c).min(Vec2::new(w, h)));
            if area.abs() < 1e-6 || low.x >= high.x || low.y >= high.y {
                continue;
            }
            for y in low.y as usize..(high.y.ceil() as usize).min(FACE[1]) {
                for x in low.x as usize..(high.x.ceil() as usize).min(FACE[0]) {
                    let q = Vec2::new(x as f32 + 0.5, y as f32 + 0.5);
                    let k =
                        [(b - q).perp_dot(c - q), (c - q).perp_dot(a - q), (a - q).perp_dot(b - q)].map(|k| k / area);
                    let mix = |f: &dyn Fn(usize) -> f32| (0..3).map(|i| k[i] * f(i)).sum::<f32>();
                    let (z, i) = (mix(&|i| at[i].z), y * FACE[0] + x);
                    if k.iter().any(|k| *k < 0.) || z <= far[i] {
                        continue;
                    }
                    let [u, n] = [0, 1].map(|c| mix(&|i| v[i].uv[c]).rem_euclid(1.));
                    let [tx, ty] =
                        [(u, im.width), (n, im.height)].map(|(u, n)| ((u * n as f32) as usize).min(n as usize - 1));
                    let Some(rgba) =
                        im.rgba.get(4 * (ty * im.width as usize + tx)..).and_then(|r| r.first_chunk::<4>())
                    else {
                        continue;
                    };
                    if rgba[3] < 128 {
                        continue;
                    }
                    far[i] = z;
                    let normal = turn * v.iter().zip(k).map(|(v, k)| Vec3::from(v.normal) * k).sum::<Vec3>();
                    let light = 0.9 + 1.6 * normal.normalize_or_zero().dot(Vec3::new(0.4, 0.5, 0.77)).max(0.);
                    for c in 0..3 {
                        out[4 * i + c] = (f32::from(rgba[c]) * light).min(255.) as u8;
                    }
                }
            }
        }
    }
    Ok(out)
}

pub struct Part {
    id: u32,
    /// Of `Model::pictures`; once it is sent, the material's number.
    pub texture: u32,
    pub surface: Surface,
    /// A mesh that moves has one source vertex for each it sends; one that stays has none.
    pub source: Vec<usize>,
    pub vertices: Vec<Vertex>,
    /// Until it is sent.
    pub indices: Vec<u32>,
    pub skin: Option<usize>,
    /// Whose vertices these are: up to which one, the node's, and back from where the loader put a mesh without a
    /// skeleton. (what looks the same is one mesh: the octagon's crowd is 4000 pictures)
    pub groups: Vec<(usize, usize, Mat4)>,
    /// How far its picture moves in a second.
    scroll: Vec2,
    moves: bool,
    /// It is sent each frame, but only for where it is seen from.
    stays: bool,
    /// The opacity of its vertices when a node of it fades.
    pub(crate) alpha: Vec<f32>,
    /// Its picture is what is around, as the surface mirrors it.
    pub mirrors: bool,
    /// Which of `Model::things` it is of.
    pub thing: Option<usize>,
    /// Which set of pieces it is of.
    pub set: Option<usize>,
    /// It lies over another part, with that one's light: the colors without it.
    pub over: Vec<[f32; 3]>,
    /// How far it stands out: cloth has its two sides in the same place, each seen from its own alone on the disc.
    pub out: f32,
    /// Around each of its `groups` before they move, or around all of a part that stays. Empty: it is always drawn.
    bounds: Vec<Option<Bounds>>,
}

/// From where the parts are seen, and their light.
pub struct Sight {
    eye: Four,
    /// The rows: to the right, up.
    axes: Columns,
    /// The light from everywhere, the rows of where the others come from, and their colors. None: an arena, which has
    /// its light in its colors.
    light: Option<(Four, Columns, [Four; 3])>,
    /// Nobody is seen farther than this to the left and right (`portraits`).
    between: Option<[f32; 2]>,
}
impl Sight {
    pub fn new(eye: Vec3, target: Vec3, light: Option<(Vec3, [Light; 3])>) -> Self {
        let [right, up, _] = looks(eye, target);
        let light = light.map(|(ambient, lights)| {
            let [a, b, c] = lights.map(|l| Vec3::from(l.toward).normalize_or_zero());
            (ambient.into(), Columns::rows(a, b, c), lights.map(|l| Vec3::from(l.color).into()))
        });
        Self { eye: eye.into(), axes: Columns::rows(right, up, Vec3::ZERO), light, between: None }
    }
    fn of(s: &Scene, actor: bool) -> Self {
        Self::new(s.eye.into(), s.target.into(), actor.then(|| (s.ambient.into(), s.lights)))
    }
    /// Where a surface has the picture of what is around: Direct3D's camera space reflection vector. `to`: from the eye
    /// to there, a metre long.
    fn uv(&self, to: Four, normal: Four) -> [f32; 2] {
        let r = to.less(normal.times(2. * to.dot(normal)));
        let [x, y, _] = self.axes.turn(r.three()).three();
        [0.5 + 0.5 * x, 0.5 - 0.5 * y]
    }
    /// `color` in the light.
    pub fn lit(&self, color: [f32; 3], normal: Four) -> [f32; 3] {
        let Some((ambient, from, [a, b, c])) = &self.light else { return color };
        let [x, y, z] = from.turn(normal.three()).within(0., f32::MAX).three();
        let sum = ambient.plus(a.times(x)).plus(b.times(y)).plus(c.times(z)).within(f32::MIN, 1.15).three();
        [0, 1, 2].map(|k| color[k] * sum[k])
    }
}

impl Part {
    /// One without a triangle that is otherwise the same.
    pub(crate) fn like(&self) -> Self {
        Self {
            vertices: vec![],
            source: vec![],
            indices: vec![],
            groups: vec![],
            alpha: vec![],
            over: vec![],
            bounds: vec![],
            ..*self
        }
    }
    pub(crate) fn moves(&self) -> bool {
        self.moves
    }
    /// Notes how much room it takes, so that it can be left out.
    fn measure(&mut self, m: &ModelData) {
        if self.skin.is_some() {
            return;
        }
        self.bounds = if self.moves && !self.stays {
            let mut from = 0;
            let of = |&(to, ..): &(usize, usize, Mat4)| {
                let own = &self.source[std::mem::replace(&mut from, to)..to];
                seen::around(own.iter().map(|&i| m.vertices[i].pos.into()))
            };
            self.groups.iter().map(of).collect()
        } else {
            vec![seen::around(self.vertices.iter().map(|v| v.pos.into()))]
        };
    }
    /// Whether some of it may be in the picture.
    fn shows(&self, globals: &[Mat4], faint: &[f32], seen: &Seen) -> bool {
        if self.bounds.is_empty() {
            return true;
        }
        if !self.moves || self.stays {
            return self.bounds.iter().flatten().any(|b| seen.has(*b));
        }
        self.groups.iter().zip(&self.bounds).any(|(&(_, node, local), b)| {
            // (what has faded away is nowhere)
            let gone = !self.alpha.is_empty() && faint.get(node) == Some(&0.);
            let b = b.filter(|_| !gone).and_then(|b| seen::carried(b, &(globals[node] * local)));
            b.is_some_and(|b| seen.has(b))
        })
    }

    pub fn pose(
        &mut self,
        m: &ModelData,
        globals: &[Mat4],
        palettes: &[Vec<Mat4>],
        faint: &[f32],
        seconds: f32,
        sight: &Sight,
    ) -> Result<()> {
        let mut groups = self.groups.iter();
        let (mut end, mut columns, mut seen) = (0, Columns::from(&Mat4::IDENTITY), 1.);
        let bones: Option<Vec<Columns>> = self.skin.map(|k| palettes[k].iter().map(Columns::from).collect());
        let (mut blend, mut alone) = (Default::default(), false);
        let shift = (self.scroll * seconds).fract();
        for (n, (out, &i)) in self.vertices.iter_mut().zip(&self.source).enumerate() {
            if n == end {
                let &(to, node, local) = groups.next().context("vertex of no node")?;
                (end, columns) = (to, Columns::from(&(globals[node] * local)));
                seen = faint.get(node).copied().unwrap_or(1.);
            }
            if let Some(a) = self.alpha.get(n) {
                out.color[3] = a * seen;
            }
            let v = &m.vertices[i];
            if self.scroll != Vec2::ZERO {
                out.uv = (Vec2::from(v.uv) + shift).into();
            }
            if !self.moves {
                if self.mirrors {
                    let to = Four::from(Vec3::from(out.pos)).less(sight.eye).unit();
                    out.uv = sight.uv(to, Vec3::from_slice(&out.normal).into());
                }
                continue;
            }
            let (mut at, normal) = if self.stays {
                // (where the loader put it)
                (Vec3::from(v.pos).into(), Four::from(Vec3::from(v.normal)).unit())
            } else if let Some(bones) = &bones {
                // (most have the bones of the one before)
                if n == 0 || blend != (v.joints, v.weights) {
                    blend = (v.joints, v.weights);
                    let mut all: Option<Columns> = None;
                    let mut whole = false;
                    for (j, w) in v.joints.into_iter().zip(v.weights).filter(|x| x.1 > 0.) {
                        let bone = bones.get(j as usize).context("joint outside the skeleton")?;
                        // (a bone alone only turns: the normal stays as long as it is)
                        whole = w == 1.;
                        all = Some(
                            all.map_or_else(|| if whole { *bone } else { bone.times(w) }, |all| all.with(bone, w)),
                        );
                    }
                    (columns, alone) = (all.context("vertex of no bone")?, whole);
                }
                let normal = columns.turn(v.normal);
                (columns.carry(v.pos), if alone { normal } else { normal.unit() })
            } else {
                (columns.carry(v.pos), columns.turn(v.normal).unit())
            };
            if self.out != 0. {
                at = at.plus(normal.times(self.out));
            }
            if let Some([low, high]) = sight.between {
                let [x, y, z] = at.three();
                at = Vec3::new(x.clamp(low, high), y, z).into();
            }
            if self.mirrors {
                let to = at.less(sight.eye).unit();
                out.uv = sight.uv(to, normal);
                if let Some(&color) = self.over.get(n) {
                    let [r, g, b] = sight.lit(color, normal);
                    out.color = [r, g, b, out.color[3]];
                    // (in front of the part it lies on)
                    at = at.less(to.times(0.004));
                }
            }
            out.pos = at.three();
            let [x, y, z] = normal.three();
            out.normal = [x, y, z, out.normal[3]];
        }
        Ok(())
    }
}

/// Something slim that stands in an arena, a tree or a lantern: its middle, how thick it is and how much is seen.
/// Or the branches of one, pictures that are seen through: their triangles.
pub struct Thing {
    at: Vec2,
    radius: f32,
    seen: f32,
    leaves: Vec<[Vec3; 3]>,
}
impl Thing {
    /// Whether it is between `eye` and the one who stands at `p`.
    fn hides(&self, eye: Vec3, p: Vec3) -> bool {
        if !self.leaves.is_empty() {
            return [0.3, 1.1, 1.8].iter().any(|y| self.leaves.iter().any(|t| meets(eye, p + Vec3::Y * *y, t)));
        }
        let way = p.xz() - eye.xz();
        let part = (self.at - eye.xz()).dot(way) / way.length_squared().max(0.01);
        // (one's own width beside it; what stands right behind them hides nobody)
        let beside = self.at.distance(eye.xz() + way * part.clamp(0., 1.));
        part > -0.1 && part * way.length() < way.length() - 0.2 && beside < self.radius + 0.35
    }
}
/// Whether the way from `a` to `b` goes through a triangle.
fn meets(a: Vec3, b: Vec3, [p, q, r]: &[Vec3; 3]) -> bool {
    let (way, u, v, from) = (b - a, q - p, r - p, a - p);
    let (h, k) = (way.cross(v), from.cross(u));
    let n = u.dot(h);
    let [s, t, part] = [from.dot(h), way.dot(k), v.dot(k)].map(|x| x / n);
    n.abs() > 1e-9 && s >= 0. && t >= 0. && s + t <= 1. && (0. ..0.95).contains(&part)
}

/// Streets whose wet road is see-through: the disc draws some far houses after it, so that it hides their feet.
const STREETS: [&str; 2] = ["/hn2.", "/hn3."];
/// Leaves of triangles only what is over a height.
fn over(vertices: &mut Vec<Vertex>, indices: &mut Vec<u32>, high: f32) {
    for t in std::mem::take(indices).as_chunks::<3>().0 {
        let first = vertices.len() as u32;
        for (k, &i) in t.iter().enumerate() {
            let (a, b) = (vertices[i as usize], vertices[t[(k + 1) % 3] as usize]);
            if a.pos[1] >= high {
                vertices.push(a);
            }
            if (a.pos[1] >= high) != (b.pos[1] >= high) {
                let part = (high - a.pos[1]) / (b.pos[1] - a.pos[1]);
                let (mut v, all): (Vertex, [f32; 17]) = (a, bytemuck::cast(b));
                for (x, y) in bytemuck::cast_mut::<_, [f32; 17]>(&mut v).iter_mut().zip(all) {
                    *x += (y - *x) * part;
                }
                vertices.push(v);
            }
        }
        for k in first + 2..vertices.len() as u32 {
            indices.extend([first, k - 1, k]);
        }
    }
}

/// Whether a picture that is seen through, around all of it `b`, is of branches: as large as a tree is, no glass and
/// nothing that flows.
fn leafy(look: &serde_json::Value, b: Bounds) -> bool {
    let size = b[1] - b[0];
    let plain = ["shine", "sheen", "mirrors", "scroll"].iter().all(|k| look["extras"][*k].is_null());
    look["alphaMode"] == "BLEND" && plain && size.max_element() < 9. && size.y > 2.
}
/// Whether a node only stirs around its place.
fn sways(n: &model::Node, track: &Track) -> bool {
    match track {
        Track::T(v) => v.iter().all(|t| t.distance(n.t) < 0.4),
        Track::R(v) => v.iter().all(|r| r.angle_between(n.r) < 0.15),
        Track::S(v) => v.iter().all(|s| s.distance(n.s) < 0.15),
    }
}
/// How thick the triangles of `ix` are where fighters are, between the heights `band`: the middle and the radius.
fn slim(vertices: &[Vec3], ix: &[u32], band: [f32; 2]) -> Option<(Vec2, f32)> {
    let (mut low, mut high) = (Vec2::MAX, Vec2::MIN);
    for t in ix.as_chunks::<3>().0 {
        for k in 0..3 {
            let [a, b] = [t[k], t[(k + 1) % 3]].map(|i| vertices[i as usize]);
            // the part of this edge in there
            let (from, to) = if a.y < b.y { (a, b) } else { (b, a) };
            if to.y < band[0] || from.y > band[1] {
                continue;
            }
            for y in band {
                let part = if to.y > from.y { ((y - from.y) / (to.y - from.y)).clamp(0., 1.) } else { 0. };
                let p = from.lerp(to, part);
                (low, high) = (low.min(p.xz()), high.max(p.xz()));
            }
        }
    }
    let size = high - low;
    (low.x <= high.x && size.max_element() < 2.4).then(|| ((low + high) * 0.5, size.max_element() * 0.5))
}

/// Shapes of half a face: which one each number of the tracks means, and how far each moves the points, in 1/32767 m.
#[derive(Deserialize, Default)]
struct Shape {
    slots: Vec<Option<usize>>,
    shapes: Vec<Vec<[i16; 3]>>,
}

/// A picture: its size and texels.
pub type Picture = ([u32; 2], Vec<u8>);

pub struct Model {
    file: String,
    pub data: ModelData,
    pub parts: Vec<Part>,
    /// Until they are sent. The first is white, for surfaces without one.
    pub pictures: Vec<Picture>,
    /// Those of a fighter that are to be made finer yet, the last first; until then they are sent as they are.
    rough: Vec<usize>,
    materials: Vec<u32>,
    pub skins: Vec<Vec<(usize, Mat4)>>,
    garments: Garments,
    /// What nodes do besides moving, and how much of each is seen now.
    extras: Vec<(usize, Extra)>,
    pub faint: Vec<f32>,
    pub things: Vec<Thing>,
    /// The nodes that are no more with a thing of the arena, and its number; which of the things are no more.
    breaks: Vec<(usize, usize)>,
    pub broken: u64,
    /// Of the pieces of what breaks: the nodes of each set; and of the sets in the picture their age in ticks, and how
    /// far from their place they are.
    sets: Vec<Vec<usize>>,
    flying: Vec<Option<(u32, Vec3)>>,
    /// What its face can do, the vertices of it with their points and places at rest, and what it shows.
    shapes: [Shape; 2],
    face: Vec<(usize, [Option<usize>; 2], Vec3)>,
    mood: Shapes,
    /// The nodes of the 17 bones, and of all nodes the parents before their children.
    bones: Vec<usize>,
    order: Vec<usize>,
    /// The outermost points of the body without its clothes, each in its bone's space.
    skin: Vec<(usize, Vec3)>,
}
impl Drop for Model {
    fn drop(&mut self) {
        if self.materials.is_empty() {
            return;
        }
        for part in &self.parts {
            scene::mesh(part.id, 0, Surface::Scenery, false, &[], &[]);
            if part.thing.is_some() {
                scene::mesh(part.id + FAINT, 0, Surface::Scenery, false, &[], &[]);
            }
        }
        for &id in &self.materials {
            scene::material(id, [0, 0], Filter::Smooth, &[]);
        }
    }
}

impl Model {
    /// Reads a model for this slot; `send` gives it to the engine.
    fn open(file: &str, slot: usize, polish: Option<(f32, f32)>, floor: Option<f32>) -> Result<Self> {
        let mut this = Self::on(file, &read(file)?, (1..PIECES).contains(&slot), polish, floor)?;
        let base = slot as u32 * PER_SLOT;
        if slot == 0 {
            this.parts = std::mem::take(&mut this.parts).into_iter().flat_map(seen::pieces).collect();
            ensure!(this.parts.len() < FAINT as usize, "{file} has too many pieces");
            for (i, q) in this.parts.iter_mut().enumerate() {
                q.id = i as u32;
                q.measure(&this.data);
            }
        }
        for q in &mut this.parts {
            (q.id, q.texture) = (q.id + base, q.texture + base);
        }
        Ok(this)
    }
    fn send(&mut self, slot: usize) -> Result<()> {
        let (file, base) = (&self.file, slot as u32 * PER_SLOT);
        self.materials.clear();
        for (i, (size, rgba)) in self.pictures.iter().enumerate() {
            let filter = if i == 0 { Filter::Sharp } else { Filter::Smooth };
            ensure!(scene::material(base + i as u32, *size, filter, rgba), "Cannot load a picture of {file}");
            self.materials.push(base + i as u32);
        }
        for q in &mut self.parts {
            let changes = !q.source.is_empty();
            let sent = scene::mesh(q.id, q.texture, q.surface, changes, &q.vertices, &q.indices);
            ensure!(sent, "Rejected mesh in {file}");
            if q.thing.is_some() {
                let clear: Vec<_> = q.vertices.iter().map(|v| Vertex { material: [1.; 4], ..*v }).collect();
                let sent = scene::mesh(q.id + FAINT, q.texture, Surface::Translucent, true, &clear, &q.indices);
                ensure!(sent, "Rejected mesh in {file}");
            }
            // (with finer pictures it is sent once more)
            if self.rough.is_empty() {
                q.indices = vec![];
            }
        }
        if self.rough.is_empty() {
            self.pictures = vec![];
        }
        Ok(())
    }
    /// Makes up to `most` of the pictures finer; true with the last.
    fn refine(&mut self, most: usize) -> bool {
        for _ in 0..most {
            let Some(i) = self.rough.pop() else { return false };
            let (size, rgba) = &mut self.pictures[i];
            *rgba = finer(rgba, size.map(|s| s as usize));
            *size = size.map(|s| 2 * s);
            if self.rough.is_empty() {
                return true;
            }
        }
        false
    }

    /// `actor`: a fighter; `polish`: how high the floor that mirrors is, and how much.
    pub fn read(file: &str, bytes: &[u8], actor: bool, polish: Option<(f32, f32)>) -> Result<Self> {
        Self::on(file, bytes, actor, polish, None)
    }
    /// `floor`: how high fighters stand in this arena, for its `things`.
    fn on(file: &str, bytes: &[u8], actor: bool, polish: Option<(f32, f32)>, floor: Option<f32>) -> Result<Self> {
        let info = Info::read(bytes)?;
        let data = ModelData::from_glb(bytes).map_err(|e| anyhow!("{file}: {e}"))?;
        let limit = (PER_SLOT - FAINT) as usize;
        ensure!(
            !data.prims.is_empty() && data.images.len() + 1 < PER_SLOT as usize,
            "Invalid model {file}: {} pictures",
            data.images.len()
        );
        let skins = info.skins(bytes)?;
        let mut this = Self {
            file: file.into(),
            data,
            parts: vec![],
            pictures: vec![([1, 1], vec![255; 4])],
            rough: vec![],
            materials: vec![],
            skins,
            garments: Garments::default(),
            extras: vec![],
            faint: vec![],
            things: vec![],
            breaks: vec![],
            broken: 0,
            sets: vec![],
            flying: vec![],
            shapes: Default::default(),
            face: vec![],
            mood: REST,
            bones: vec![],
            order: vec![],
            skin: vec![],
        };
        let m = &mut this.data;
        let skins: Vec<bool> = m.images.iter().map(|im| actor && skin(&im.rgba)).collect();
        for im in m.images.drain(..) {
            // (the fighters' are 128 wide or less, and seen from near)
            if actor && (8..=512).contains(&im.width) && (8..=512).contains(&im.height) {
                this.rough.push(this.pictures.len());
            }
            this.pictures.push(([im.width, im.height], im.rgba));
        }
        if actor {
            for name in BONE_NAMES {
                let at = m.nodes.iter().position(|n| n.name == name);
                this.bones.push(at.with_context(|| format!("{file} has no {name}"))?);
            }
            let joints = this.skins.first().with_context(|| format!("{file} has no skeleton"))?;
            let faces = &info.garments()["faces"];
            if !faces.is_null() {
                this.shapes = Deserialize::deserialize(faces).with_context(|| format!("{file}: its face"))?;
            }
            this.garments = Garments::new(info.garments(), joints.iter().map(|j| m.nodes[j.0].t).collect())?;
            this.skin = outline(m, &this.skins[0], &this.bones);
            // these hang from their ring alone; the file blends the two bones for viewers that cannot move the rings
            for v in m.vertices.iter_mut().filter(|v| v.joints[2] as usize != 0) {
                v.weights = [0., 0., 1., 0.];
            }
        }
        let depth = |mut i: usize| {
            let mut n = 0;
            while let Some(p) = m.nodes[i].parent.filter(|_| n < 200) {
                (i, n) = (p, n + 1);
            }
            n
        };
        this.order = (0..m.nodes.len()).collect();
        this.order.sort_by_key(|&i| depth(i));
        let rest = model::rest_globals(&m.nodes);
        let mut animated = vec![actor; m.nodes.len()];
        // (a palm in the wind stays where it is)
        let mut roams = animated.clone();
        for ch in m.clips.get("moving").iter().flat_map(|c| &c.channels) {
            animated[ch.node] = true;
            roams[ch.node] |= !sways(&m.nodes[ch.node], &ch.track);
        }
        let sets: Vec<_> = (0..m.nodes.len()).map(|i| info.number(i, "set")).collect();
        for (i, set) in sets.iter().enumerate() {
            if let Some(k) = info.number(i, "breaks") {
                animated[i] = true;
                this.breaks.push((i, k));
            }
            let Some(set) = *set else { continue };
            (animated[i], roams[i]) = (true, true);
            this.sets.resize(this.sets.len().max(set + 1), vec![]);
            this.sets[set].push(i);
        }
        // points are little pictures: a spark alone looks at the eye, of the many snowflakes every second is enough
        for p in m.prims.iter_mut().filter(|p| info.points(p.node as usize)) {
            let (start, count) = (p.first_index as usize, p.count as usize);
            let points = m.indices.get(start..start + count).context("bad points")?.to_vec();
            p.first_index = m.indices.len() as u32;
            // (the vertices are where their node puts them)
            let size = m.nodes[p.node as usize].s;
            for (n, &i) in points.iter().step_by(2).enumerate() {
                let (v, first) = (*m.vertices.get(i as usize).context("bad point")?, m.vertices.len() as u32);
                for (x, y) in [(0., 0.), (1., 0.), (1., 1.), (0., 1.)] {
                    let mut v = v;
                    // (the flakes do not turn: half of them lie across, so that some are seen from any side)
                    v.pos[n % 2 * 2] += (x - 0.5) * 0.05 * size.x;
                    v.pos[1] += (y - 0.5) * 0.05 * size.y;
                    v.uv = [x, 1. - y];
                    m.vertices.push(v);
                }
                m.indices.extend([0, 1, 2, 0, 2, 3].map(|k| first + k));
            }
            p.count = m.indices.len() as u32 - p.first_index;
        }
        let mut size = vec![0; m.nodes.len()];
        for p in &m.prims {
            size[p.node as usize] += p.count / 3;
        }
        // shortcut: only so much of what comes and goes (spray, leaves, sparks) is moved each frame, the largest things
        // are left out: draw all when the engine can draw many copies of a mesh
        let mut left = vec![false; m.nodes.len()];
        if let Some(clip) = m.clips.get_mut(GOING) {
            for ch in &clip.channels {
                left[ch.node] = true;
            }
            let mut going: Vec<usize> = (0..left.len()).filter(|&i| left[i]).collect();
            let mut since = vec![0; left.len()];
            // (and large things that are there nearly always: DOATEC's floor)
            for ch in &clip.channels {
                if let Track::S(v) = &ch.track {
                    let first = ch.times.iter().zip(v).find(|x| x.1.max_element() > 0.);
                    since[ch.node] = first.map_or(0, |x| (x.0 * 60.) as u32);
                    let ends = ch.times.iter().skip(1).copied().chain([clip.duration]);
                    let on: f32 = ch
                        .times
                        .iter()
                        .zip(ends)
                        .zip(v)
                        .filter(|x| x.1.max_element() > 0.)
                        .map(|((a, b), _)| b - a)
                        .sum();
                    left[ch.node] = on < clip.duration * 0.9 || size[ch.node] < 100;
                }
            }
            // (of a flock those that are there first: the others are its birds with their wings elsewhere)
            going.sort_by_key(|&i| (size[i], since[i]));
            let mut room = MOST;
            for i in going {
                // (a vertex or two a triangle)
                let Some(rest) = room.checked_sub(2 * size[i] as usize) else { break };
                (room, left[i]) = (rest, false);
            }
            clip.channels.retain(|ch| !left[ch.node]);
            for ch in &clip.channels {
                (animated[ch.node], roams[ch.node]) = (true, true);
            }
        }
        for i in (0..m.nodes.len()).filter(|&i| !actor && !left[i]) {
            let spark = info.points(i).then(|| Extra { face: Some(true), ahead: None, alpha: vec![], rate: 1. });
            // (the flakes of a node are around it, not at it: they do not turn)
            let spark = spark.filter(|_| size[i] == 2);
            let e = info.extra(i).map(|e| Extra { face: e.face.or(spark.as_ref().and(Some(true))), ..e }).or(spark);
            if let Some(e) = e {
                (animated[i], roams[i]) = (true, true);
                this.extras.push((i, e));
            }
        }
        // what may hide a fighter: high enough, slim and in the arena itself
        let mut thing: Vec<Option<usize>> = vec![None; m.nodes.len()];
        let places: Vec<Vec3> =
            if floor.is_some() { m.vertices.iter().map(|v| v.pos.into()).collect() } else { vec![] };
        for (i, to) in thing.iter_mut().enumerate().filter(|_| floor.is_some()) {
            let mut ix = vec![];
            for (k, p) in m.prims.iter().filter(|p| p.node as usize == i).enumerate() {
                // (a tree is as slim as its trunk: its branches are seen through)
                if info.materials.get(info.part(i, k)?.0).is_some_and(|look| look["alphaMode"] == "BLEND") {
                    continue;
                }
                ix.extend_from_slice(
                    m.indices
                        .get(p.first_index as usize..)
                        .and_then(|x| x.get(..p.count as usize))
                        .context("bad triangle list")?,
                );
            }
            let Some(floor) = floor.filter(|_| ix.len() >= 3 && !roams[i] && !left[i]) else { continue };
            let top = ix.iter().map(|&i| places[i as usize].y).fold(f32::MIN, f32::max);
            if let Some((at, radius)) = slim(&places, &ix, [floor + 0.4, floor + 2.]).filter(|_| top > floor + 1.) {
                *to = Some(this.things.len());
                this.things.push(Thing { at, radius, seen: 1., leaves: vec![] });
            }
        }
        let fades = |node: usize| this.extras.iter().any(|(i, e)| *i == node && !e.alpha.is_empty());
        let (mut before, mut k, mut sheens) = (usize::MAX, 0, vec![]);
        let (road, mut laid) = (floor.filter(|_| STREETS.iter().any(|s| file.contains(s))), false);
        for p in &m.prims {
            let node = p.node as usize;
            k = if node == before { k + 1 } else { 0 };
            before = node;
            if left[node] || !info.shown(node) {
                continue;
            }
            let (material, skin) = info.part(node, k)?;
            let look = info.materials.get(material).context("missing material")?;
            let faded = fades(node);
            let mut thing = thing[node].filter(|_| look["alphaMode"] != "BLEND");
            let clear = faded || look["alphaMode"] == "BLEND";
            let surface = match (actor, clear) {
                (true, _) => Surface::Actor,
                (_, true) => Surface::Translucent,
                _ => Surface::Scenery,
            };
            let mut up = Some(node);
            let mut moves = false;
            while let Some(k) = up {
                moves |= animated[k];
                up = m.nodes[k].parent;
            }
            let scroll = [0, 1].map(|c| look["extras"]["scroll"][c].as_f64().unwrap_or(0.) as f32).into();
            let start = p.first_index as usize;
            let ix = m.indices.get(start..start + p.count as usize).context("bad triangle list")?;
            let lo = *ix.iter().min().context("empty part")? as usize;
            let hi = *ix.iter().max().context("empty part")? as usize;
            for &(i, brows, mouth) in info.face(node, k) {
                let at = m.vertices.get(lo + i).context("a face without its vertex")?.pos.into();
                this.face.push((lo + i, [brows, mouth], at));
            }
            if floor.is_some() && !moves && !faded {
                let leaves: Vec<_> =
                    ix.as_chunks::<3>().0.iter().map(|t| t.map(|i| Vec3::from(m.vertices[i as usize].pos))).collect();
                if seen::around(leaves.iter().flatten().copied()).is_some_and(|b| leafy(look, b)) {
                    thing = Some(this.things.len());
                    this.things.push(Thing { at: Vec2::ZERO, radius: 0., seen: 1., leaves });
                }
            }
            let extras = &look["extras"];
            let mirrors = extras["mirrors"] == true;
            // the disc's own strength and power of the highlight
            let [strong, power] = [0, 1].map(|c| extras["shine"][c].as_f64().unwrap_or(0.) as f32);
            let bare = look["alphaMode"].is_null() && p.texture.is_some_and(|t| skins.get(t).is_some_and(|s| *s));
            let factor =
                [0, 1, 2, 3].map(|c| look["pbrMetallicRoughness"]["baseColorFactor"][c].as_f64().unwrap_or(1.) as f32);
            let fogged = if info.number(node, "clear").is_some() { 0. } else { 16. };
            let mut vertices: Vec<_> = m
                .vertices
                .get(lo..=hi)
                .context("bad vertex")?
                .iter()
                .map(|v| {
                    let mut color = v.color;
                    for (c, x) in color.iter_mut().enumerate() {
                        *x *= factor[c];
                        if c < 3 {
                            *x = x.max(0.).powf(1. / 2.2);
                        }
                    }
                    let material = match surface {
                        // (2: skin, which the light goes into)
                        Surface::Actor if bare => [0.4 * strong, 14., 2., 1.],
                        Surface::Actor => [0.5 * strong, 1.6 * power.max(5.), 0., 1.],
                        // (the mesh is where its node puts it, if it stays there)
                        Surface::Scenery => {
                            let shine = polish.filter(|p| !moves && (v.pos[1] - p.0).abs() < 0.08).map_or(0., |p| p.1);
                            [0.3 * shine, 30., 0., shine]
                        }
                        _ => [1.; 4],
                    };
                    // (16: in the fog, where there is one)
                    Vertex { pos: v.pos, normal: Vec3::from(v.normal).extend(fogged).into(), uv: v.uv, color, material }
                })
                .collect();
            let mut indices: Vec<_> = ix.iter().map(|i| i - lo as u32).collect();
            let texture = p.texture.map_or(0, |t| 1 + t as u32);
            let out = if actor && look["doubleSided"] == false { 0.0015 } else { 0. };
            let changes = moves || mirrors || scroll != Vec2::ZERO;
            let source = if changes { (lo..=hi).collect() } else { vec![] };
            if let Some(high) = road.filter(|_| !changes && extras["sheen"].is_null()) {
                if surface == Surface::Translucent && vertices.iter().all(|v| (v.pos[1] - high).abs() < 0.4) {
                    laid = true;
                } else if laid {
                    over(&mut vertices, &mut indices, high - 0.4);
                }
            }
            let local =
                if skin.is_none() && rest[node].determinant() != 0. { rest[node].inverse() } else { Mat4::IDENTITY };
            let like = |q: &Part| {
                (q.texture, q.surface, q.moves, q.scroll, q.mirrors, q.out)
                    == (texture, surface, moves, scroll, mirrors, out)
                    && q.over.is_empty()
                    && (q.thing, q.set) == (thing, sets[node])
                    && q.alpha.is_empty() != faded
                    && q.vertices.len() + vertices.len() < 60_000
            };
            // (what is seen through keeps its order)
            let with = match (actor, surface) {
                (true, _) => None,
                (_, Surface::Scenery) => this.parts.iter().rposition(like),
                // (nor do sprites that come and go cross what stays: a neon sign is under the wet road that mirrors it)
                _ if moves => this
                    .parts
                    .iter()
                    .rposition(like)
                    .filter(|&n| this.parts[n..].iter().all(|q| q.moves || q.surface != Surface::Translucent)),
                _ => this.parts.len().checked_sub(1).filter(|&n| like(&this.parts[n])),
            };
            // silk, satin and metal have a second picture over the first
            if let Some(t) = extras["sheen"].as_u64() {
                let groups = vec![(vertices.len(), node, local)];
                let mut vertices = vertices.clone();
                // (on ice and glass only as much as there is of them)
                let part = extras["part"].as_f64().unwrap_or(1.) as f32;
                let blends = look["alphaMode"] == "BLEND";
                let near = |v: &mut Vertex| {
                    v.material = [1.; 4];
                    v.color[3] = if blends { v.color[3] * part } else { 1. };
                };
                vertices.iter_mut().for_each(near);
                sheens.push(Part {
                    id: 0,
                    texture: 1 + t as u32,
                    surface: Surface::Translucent,
                    source: (lo..=hi).collect(),
                    over: vertices.iter().map(|v| [v.color[0], v.color[1], v.color[2]]).collect(),
                    vertices,
                    indices: indices.clone(),
                    skin,
                    groups,
                    scroll: Vec2::ZERO,
                    // (so that it comes in front of what it lies on)
                    moves: true,
                    stays: !moves,
                    alpha: vec![],
                    mirrors: true,
                    thing: None,
                    set: sets[node],
                    out,
                    bounds: vec![],
                });
            }
            if let Some(n) = with {
                let q = &mut this.parts[n];
                let first = q.vertices.len() as u32;
                q.indices.extend(indices.iter().map(|i| i + first));
                q.alpha.extend(vertices.iter().filter(|_| faded).map(|v| v.color[3]));
                q.vertices.extend(vertices);
                q.source.extend(source);
                q.groups.push((q.vertices.len(), node, local));
                continue;
            }
            ensure!(this.parts.len() < limit, "{file} has too many parts");
            let id = this.parts.len() as u32;
            let groups = vec![(vertices.len(), node, local)];
            let alpha = vertices.iter().filter(|_| faded).map(|v| v.color[3]).collect();
            this.parts.push(Part {
                id,
                texture,
                surface,
                source,
                vertices,
                indices,
                skin,
                groups,
                scroll,
                moves,
                stays: false,
                alpha,
                mirrors,
                thing,
                set: sets[node],
                over: vec![],
                out,
                bounds: vec![],
            });
        }
        for mut q in sheens {
            q.id = this.parts.len() as u32;
            ensure!(this.parts.len() < limit, "{file} has too many parts");
            this.parts.push(q);
        }
        let m = &mut this.data;
        // what is seen through is drawn after what is not
        this.parts.sort_by_key(|p| matches!(p.surface, Surface::Translucent | Surface::Additive));
        m.indices.clear();
        m.prims.clear();
        m.clips.values_mut().for_each(share);
        Ok(this)
    }

    /// What takes the vertices of each skin to where the nodes are.
    pub fn palettes(&self, globals: &[Mat4]) -> Vec<Vec<Mat4>> {
        self.skins.iter().map(|k| k.iter().map(|&(j, inverse)| globals[j] * inverse).collect()).collect()
    }

    /// The meshes to draw after everybody: what is seen through.
    fn move_parts(&mut self, globals: &[Mat4], s: &mut Scene, sight: &Sight, seen: &Seen) -> Result<Vec<u32>> {
        let mut clear = vec![];
        let palettes = self.palettes(globals);
        for p in &mut self.parts {
            let away = p.set.is_some_and(|k| self.flying.get(k).is_none_or(Option::is_none)); // (`self.parts` is lent)
            if away || !p.shows(globals, &self.faint, seen) {
                continue;
            }
            p.pose(&self.data, globals, &palettes, &self.faint, s.tick as f32 / 60., sight)?;
            ensure!(p.source.is_empty() || scene::mesh_move(p.id, &p.vertices), "Cannot move a mesh of {}", self.file);
            let seen = p.thing.map_or(1., |i| self.things[i].seen);
            if seen < 1. {
                let faint = |v: &Vertex| Vertex {
                    material: [1.; 4],
                    color: (Vec4::from(v.color) * Vec3::ONE.extend(seen)).into(),
                    ..*v
                };
                let vertices: Vec<_> = p.vertices.iter().map(faint).collect();
                ensure!(scene::mesh_move(p.id + FAINT, &vertices), "Cannot move a mesh of {}", self.file);
                clear.push(p.id + FAINT);
                continue;
            }
            if p.surface == Surface::Translucent { &mut clear } else { &mut s.meshes }.push(p.id);
        }
        Ok(clear)
    }

    /// Makes a face: every shape moves the points by as much as there is of it.
    pub fn express(&mut self, mood: &Shapes) {
        if self.mood == *mood {
            return;
        }
        self.mood = *mood;
        for (v, points, rest) in &self.face {
            let mut at = *rest;
            for ((half, point), much) in self.shapes.iter().zip(points).zip(mood) {
                for (slot, much) in half.slots.iter().zip(much).filter(|s| *s.1 != 0.) {
                    let by = slot.and_then(|k| half.shapes.get(k)?.get((*point)?));
                    at += by.map_or(Vec3::ZERO, |d| Vec3::from(d.map(f32::from)) * (much / 32767.));
                }
            }
            self.data.vertices[*v].pos = at.into();
        }
    }

    fn act(&mut self, s: &mut Scene, bones: &Bones, floor: f32) -> Result<()> {
        self.act_between(s, bones, floor, [f32::MIN, f32::MAX])
    }
    /// Where the nodes are with a fighter's bones, and what hangs from them.
    pub fn stand(&mut self, bones: &[Mat4], tick: u32, floor: f32) -> Vec<Mat4> {
        let mut globals = vec![Mat4::IDENTITY; self.data.nodes.len()];
        for &i in &self.order {
            let n = &self.data.nodes[i];
            let own = Mat4::from_scale_rotation_translation(n.s, n.r, n.t);
            globals[i] = match self.bones.iter().position(|&b| b == i) {
                Some(k) => bones[k],
                None => n.parent.map_or(own, |p| globals[p] * own),
            };
        }
        let joints = &self.skins[0];
        let mut world: Vec<_> = joints.iter().map(|j| globals[j.0]).collect();
        self.garments.act(&mut world, tick, floor);
        for (j, m) in joints.iter().zip(world) {
            globals[j.0] = m;
        }
        globals
    }
    fn act_between(&mut self, s: &mut Scene, bones: &Bones, floor: f32, between: [f32; 2]) -> Result<()> {
        let bones = rest_on(bones, &self.skin, floor).map(|(turn, at)| Mat4::from_rotation_translation(turn, at));
        let globals = self.stand(&bones, s.tick, floor);
        let sight = Sight { between: (between != [f32::MIN, f32::MAX]).then_some(between), ..Sight::of(s, true) };
        // (its sheen before what the arena has of glass and mist)
        let sheen = self.move_parts(&globals, s, &sight, &Seen::default())?;
        s.meshes.extend(sheen);
        Ok(())
    }

    /// `who` is not to be hidden by something slim.
    fn arena(&mut self, s: &mut Scene, who: &[Vec3], seen: &Seen) -> Result<Vec<u32>> {
        let eye = Vec3::from(s.eye);
        for t in &mut self.things {
            let hides = who.iter().any(|p| t.hides(eye, *p));
            // (right before the eye even little of it veils the whole picture)
            let near = ((t.at.distance(eye.xz()) - t.radius - 1.) / 2.).clamp(0., 1.);
            t.seen = (t.seen + if hides { -FADES } else { FADES })
                .clamp(if t.leaves.is_empty() { HARDLY * near } else { THIN }, 1.);
        }
        let globals = self.around(s.tick, s.eye.into(), s.target.into());
        self.move_parts(&globals, s, &Sight::of(s, false), seen)
    }
    /// The pieces of what was hit, `blows` ticks ago each.
    fn pieces(&mut self, s: &mut Scene, things: &[Post], blows: &[(usize, u32)]) -> Result<Vec<u32>> {
        self.strew(things, blows);
        if self.flying.iter().all(Option::is_none) {
            return Ok(vec![]);
        }
        let globals = self.around(s.tick, s.eye.into(), s.target.into());
        self.move_parts(&globals, s, &Sight::of(s, false), &Seen::default())
    }
    /// The same, for `around`.
    pub fn strew(&mut self, things: &[Post], blows: &[(usize, u32)]) {
        self.flying = vec![None; self.sets.len()];
        for &(k, age) in blows {
            if let Some((set, by)) = things.get(k).and_then(|t| t.pieces)
                && let Some(to) = self.flying.get_mut(set)
            {
                *to = Some((age, Vec3::new(by.x, 0., by.y)));
            }
        }
    }
    /// Whether these are pieces of something that is whole.
    pub fn away(&self, p: &Part) -> bool {
        p.set.is_some_and(|k| self.flying.get(k).is_none_or(Option::is_none))
    }
    /// Where an arena's nodes are, seen from `eye`; and how much of each is seen.
    pub fn around(&mut self, tick: u32, eye: Vec3, target: Vec3) -> Vec<Mat4> {
        let mut nodes = self.data.nodes.clone();
        for name in ["moving", GOING] {
            let Some(clip) = self.data.clips.get(name) else { continue };
            let t = tick as f32 / 60. % clip.duration.max(1. / 60.);
            for (ch, (a, b, f)) in keys(clip, t) {
                let f = if name == GOING { 0. } else { f };
                let n = &mut nodes[ch.node];
                match &ch.track {
                    Track::T(v) => n.t = v[a].lerp(v[b], f),
                    Track::R(v) => n.r = v[a].slerp(v[b], f),
                    Track::S(v) => n.s = v[a].lerp(v[b], f),
                }
            }
        }
        let mut ages: Vec<u32> = vec![];
        for (k, (age, by)) in self.flying.iter().enumerate().filter_map(|(k, f)| Some((k, (*f)?))) {
            if let Some(clip) = self.data.clips.get(&k.to_string()) {
                // (in the end they lie there)
                let t = (age as f32 / 60.).min(clip.duration);
                for (ch, (a, b, f)) in keys(clip, t) {
                    let n = &mut nodes[ch.node];
                    match &ch.track {
                        Track::T(v) => n.t = v[a].lerp(v[b], f),
                        Track::R(v) => n.r = v[a].slerp(v[b], f),
                        Track::S(v) => n.s = v[if f < 1. { a } else { b }],
                    }
                }
            }
            ages.resize(nodes.len(), 0);
            for &i in &self.sets[k] {
                nodes[i].t += by;
                ages[i] = age;
            }
        }
        for &(i, _) in self.breaks.iter().filter(|b| self.broken >> b.1 & 1 != 0) {
            nodes[i].s = Vec3::ZERO;
        }
        let mut globals = model::rest_globals(&nodes);
        let [right, up, back] = looks(eye, target);
        let flat = Mat3::from_rotation_y(back.x.atan2(back.z));
        self.faint.resize(nodes.len(), 1.);
        for (i, e) in &self.extras {
            if !e.alpha.is_empty() {
                let tick = ages.get(*i).copied().unwrap_or(tick);
                self.faint[*i] = e.alpha[(tick as f32 / 60. * e.rate) as usize % e.alpha.len()];
            }
            if let Some(tilt) = e.face {
                let n = &nodes[*i];
                let at = e.ahead.map_or(n.t, |far| eye - back * far);
                // (a lamp's flare looks at the eye from where it is: on the disc it is turned to one, so it leans)
                let flare = !tilt && (self.data.nodes[*i].r * Vec3::Y).y < 0.9;
                let (turn, r) = match (flare, tilt) {
                    (true, _) => (
                        {
                            let [right, up, back] = looks(eye, at);
                            Mat3::from_cols(right, up, back)
                        },
                        glam::Quat::IDENTITY,
                    ),
                    (_, true) => (Mat3::from_cols(right, up, back), n.r),
                    _ => (flat, n.r),
                };
                globals[*i] = Mat4::from_translation(at)
                    * Mat4::from_mat3(turn)
                    * Mat4::from_scale_rotation_translation(n.s, r, Vec3::ZERO);
            }
        }
        globals
    }
}

/// Drops the times of channels that have the first one's: `keys` looks them up once. (the octagon's crowd has 12000)
fn share(clip: &mut model::Clip) {
    if let Some((first, rest)) = clip.channels.split_first_mut() {
        rest.iter_mut().filter(|ch| ch.times == first.times).for_each(|ch| ch.times = vec![]);
    }
}
/// The channels of `clip`, and between which of their keys `t` is and how far. (one without times has the first's)
fn keys(clip: &model::Clip, t: f32) -> impl Iterator<Item = (&model::Channel, (usize, usize, f32))> {
    let first = clip.channels.first().map_or((0, 0, 0.), |ch| model::sample_index(&ch.times, t));
    clip.channels
        .iter()
        .map(move |ch| (ch, if ch.times.is_empty() { first } else { model::sample_index(&ch.times, t) }))
}

/// Whether a picture is bare skin: it is of skin's colors nearly everywhere, and even.
fn skin(rgba: &[u8]) -> bool {
    let like = |p: &[u8]| {
        let [r, g, b] = [p[0], p[1], p[2]].map(f32::from);
        let (red, warm) = (g / r.max(1.), b / r.max(1.));
        r > 60. && (0.55..0.9).contains(&red) && (0.35..0.82).contains(&warm) && g > b * 1.05
    };
    let all = rgba.len() / 4;
    let some = rgba.as_chunks::<4>().0.iter().step_by(1 + all / 1000);
    let count = some.len();
    some.filter(|p| like(&p[..])).count() * 10 > count * 8
}

/// The picture's axes: to the right, up, and back to the eye.
fn looks(eye: Vec3, target: Vec3) -> [Vec3; 3] {
    let back = (eye - target).normalize_or(Vec3::Z);
    let right = Vec3::Y.cross(back).normalize_or(Vec3::X);
    [right, back.cross(right), back]
}

/// A picture of the sheet (its corner and size there), standing at `at` with half its size `half`.
fn card([right, up, _]: [Vec3; 3], at: Vec3, half: Vec2, from: Vec2, size: Vec2, color: Vec4) -> [Vertex; 4] {
    [(-1., -1.), (1., -1.), (1., 1.), (-1., 1.)].map(|(x, y)| Vertex {
        pos: (at + right * x * half.x + up * y * half.y).into(),
        // (a little inside: the neighbours' edges must not show)
        uv: ((from + 2. + Vec2::new((x + 1.) / 2., (1. - y) / 2.) * (size - 4.)) / SHEET_SIZE).into(),
        color: color.into(),
        material: [1.; 4],
        normal: [0., 0., 0., 16.],
    })
}

/// Half a cloud's width and height, and how much of it is seen, after `age` ticks: the disc's sizes at four times.
fn cloud(kind: Fx, age: f32) -> (Vec2, f32) {
    let (wide, high, at, alpha, keeps) = match kind {
        Fx::Step => ([0.107, 0.26, 0.37, 0.667], [0.13, 0.147, 0.229, 0.32], [3., 8., 40.], 0.42, 0.96),
        Fx::Land => ([0.48, 0.53, 1., 3.78], [0.24, 0.27, 0.5, 1.6], [3., 8., 110.], 0.56, 0.96),
        _ => ([0.09, 0.32, 1.77, 7.87], [0.04, 0.12, 0.75, 3.3], [2., 6., 90.], 0.57, 0.9875),
    };
    let size = |v: [f32; 4]| {
        let times = [0., at[0], at[1], at[2]];
        let k = (1..3).find(|&k| age < times[k]).unwrap_or(3);
        let t = ((age - times[k - 1]) / (times[k] - times[k - 1])).clamp(0., 1.);
        (v[k - 1] + (v[k] - v[k - 1]) * t) * 0.8
    };
    let fade = (f32::from(kind.life()) - age).min(12.) / 12.;
    (Vec2::new(size(wide), size(high)), alpha * f32::powf(keeps, age) * fade)
}

/// Dust and splashes as a mesh, flashes as the scene's lights.
fn puffs(s: &mut Scene, all: &[Puff], clear: &mut Vec<u32>) {
    let lit = (Vec3::from(s.ambient) + Vec3::from(s.lights[0].color) * 0.6).min(Vec3::ONE);
    let (mut over, light, flash) = cards(s.eye.into(), s.target.into(), lit, all);
    s.flash = flash.map(|(color, at)| (color.into(), at.into())).or(s.flash);
    if !light.is_empty() {
        s.sparks = Some((SHEET, bytemuck::cast_slice(&light).to_vec()));
    }
    if !over.is_empty() {
        over.resize(8 * PUFFS, Vertex::default());
        if scene::mesh_move(SHEET, &over) {
            clear.push(SHEET);
        }
    }
}

/// The corners of clouds (four each) and of flashes (six each), pictures of the effects' sheet; and the last flash's
/// color and place. `lit`: the light on dust.
#[allow(clippy::type_complexity)]
pub fn cards(eye: Vec3, target: Vec3, lit: Vec3, all: &[Puff]) -> (Vec<Vertex>, Vec<Vertex>, Option<(Vec3, Vec3)>) {
    let axes = looks(eye, target);
    let mut flash = None;
    let small = |i: usize| (Vec2::new(64. * i as f32, 128.), Vec2::splat(64.));
    let (mut over, mut light) = (vec![], vec![]);
    for p in all {
        let age = f32::from(p.age);
        let left = 1. - age / f32::from(p.kind.life());
        match p.kind {
            Fx::Hit(_) | Fx::Guard => {
                // (bursts 2 to 5 of the row: a flash, then its rays)
                let (picture, size, color) = match p.kind {
                    Fx::Hit(hard) => {
                        let picture = [3, 4, 5, 6][(p.age as usize / 3).min(3)];
                        (picture, 0.3 + 0.16 * f32::from(hard), Vec3::new(1.25, 1., 0.75))
                    }
                    _ => ([3, 6, 6][p.age as usize / 4], 0.22, Vec3::new(0.45, 0.75, 1.3)),
                };
                let ((from, size_there), color) = (small(picture), color * left);
                let half = Vec2::splat(size * (0.7 + 0.6 * (1. - left)));
                // (before the body it hits)
                let q = card(axes, p.at + axes[2] * 0.25, half, from, size_there, color.extend(1.));
                light.extend([q[0], q[1], q[2], q[0], q[2], q[3]]);
                flash = Some((color, p.at));
            }
            Fx::Burst => {
                // (white-hot, then smoke that grows and drifts; the picture itself is brown)
                let at = p.at + Vec3::new(0., 0.01, 0.02) * age;
                let hot = (1. - age / 26.).max(0.);
                let smoke = (Vec3::new(1.1, 1.5, 2.1) * (0.8 + 3. * hot)).extend(left * (0.45 + 0.55 * hot));
                let (from, there) = small(0);
                over.extend(card(axes, at, Vec2::splat(1.1 + age / 20.), from, there, smoke));
                let (from, there) = small(3);
                let glow = (Vec3::new(0.7, 0.9, 1.6) * hot).extend(1.);
                let q = card(axes, at + axes[2] * 0.3, Vec2::splat(1.2), from, there, glow);
                light.extend([q[0], q[1], q[2], q[0], q[2], q[3]]);
                flash = Some((Vec3::splat(1.5) * left, p.at));
            }
            Fx::Splash => {
                let k = p.age.min(16) as f32;
                let from = Vec2::new(k % 4., (k / 4.).floor()) * 128. + Vec2::Y * 192.;
                let half = Vec2::splat(0.55);
                let color = Vec4::new(1., 1., 1., 0.9 * (left * 3.).min(1.));
                over.extend(card(axes, p.at + Vec3::Y * half.y * 0.8, half, from, Vec2::splat(128.), color));
            }
            _ => {
                let (half, alpha) = cloud(p.kind, age);
                let at = p.at + Vec3::Y * (0.03 + half.y * 0.5) + axes[2] * 0.4;
                // (right before the eye it would veil the whole picture)
                let alpha = alpha * (eye.distance(at) / half.x - 1.).clamp(0., 1.);
                // a running picture first, then one that only grows
                let k = p.age.min(13);
                let run = Vec2::new(f32::from(k / 4) * 128. + f32::from(k % 2) * 64., f32::from(k % 4 / 2) * 64.);
                let turn = ((age - 8.) / 6.).clamp(0., 1.);
                let color = lit * Vec3::new(1., 0.95, 0.88);
                let (from, size) = small(0);
                let run = card(axes, at, half, run, Vec2::splat(64.), color.extend(alpha * (1. - turn)));
                let still = card(axes, at, half, from, size, color.extend(alpha * turn));
                over.extend(run.into_iter().chain(still).map(|mut v| {
                    // (its soft edge lies on the floor, which would cut it off in a line)
                    v.pos[1] = v.pos[1].max(p.at.y + 0.01);
                    v
                }));
            }
        }
    }
    (over, light, flash)
}

/// The arena's own lights on the fighters.
pub fn light(s: &mut Scene, a: &Arena) -> [f32; 3] {
    // (what the picture adds: its shadows never get as black as a real dark night)
    s.ambient = a.light.ambient.map(|x| x.max(0.36) + 0.12);
    // (a sun as bright as the disc's would burn out the clothes: together no more than this)
    let sum: Vec3 = a.light.lights.iter().map(|l| Vec3::from(l.1)).sum();
    let dim = (1.1 / sum.max_element().max(0.01)).min(1.);
    for (to, &(toward, color)) in s.lights.iter_mut().zip(&a.light.lights) {
        *to = Light { toward, color: color.map(|c| c * dim) };
    }
    if let Some((color, [from, to])) = a.light.fog {
        let slope = 255. / (to - from);
        s.fog = Some((color, [to * slope, -slope / 1000., 0.]));
        s.background = Some(color.map(|c| (c * 255.) as u8));
    }
    // the shadow falls from the strongest light, but never flatter than this
    let toward = Vec3::from(s.lights[0].toward);
    Vec3::new(toward.x, toward.y.max(0.75), toward.z).normalize().into()
}

/// Where an arena leaves the third light free, it comes from behind the fighters: it draws their edges.
pub fn rim(s: &mut Scene) {
    if s.lights[2].color == [0.; 3] {
        let [right, _, back] = looks(s.eye.into(), s.target.into());
        let toward = (right * 0.5 - back + Vec3::Y * 0.7).normalize();
        s.lights[2] = Light { toward: toward.into(), color: s.ambient.map(|x| 0.3 + 0.5 * x) };
    }
}

/// How high the arena's floor that mirrors is, and how much it does.
fn polish(arena: &Arena) -> Option<(f32, f32)> {
    POLISHED.iter().find(|p| p.0 == arena.id).map(|p| (arena.floor.high, p.1))
}

#[derive(Default)]
pub(crate) struct View {
    slots: [Option<Model>; SLOTS],
    /// Of the arena below, read when a round starts: where one falls into it there is no time to.
    below: Vec<Model>,
    seen: Seen,
}
impl View {
    fn model(&mut self, slot: usize, file: &str, polish: Option<(f32, f32)>) -> Result<&mut Model> {
        self.model_on(slot, file, polish, None)
    }
    fn model_on(
        &mut self,
        slot: usize,
        file: &str,
        polish: Option<(f32, f32)>,
        floor: Option<f32>,
    ) -> Result<&mut Model> {
        self.model_soon(slot, file, polish, floor, usize::MAX)
    }
    /// `fine`: how many of a fighter's pictures are made finer now.
    fn model_soon(
        &mut self,
        slot: usize,
        file: &str,
        polish: Option<(f32, f32)>,
        floor: Option<f32>,
        fine: usize,
    ) -> Result<&mut Model> {
        let entry = &mut self.slots[slot];
        if entry.as_ref().is_none_or(|m| m.file != file) {
            *entry = None;
            let mut m = match self.below.iter().position(|m| m.file == file) {
                Some(i) => self.below.swap_remove(i),
                None => Model::open(file, slot, polish, floor)?,
            };
            m.refine(fine);
            m.send(slot)?;
            *entry = Some(m);
        } else if let Some(m) = entry
            && m.refine(fine)
        {
            m.send(slot)?;
        }
        entry.as_mut().context("Missing model")
    }
    /// Reads the arena one can fall into from here.
    fn look_below(&mut self, data: &Catalog, g: &Session) -> Result<()> {
        let next = g.next(data)?.map(|i| &data.arenas[i]);
        let files: Vec<_> = next.iter().flat_map(|a| [Some(&a.file), a.pieces.as_ref()]).flatten().collect();
        self.below.retain(|m| files.contains(&&m.file));
        let Some(a) = next else { return Ok(()) };
        for (slot, file) in [0, PIECES].into_iter().zip(files) {
            let held = self.below.iter().chain(self.slots.iter().flatten()).any(|m| m.file == *file);
            if !held {
                let (polish, floor) = if slot == 0 { (polish(a), Some(a.floor.high)) } else { (None, None) };
                self.below.push(Model::open(file, slot, polish, floor)?);
            }
        }
        Ok(())
    }
    pub fn draw(&mut self, data: &Catalog, g: &Session, aspect: f32) -> Result<Scene> {
        const { assert!(BONE_NAMES.len() == NBONES) };
        let mut s = Scene::new([0., 1.45, 4.], [0., 1., 0.], 0.62);
        s.clip = [0.08, 30000.];
        s.background = Some([0; 3]);
        s.ambient = [0.62, 0.61, 0.64];
        let dir = [0.36, 0.84, 0.4];
        s.lights[0] = Light { toward: dir, color: [0.56, 0.52, 0.47] };
        s.lights[1] = Light { toward: [-0.4, 0.44, -0.8], color: [0.22, 0.27, 0.36] };
        s.tick = g.game.as_ref().map_or(g.age, |f| f.ticks);
        let mut toward = dir;
        let arena = &data.arenas[g.place(data)];
        let polish = polish(arena);
        if !matches!(g.page, Page::Select(_)) {
            toward = light(&mut s, arena);
            s.mirror = polish.map(|p| p.0);
        }
        let mut points = [[0.; 3]; 2];
        // the menus look from where a fight starts
        let start = &arena.floor;
        let here = Vec2::from(start.start);
        let stand = Vec3::new(here.x, start.high, here.y);
        if let Some(f) = &g.game {
            // (a shake dies down)
            let k = f32::from(f.shake) / f32::from(SHAKE);
            let t = f.ticks as f32;
            let jolt = Vec3::new((t * 2.1).sin(), (t * 2.9).cos(), 0.) * 0.035 * k * k;
            // (a narrow window sees as much to the sides)
            s.fov = f.camera.fov * (1.33 / aspect).max(1.);
            (s.eye, s.target) = ((f.camera.eye + jolt).into(), (f.camera.target + jolt).into());
            rim(&mut s);
            let (mut low, mut high) = (Vec3::MAX, Vec3::MIN);
            // (of a team battle's ten only two are here)
            let leaving = f.leaving.iter().map(|l| &l.0);
            let helps = f.help.iter().map(|h| &h.player);
            for p in f.players.iter().filter(|p| !p.gone && f.seen(p)).chain(leaving).chain(helps) {
                let bones = p.seen(&data.fighters);
                let model = self.model(p.pick % 4 + 1, data.model(g.picks[p.pick]), None)?;
                model.express(&p.mood.now);
                model.act(&mut s, &bones, p.floor)?;
                let at = Vec3::new(p.pos.x, p.floor, p.pos.y);
                (low, high) = (low.min(at), high.max(at));
            }
            points = [low.into(), high.into()];
        } else if g.page == Page::Gallery {
            let f = &data.fighters[g.picks[0].id];
            let motion = data.fighters[g.picks[0].id].action(g.clip).0;
            let frame = (g.time % u32::from(f.length(motion))) as u16;
            s.eye = (stand + Vec3::new(g.zoom * g.yaw.sin(), 1.2, g.zoom * g.yaw.cos())).into();
            s.target = (stand + Vec3::Y * 0.85).into();
            points = [stand.into(); 2];
            let bones = f.bones(&f.skeleton, motion, frame, here, stand.y, Vec2::Y);
            let model = self.model(1, data.model(g.picks[0]), None)?;
            model.express(&REST);
            model.act(&mut s, &bones, stand.y)?;
        } else if let Page::Select(side) = g.page {
            // a portrait in each of the boxes (`ui::BOXES`): from so far that both look the same way
            const FAR: f32 = 6.;
            /// How much of the world the picture is high.
            const HIGH: f32 = 0.74;
            (s.eye, s.target) = ([0., 0., FAR], [0.; 3]);
            s.fov = 2. * (HIGH / 2. / FAR * (1.333 / aspect).max(1.)).atan();
            // (the third and the fourth take the boxes of the first two)
            for i in side & !1..=side {
                let file = data.model(g.picks[i]);
                // while the cursor runs over the faces nobody is loaded
                if (i == side && g.time <= crate::WAIT)
                    && self.slots[i % 4 + 1].as_ref().is_none_or(|m| m.file != *file)
                {
                    continue;
                }
                let f = &data.fighters[g.picks[i].id];
                let motion = f.action(0).0;
                let n = f.length(motion);
                let calm = CALM.iter().find(|c| c.0 == f.name).filter(|c| c.2 < n);
                let (from, n) = calm.map_or((0, n), |c| (c.1, c.2 - c.1));
                let frame = if calm.is_some() {
                    // (there and back)
                    let t = g.time as f32 * 1.3 / f32::from(n);
                    from + (f32::from(n) * (0.5 - 0.5 * t.cos())).round() as u16
                } else {
                    (g.time % u32::from(n)) as u16
                };
                let turn = if i % 2 == 0 { 0.5 } else { -0.5f32 };
                let stand = |t| f.bones(&f.skeleton, motion, t, Vec2::ZERO, 0., Vec2::new(turn.sin(), turn.cos()));
                let mut bones = stand(frame);
                // the camera stands still: where the head is on average is the middle of the box, a little high
                let head = (0..16).map(|k| stand(from + n * k / 16)[HEAD].1).sum::<Vec3>() / 16.;
                let middle = [-0.2975, 0.296][i % 2] * HIGH;
                let by = Vec3::new(middle, 45. / 480. * HIGH, 0.) - head - Vec3::Y * 0.07;
                bones.iter_mut().for_each(|b| b.1 += by);
                // (nobody reaches into the other's box: the edge is under the page between them)
                let between = if i % 2 == 0 { [f32::MIN, 0.] } else { [0., f32::MAX] };
                let model = self.model_soon(i % 4 + 1, file, None, None, 1)?;
                model.express(&REST);
                model.act_between(&mut s, &bones, by.y, between)?;
            }
        } else {
            let t = g.age as f32 * 0.003;
            // (the modes: over the beach to the sea)
            let calm = matches!(g.page, Page::Menu | Page::Options | Page::Party | Page::Theater);
            let yaw = if calm { 0.42 + 0.12 * t.sin() } else { t };
            s.eye = (stand + Vec3::new(4.5 * yaw.sin(), 1.5, 4.5 * yaw.cos())).into();
            s.target = (stand + Vec3::Y).into();
        }
        if matches!(g.page, Page::Battle | Page::Gallery) {
            let floors = g.game.iter().flat_map(|f| &f.players).filter(|p| !p.gone).map(|p| p.floor);
            let floor = floors.reduce(f32::min).unwrap_or(stand.y);
            s.shadow = Some(Shadow { toward, floor, alpha: 0.5, around: points });
        }
        if !matches!(g.page, Page::Select(_)) {
            // the arena before the fighters, what is seen through after them
            let fighters = std::mem::take(&mut s.meshes);
            let who: Vec<Vec3> = match &g.game {
                Some(f) => f.players.iter().filter(|p| !p.gone).map(|p| Vec3::new(p.pos.x, p.floor, p.pos.y)).collect(),
                None if g.page == Page::Gallery => vec![stand],
                None => vec![],
            };
            let mut seen = std::mem::take(&mut self.seen);
            seen.look(&s, aspect);
            let (things, pieces) = (&arena.things, arena.pieces.as_ref().filter(|_| g.game.is_some()));
            let arena = self.model_on(0, &arena.file, polish, Some(arena.floor.high))?;
            arena.broken = g.game.as_ref().map_or(0, |f| f.broken);
            let mut clear = arena.arena(&mut s, &who, &seen)?;
            match pieces {
                Some(file) => {
                    let blows = g.game.as_ref().map_or(&[][..], |f| &f.blows);
                    clear.extend(self.model(PIECES, file, None)?.pieces(&mut s, things, blows)?);
                }
                None => self.slots[PIECES] = None,
            }
            self.seen = seen;
            match &g.game {
                Some(f) if matches!(f.phase, Phase::Intro(..) | Phase::Ready(_)) => self.look_below(data, g)?,
                Some(_) => {}
                None => self.below.clear(),
            }
            s.meshes.extend(fighters);
            puffs(&mut s, g.game.as_ref().map_or(&[], |f| &f.puffs), &mut clear);
            s.meshes.extend(clear);
        }
        scene::show(Some(s.clone()));
        Ok(s)
    }
}

/// What is left out of a picture of an arena is nowhere in it, from all around the start.
#[cfg(test)]
pub(crate) fn left_out(app: &mut crate::Player) -> Result<()> {
    use glam::camera::rh::{proj::directx::perspective, view::look_at_mat4};
    const ASPECT: f32 = 1.6;
    app.session.go(Page::Battle);
    let mut left = 0;
    for i in 0..app.data.arenas.len() {
        app.session.arena = i;
        app.view.draw(&app.data, &app.session, ASPECT)?;
        let a = &app.data.arenas[i];
        let start = Vec3::new(a.floor.start[0], a.floor.high, a.floor.start[1]);
        let mirror = POLISHED.iter().any(|p| p.0 == a.id).then_some(start.y);
        let m = app.view.slots[0].as_mut().context("no arena")?;
        for k in 0..16u32 {
            let turn = k as f32 * 0.393;
            let mut s = Scene::new([0.; 3], [0.; 3], 0.62);
            let high = if k % 3 == 0 { 0.3 } else { 1.5 };
            (s.tick, s.mirror) = (k * 77, mirror);
            (s.eye, s.target) =
                ((start + Vec3::new(4.5 * turn.sin(), high, 4.5 * turn.cos())).into(), (start + Vec3::Y).into());
            let mut seen = Seen::default();
            seen.look(&s, ASPECT);
            seen.look(&s, ASPECT);
            let globals = m.around(s.tick, s.eye.into(), s.target.into());
            let sight = Sight::of(&s, false);
            let view = perspective(s.fov, ASPECT, 0.08, 30000.) * look_at_mat4(s.eye.into(), s.target.into(), Vec3::Y);
            let inside = |p: Vec3| {
                let c = view * p.extend(1.);
                c.w > 0.08 && c.x.abs() < c.w && c.y.abs() < c.w
            };
            for p in &mut m.parts {
                if p.shows(&globals, &m.faint, &seen) {
                    continue;
                }
                left += 1;
                p.pose(&m.data, &globals, &[], &m.faint, s.tick as f32 / 60., &sight)?;
                let ends =
                    if p.moves && !p.stays { p.groups.iter().map(|g| g.0).collect() } else { vec![p.vertices.len()] };
                let mut from = 0;
                for to in ends {
                    let own = &p.vertices[std::mem::replace(&mut from, to)..to];
                    let at = |v: &Vertex| Vec3::from(v.pos);
                    // (shrunk to a point it is not seen)
                    if own.iter().all(|v| at(v).distance(at(&own[0])) < 1e-3) {
                        continue;
                    }
                    for v in own.iter().filter(|v| v.color[3] > 0.) {
                        let over = mirror.map(|y| at(v).with_y(2. * y - v.pos[1]));
                        ensure!(
                            !inside(at(v)) && !over.is_some_and(inside),
                            "{}: part {} is seen from {k}",
                            a.id,
                            p.id
                        );
                    }
                }
            }
        }
    }
    ensure!(left > 1000, "only {left} left out");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Quat;

    #[test]
    fn shared_times_give_the_same_keys() {
        let channel = |times: &[f32]| model::Channel { node: 0, times: times.to_vec(), track: Track::T(vec![]) };
        let channels = [&[0., 0.5, 2.][..], &[0., 0.5, 2.], &[0., 1.], &[0., 0.5, 2.]].map(channel).into();
        let mut clip = model::Clip { duration: 2., channels };
        let times = [-1., 0., 0.3, 0.5, 1.7, 2., 9.];
        let all = |clip: &model::Clip| times.map(|t| keys(clip, t).map(|k| k.1).collect::<Vec<_>>());
        let was = all(&clip);
        share(&mut clip);
        assert_eq!(clip.channels.iter().filter(|c| c.times.is_empty()).count(), 2);
        assert_eq!(all(&clip), was);
    }

    #[test]
    fn a_road_hides_what_is_under_it() {
        let at = |x: f32, y: f32| Vertex { pos: [x, y, 0.], uv: [x, y], ..Vertex::default() };
        let (mut v, mut ix) = (vec![at(0., -2.), at(2., -2.), at(0., 2.), at(9., -1.)], vec![0, 1, 2, 0, 1, 3]);
        over(&mut v, &mut ix, 0.);
        let left: Vec<_> = ix.iter().map(|&i| (v[i as usize].pos[0], v[i as usize].pos[1], v[i as usize].uv)).collect();
        assert_eq!(left, [(1., 0., [1., 0.]), (0., 2., [0., 2.]), (0., 0., [0., 0.])]);
        // two corners over it: two triangles
        let (mut v, mut ix) = (vec![at(0., 1.), at(2., 1.), at(0., -1.)], vec![0, 1, 2]);
        over(&mut v, &mut ix, 0.);
        assert!(ix.len() == 6 && ix.iter().all(|&i| v[i as usize].pos[1] >= 0.));
    }

    #[test]
    fn a_palm_in_the_wind_stays() {
        let palm = model::Node { name: "palm".into(), parent: None, t: Vec3::X, r: Quat::IDENTITY, s: Vec3::ONE };
        assert!(sways(&palm, &Track::T(vec![Vec3::X, Vec3::new(1.2, 0., 0.)])));
        assert!(sways(&palm, &Track::R(vec![Quat::from_rotation_z(0.05)])));
        // a bird, and a wheel
        assert!(!sways(&palm, &Track::T(vec![Vec3::X, Vec3::new(1., 0., 3.)])));
        assert!(!sways(&palm, &Track::R(vec![Quat::from_rotation_z(1.5)])));
    }

    #[test]
    fn branches_hide_who_is_behind_them() {
        let leaf = [Vec3::new(-1., 0., 2.), Vec3::new(1., 0., 2.), Vec3::new(0., 3., 2.)];
        let t = Thing { at: Vec2::ZERO, radius: 0., seen: 1., leaves: vec![leaf] };
        let eye = Vec3::new(0., 1.5, 5.);
        assert!(t.hides(eye, Vec3::ZERO) && !t.hides(eye, Vec3::X * 4.) && !t.hides(eye, Vec3::Z * 3.));
        let look = |extras: serde_json::Value| serde_json::json!({"alphaMode": "BLEND", "extras": extras});
        let [tree, sky] = [6., 600.].map(|x| [Vec3::ZERO, Vec3::splat(x)]);
        assert!(leafy(&look(().into()), tree) && !leafy(&look(().into()), sky));
        assert!(!leafy(&look(serde_json::json!({"scroll": [0., 1.]})), tree));
    }
}
