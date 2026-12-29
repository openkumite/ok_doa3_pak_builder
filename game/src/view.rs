//! One arena and up to two fighters, resident only while used. Fighters are skinned here, four bones a vertex, on the
//! bones the fight has.
use crate::{Catalog, Page, Session, data::Bones, glb::Info, read};
use anyhow::{Context, Result, anyhow, ensure};
use glam::{Mat4, Vec2, Vec3};
use kumite_assets::console::formats::gltf_model::{self as model, ModelData, Track};
use kumite_sdk::{
    self as sdk,
    scene::{self, Filter, Light, Scene, Shadow, Surface, Vertex},
};
use ok_doa3_converter::character::{BONE_NAMES, NBONES};

const PER_SLOT: u32 = 4096;
/// The soft spot that hits are drawn with.
/// The clip with what is there for some of the time only.
const GOING: &str = "coming and going";
const GLOW: u32 = 3 * PER_SLOT;

pub fn pictures(data: &Catalog) -> Result<()> {
    for (id, name) in crate::ui::PICTURES {
        let file =
            &data.pictures.iter().find(|p| p.name == name).with_context(|| format!("Missing picture {name}"))?.file;
        let img = image::load_from_memory_with_format(&read(file)?, image::ImageFormat::Png)?.into_rgba8();
        ensure!(sdk::texture(id, [img.width(), img.height()], true, &img), "Cannot load {file}");
    }
    let spot = (0..32 * 32).flat_map(|i| {
        let at = Vec2::new((i % 32) as f32, (i / 32) as f32) / 15.5 - 1.;
        [((1. - at.length()).max(0.).powf(1.6) * 255.) as u8; 4]
    });
    ensure!(scene::material(GLOW, [32, 32], Filter::Smooth, &spot.collect::<Vec<_>>()), "Cannot load the glow");
    Ok(())
}

struct Part {
    id: u32,
    texture: u32,
    surface: Surface,
    /// A mesh that moves has one source vertex for each it sends; one that stays has none.
    source: Vec<usize>,
    vertices: Vec<Vertex>,
    /// Until it is sent.
    indices: Vec<u32>,
    skin: Option<usize>,
    /// Whose vertices these are: up to which one, the node's, and back from where the loader put a mesh without a
    /// skeleton. (what looks the same is one mesh: the octagon's crowd is 4000 pictures)
    groups: Vec<(usize, usize, Mat4)>,
    /// How far its picture moves in a second.
    scroll: Vec2,
    moves: bool,
}

impl Part {
    fn pose(&mut self, m: &ModelData, globals: &[Mat4], palettes: &[Vec<Mat4>], seconds: f32) -> Result<()> {
        let mut groups = self.groups.iter();
        let (mut end, mut matrix) = (0, Mat4::IDENTITY);
        let bones = self.skin.map(|k| &palettes[k]);
        let shift = (self.scroll * seconds).fract();
        for (n, (out, &i)) in self.vertices.iter_mut().zip(&self.source).enumerate() {
            if n == end {
                let &(to, node, local) = groups.next().context("vertex of no node")?;
                (end, matrix) = (to, globals[node] * local);
            }
            let v = &m.vertices[i];
            if self.scroll != Vec2::ZERO {
                out.uv = (Vec2::from(v.uv) + shift).into();
            }
            if !self.moves {
                continue;
            }
            let (mut at, mut normal) = (Vec3::ZERO, Vec3::ZERO);
            if let Some(bones) = bones {
                for (j, w) in v.joints.into_iter().zip(v.weights).filter(|x| x.1 > 0.) {
                    let bone = bones.get(j as usize).context("joint outside the skeleton")?;
                    at += bone.transform_point3(v.pos.into()) * w;
                    normal += bone.transform_vector3(v.normal.into()) * w;
                }
            } else {
                at = matrix.transform_point3(v.pos.into());
                normal = matrix.transform_vector3(v.normal.into());
            }
            out.pos = at.into();
            out.normal = normal.normalize_or_zero().extend(0.).into();
        }
        Ok(())
    }
}

struct Model {
    file: String,
    data: ModelData,
    parts: Vec<Part>,
    materials: Vec<u32>,
    skins: Vec<Vec<(usize, Mat4)>>,
    /// The nodes of the 17 bones, and of all nodes the parents before their children.
    bones: Vec<usize>,
    order: Vec<usize>,
}
impl Drop for Model {
    fn drop(&mut self) {
        for part in &self.parts {
            scene::mesh(part.id, 0, Surface::Scenery, false, &[], &[]);
        }
        for &id in &self.materials {
            scene::material(id, [0, 0], Filter::Smooth, &[]);
        }
    }
}

impl Model {
    fn load(file: &str, slot: usize) -> Result<Self> {
        let bytes = read(file)?;
        let info = Info::read(&bytes)?;
        let data = ModelData::from_glb(&bytes).map_err(|e| anyhow!("{file}: {e}"))?;
        let actor = slot != 0;
        let limit = PER_SLOT as usize - 1;
        ensure!(
            !data.prims.is_empty() && data.images.len() < limit,
            "Invalid model {file}: {} pictures",
            data.images.len()
        );
        let base = slot as u32 * PER_SLOT;
        let skins = info.skins(&bytes)?;
        drop(bytes);
        let mut this =
            Self { file: file.into(), data, parts: vec![], materials: vec![], skins, bones: vec![], order: vec![] };
        let m = &mut this.data;
        for (i, im) in m.images.drain(..).enumerate() {
            let id = base + 1 + i as u32;
            ensure!(
                scene::material(id, [im.width, im.height], Filter::Smooth, &im.rgba),
                "Cannot load a picture of {file}"
            );
            this.materials.push(id);
        }
        // for surfaces without a picture
        ensure!(scene::material(base, [1, 1], Filter::Sharp, &[255; 4]), "Cannot load {file}");
        this.materials.push(base);
        if actor {
            for name in BONE_NAMES {
                let at = m.nodes.iter().position(|n| n.name == name);
                this.bones.push(at.with_context(|| format!("{file} has no {name}"))?);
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
        for ch in m.clips.get("moving").iter().flat_map(|c| &c.channels) {
            animated[ch.node] = true;
        }
        let mut size = vec![0; m.nodes.len()];
        for p in &m.prims {
            size[p.node as usize] += p.count / 3;
        }
        // shortcut: what the game makes and throws away all the time (spray, sparks, falling leaves) and pictures that
        // turn to the eye are left out: draw them when the engine can draw many copies of a mesh
        let mut left = vec![false; m.nodes.len()];
        if let Some(clip) = m.clips.get_mut(GOING) {
            for ch in &clip.channels {
                left[ch.node] = true;
            }
            // (but large things that are there nearly always: DOATEC's floor)
            for ch in &clip.channels {
                if let Track::S(v) = &ch.track {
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
            clip.channels.retain(|ch| !left[ch.node]);
            for ch in &clip.channels {
                animated[ch.node] = true;
            }
        }
        let (mut before, mut k) = (usize::MAX, 0);
        for p in &m.prims {
            let node = p.node as usize;
            k = if node == before { k + 1 } else { 0 };
            before = node;
            if left[node] || !info.shown(node) {
                continue;
            }
            let (material, skin) = info.part(node, k)?;
            let look = info.materials.get(material).context("missing material")?;
            let clear = look["alphaMode"] == "BLEND";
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
            let factor =
                [0, 1, 2, 3].map(|c| look["pbrMetallicRoughness"]["baseColorFactor"][c].as_f64().unwrap_or(1.) as f32);
            let vertices: Vec<_> = m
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
                        Surface::Actor => [0.06, 16., 0., 1.],
                        Surface::Scenery => [0.; 4],
                        _ => [1.; 4],
                    };
                    Vertex { pos: v.pos, normal: Vec3::from(v.normal).extend(0.).into(), uv: v.uv, color, material }
                })
                .collect();
            let indices: Vec<_> = ix.iter().map(|i| i - lo as u32).collect();
            let texture = p.texture.map_or(base, |t| base + 1 + t as u32);
            let changes = moves || scroll != Vec2::ZERO;
            let source = if changes { (lo..=hi).collect() } else { vec![] };
            let local =
                if skin.is_none() && rest[node].determinant() != 0. { rest[node].inverse() } else { Mat4::IDENTITY };
            let like = |q: &Part| {
                (q.texture, q.surface, q.moves, q.scroll) == (texture, surface, moves, scroll)
                    && q.vertices.len() + vertices.len() < 60_000
            };
            // (what is seen through keeps its order)
            let with = match (actor, surface) {
                (true, _) => None,
                (_, Surface::Scenery) => this.parts.iter().rposition(like),
                _ => this.parts.len().checked_sub(1).filter(|&n| like(&this.parts[n])),
            };
            if let Some(n) = with {
                let q = &mut this.parts[n];
                let first = q.vertices.len() as u32;
                q.indices.extend(indices.iter().map(|i| i + first));
                q.vertices.extend(vertices);
                q.source.extend(source);
                q.groups.push((q.vertices.len(), node, local));
                continue;
            }
            ensure!(this.parts.len() < limit, "{file} has too many parts");
            let id = base + this.parts.len() as u32;
            let groups = vec![(vertices.len(), node, local)];
            this.parts.push(Part { id, texture, surface, source, vertices, indices, skin, groups, scroll, moves });
        }
        for q in &mut this.parts {
            let changes = !q.source.is_empty();
            let sent = scene::mesh(q.id, q.texture, q.surface, changes, &q.vertices, &q.indices);
            ensure!(sent, "Rejected mesh in {file}");
            q.indices = vec![];
        }
        let m = &mut this.data;
        // what is seen through is drawn after what is not
        this.parts.sort_by_key(|p| matches!(p.surface, Surface::Translucent | Surface::Additive));
        m.indices.clear();
        m.prims.clear();
        Ok(this)
    }

    fn move_parts(&mut self, globals: &[Mat4], s: &mut Scene) -> Result<()> {
        let palettes: Vec<Vec<Mat4>> =
            self.skins.iter().map(|k| k.iter().map(|&(j, inverse)| globals[j] * inverse).collect()).collect();
        let seconds = s.tick as f32 / 60.;
        for p in &mut self.parts {
            p.pose(&self.data, globals, &palettes, seconds)?;
            ensure!(p.source.is_empty() || scene::mesh_move(p.id, &p.vertices), "Cannot move a mesh of {}", self.file);
            s.meshes.push(p.id);
        }
        Ok(())
    }

    /// shortcut: hair and loose clothes keep still on their bones; the gallery's page has how the game swings them.
    fn act(&mut self, s: &mut Scene, bones: &Bones) -> Result<()> {
        let mut globals = vec![Mat4::IDENTITY; self.data.nodes.len()];
        for &i in &self.order {
            let n = &self.data.nodes[i];
            let own = Mat4::from_scale_rotation_translation(n.s, n.r, n.t);
            globals[i] = match self.bones.iter().position(|&b| b == i) {
                Some(k) => Mat4::from_rotation_translation(bones[k].0, bones[k].1),
                None => n.parent.map_or(own, |p| globals[p] * own),
            };
        }
        self.move_parts(&globals, s)
    }

    fn arena(&mut self, s: &mut Scene) -> Result<()> {
        let mut nodes = self.data.nodes.clone();
        for name in ["moving", GOING] {
            let Some(clip) = self.data.clips.get(name) else { continue };
            let t = s.tick as f32 / 60. % clip.duration.max(1. / 60.);
            for ch in &clip.channels {
                let (a, b, f) = model::sample_index(&ch.times, t);
                let f = if name == GOING { 0. } else { f };
                let n = &mut nodes[ch.node];
                match &ch.track {
                    Track::T(v) => n.t = v[a].lerp(v[b], f),
                    Track::R(v) => n.r = v[a].slerp(v[b], f),
                    Track::S(v) => n.s = v[a].lerp(v[b], f),
                }
            }
        }
        self.move_parts(&model::rest_globals(&nodes), s)
    }
}

/// A spot of light that looks at the eye.
fn spot(s: &mut Scene, at: Vec3, size: f32, [r, g, b]: [f32; 3]) {
    let ahead = (Vec3::from(s.target) - Vec3::from(s.eye)).normalize_or(Vec3::Z);
    let side = ahead.cross(Vec3::Y).normalize_or(Vec3::X);
    let up = side.cross(ahead);
    let corners = [(-1., -1.), (1., -1.), (1., 1.), (-1., -1.), (1., 1.), (-1., 1.)].map(|(x, y)| Vertex {
        pos: (at + (side * x + up * y) * size).into(),
        uv: [(x + 1.) / 2., (y + 1.) / 2.],
        color: [r, g, b, 1.],
        material: [1.; 4],
        normal: [0.; 4],
    });
    s.sparks = Some((GLOW, bytemuck::cast_slice(&corners).to_vec()));
}

#[derive(Default)]
pub struct View {
    slots: [Option<Model>; 3],
}
impl View {
    fn model(&mut self, slot: usize, file: &str) -> Result<&mut Model> {
        let entry = &mut self.slots[slot];
        if entry.as_ref().is_none_or(|m| m.file != file) {
            *entry = None;
            *entry = Some(Model::load(file, slot)?);
        }
        entry.as_mut().context("Missing model")
    }
    pub fn draw(&mut self, data: &Catalog, g: &Session, aspect: f32) -> Result<Scene> {
        const { assert!(BONE_NAMES.len() == NBONES) };
        let mut s = Scene::new([0., 1.45, 4.], [0., 1., 0.], 0.62);
        s.clip = [0.08, 30000.];
        s.background = Some([14, 16, 26]);
        s.ambient = [0.62, 0.61, 0.64];
        let dir = [0.36, 0.84, 0.4];
        s.lights[0] = Light { toward: dir, color: [0.56, 0.52, 0.47] };
        s.lights[1] = Light { toward: [-0.4, 0.44, -0.8], color: [0.22, 0.27, 0.36] };
        s.tick = g.game.as_ref().map_or(g.time, |f| f.ticks);
        if !matches!(g.page, Page::Select(_)) {
            self.model(0, &data.arenas[g.arena].file)?.arena(&mut s)?;
        }
        let mut points = [[0.; 3]; 2];
        // the menus look from where a fight starts
        let start = &data.arenas[g.arena].floor;
        let here = Vec2::from(start.start);
        let stand = Vec3::new(here.x, start.high, here.y);
        if let Some(f) = &g.game {
            let [a, b] = [&f.players[0], &f.players[1]];
            let mid = (a.pos + b.pos) * 0.5;
            let d = ((a.pos.distance(b.pos) + 1.9) / (aspect * 0.62)).max(3.5);
            let mut eye = mid + f.line.perp() * d;
            // (this side of the walls)
            if let Some(g) = &f.ground {
                eye = mid.lerp(eye, (g.free(mid, eye) - 0.3 / d).max(2. / d));
            }
            let floor = (a.floor + b.floor) * 0.5;
            let high = floor + (a.height + b.height) * 0.28;
            s.eye = [eye.x, 1.15 + 0.1 * (d - 3.5) + high, eye.y];
            s.target = [mid.x, 0.95 + high, mid.y];
            for (i, p) in f.players.iter().enumerate() {
                let bones = p.seen(&data.fighters);
                self.model(i + 1, data.model(g.picks[i]))?.act(&mut s, &bones)?;
                points[i] = [p.pos.x, p.floor, p.pos.y];
            }
            if let Some(h) = f.impact {
                let color = if h.blocked { [0.3, 0.6, 1.] } else { [1.4, 0.7, 0.2] };
                let left = 1. - f32::from(h.age) / 15.;
                spot(&mut s, h.at, 0.2 + 0.4 * (1. - left), color.map(|c| c * left));
                s.flash = Some((h.at.into(), color.map(|c| c * left)));
            }
        } else if g.page == Page::Gallery {
            let f = &data.fighters[g.picks[0].id];
            let motion = data.fighters[g.picks[0].id].action(g.clip).0;
            let frame = (g.time % u32::from(f.length(motion))) as u16;
            s.eye = (stand + Vec3::new(g.zoom * g.yaw.sin(), 1.2, g.zoom * g.yaw.cos())).into();
            s.target = (stand + Vec3::Y * 0.85).into();
            points = [stand.into(); 2];
            let bones = f.bones(&f.skeleton, motion, frame, here, stand.y, Vec2::Y);
            self.model(1, data.model(g.picks[0]))?.act(&mut s, &bones)?;
        } else if let Page::Select(side) = g.page {
            // left of the middle, for the fighter to stand at the right
            (s.eye, s.target) = ([-0.85, 1.05, 3.6], [-0.85, 0.85, 0.]);
            // while the cursor runs over the faces nobody is loaded
            let file = data.model(g.picks[side]);
            if g.time > 12 || self.slots[1].as_ref().is_some_and(|m| m.file == *file) {
                let f = &data.fighters[g.picks[side].id];
                let motion = f.action(0).0;
                let frame = (g.time % u32::from(f.length(motion))) as u16;
                let bones = f.bones(&f.skeleton, motion, frame, Vec2::ZERO, 0., Vec2::new(-0.4, 0.92));
                self.model(1, file)?.act(&mut s, &bones)?;
            }
        } else {
            let yaw = g.time as f32 * 0.003;
            s.eye = (stand + Vec3::new(4.5 * yaw.sin(), 1.5, 4.5 * yaw.cos())).into();
            s.target = (stand + Vec3::Y).into();
        }
        if matches!(g.page, Page::Battle | Page::Gallery) {
            let floor = g.game.as_ref().map_or(stand.y, |f| f.players[0].floor.min(f.players[1].floor));
            s.shadow = Some(Shadow { toward: dir, floor, alpha: 0.5, around: points });
        }
        scene::show(Some(s.clone()));
        Ok(s)
    }
}
