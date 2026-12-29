//! The shadows of the view (`Style::shadows`): a depth map of what is opaque, seen from the sun.
//! It does not depend on the camera: it is drawn again only when what casts, its meshes or the
//! section change (docs/render/look.md#shadows).

use std::hash::{Hash, Hasher};

use bytemuck::{Pod, Zeroable};
use glam::{DMat3, DMat4, DVec3, DVec4};

use crate::{Dynamic, Frame, GpuMesh, Quality, Section};

/// Towards the sun, in world coordinates: in front of the model, on its right, above.
pub(crate) const SUN: DVec3 = DVec3::new(0.30, -0.62, 0.95);

/// The map's side (texels) at each quality: 17 MB, and 4 for a modest GPU.
fn side(quality: Quality) -> u32 {
    match quality {
        Quality::Full => 2048,
        Quality::Light => 1024,
    }
}

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;

/// A caster in a map: its mesh to the map's clip space, the section in its coordinates.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Caster {
    model: [[f32; 4]; 4],
    cut: [f32; 4],
}

/// Where the map lies, in world coordinates.
#[derive(Clone, Copy)]
struct Fit {
    /// World to the sun map's clip space, and one of its texels (model units).
    sun: DMat4,
    texel: f64,
}

/// The shader's share of the globals (`Globals` in shader.wgsl), all in camera coordinates.
#[repr(C)]
#[derive(Clone, Copy, Default, Pod, Zeroable)]
pub(crate) struct ShadowGlobals {
    /// Camera to the sun map's clip space.
    map: [[f32; 4]; 4],
    /// Towards the sun.
    sun: [f32; 4],
    /// x: shadows on; y: how far off its face a point is looked up (model units).
    params: [f32; 4],
}

pub(crate) struct Shadows {
    plain: wgpu::RenderPipeline,
    cut: wgpu::RenderPipeline,
    casters: Dynamic,
    sun: wgpu::TextureView,
    /// The map's side once made (texels).
    side: u32,
    pub(crate) sampler: wgpu::Sampler,
    /// Made at its size (a texel until shadows are first asked for).
    made: bool,
    /// What the map shows.
    drawn: Option<u64>,
    fit: Option<Fit>,
}

fn map(device: &wgpu::Device, label: &str, side: u32) -> wgpu::TextureView {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d { width: side, height: side, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    });
    texture.create_view(&Default::default())
}

impl Shadows {
    pub(crate) fn new(device: &wgpu::Device, quality: Quality) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("shadow casters"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shadow.wgsl").into()),
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("shadow casters"),
            bind_group_layouts: &[],
            immediate_size: 0,
        });
        let attrs = wgpu::vertex_attr_array![4 => Float32x4, 5 => Float32x4, 6 => Float32x4, 7 => Float32x4, 8 => Float32x4];
        let instances = wgpu::VertexBufferLayout {
            array_stride: size_of::<Caster>() as u64,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &attrs,
        };
        let pipeline = |label, cut: bool| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs_caster"),
                    compilation_options: Default::default(),
                    buffers: &[Some(crate::face_layout()), Some(instances.clone())],
                },
                primitive: Default::default(),
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: FORMAT,
                    depth_write_enabled: Some(true),
                    depth_compare: Some(wgpu::CompareFunction::Less),
                    stencil: Default::default(),
                    bias: wgpu::DepthBiasState { constant: 2, slope_scale: 1.5, clamp: 0.0 },
                }),
                multisample: Default::default(),
                fragment: cut.then(|| wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some("fs_caster"),
                    compilation_options: Default::default(),
                    targets: &[],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        Shadows {
            plain: pipeline("shadow casters", false),
            cut: pipeline("shadow casters (section)", true),
            casters: Dynamic::new("shadow casters", wgpu::BufferUsages::VERTEX),
            sun: map(device, "sun map", 1),
            side: side(quality),
            sampler: device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("sun map"),
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                compare: Some(wgpu::CompareFunction::LessEqual),
                ..Default::default()
            }),
            made: false,
            drawn: None,
            fit: None,
        }
    }

    pub(crate) fn map(&self) -> &wgpu::TextureView {
        &self.sun
    }

    /// The GPU memory the map and its casters take.
    pub(crate) fn bytes(&self) -> u64 {
        let texels = if self.made { u64::from(self.side).pow(2) } else { 1 };
        texels * 4 + self.casters.buffer.as_ref().map_or(0, wgpu::Buffer::size)
    }

    /// Makes the map at its size, the first time: true when it changed (to bind again).
    pub(crate) fn make(&mut self, device: &wgpu::Device) -> bool {
        if self.made {
            return false;
        }
        self.sun = map(device, "sun map", self.side);
        self.made = true;
        true
    }

    /// Draws the map of what `frame` shows, unless it already does.
    pub(crate) fn draw(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        frame: &Frame<'_>,
        meshes: &std::collections::HashMap<u64, GpuMesh>,
        generation: u64,
    ) {
        let print = print(frame, generation);
        if self.drawn == Some(print) {
            return;
        }
        self.drawn = Some(print);
        // World to the sun's axes: right, up, towards the sun.
        let towards = SUN.normalize();
        let right = DVec3::Z.cross(towards).normalize();
        let to_sun = DMat4::from_mat3(DMat3::from_cols(right, towards.cross(right), towards).transpose());
        // Every caster's mesh and place; the box of them all as seen from the sun.
        let mut placed = Vec::new();
        let mut seen = (DVec3::INFINITY, DVec3::NEG_INFINITY);
        for b in frame.batches.iter().filter(|b| b.opaque()) {
            let Some(m) = meshes.get(&b.key) else { continue };
            let Some((lo, hi)) = m.bounds else { continue };
            let start = placed.len() as u32;
            for p in &b.placements {
                let t = p.transform * DMat4::from_translation(m.origin);
                for c in skraft_kernel::box_corners(lo.as_dvec3(), hi.as_dvec3()) {
                    let s = to_sun.transform_point3(t.transform_point3(c));
                    seen = (seen.0.min(s), seen.1.max(s));
                }
                placed.push((m, start, t));
            }
        }
        self.fit = None;
        if placed.is_empty() {
            return;
        }
        let across = (seen.1 - seen.0).truncate().max_element().max(1e-3);
        // A few texels around, for what the filter reads past the edge.
        let half = across * 0.5 * (1.0 + 16.0 / f64::from(self.side));
        let mid = (seen.0 + seen.1) * 0.5;
        let deep = (seen.1.z - seen.0.z).max(1e-3) * 0.01;
        // Depth 0 nearest the sun, 1 farthest.
        let (near, far) = (seen.1.z + deep, seen.0.z - deep);
        let sun = DMat4::from_scale(DVec3::new(1.0 / half, 1.0 / half, 1.0 / (far - near)))
            * DMat4::from_translation(-DVec3::new(mid.x, mid.y, near))
            * to_sun;
        self.fit = Some(Fit { sun, texel: half * 2.0 / f64::from(self.side) });

        let section = frame.style.section.filter(|s| s.normal.length_squared() > 0.0);
        let plane = section.map(|Section { origin, normal }| {
            let n = normal.normalize();
            DVec4::new(n.x, n.y, n.z, -n.dot(origin))
        });
        let raw: Vec<Caster> = placed
            .iter()
            .map(|(_, _, t)| Caster {
                model: (sun * *t).as_mat4().to_cols_array_2d(),
                cut: plane.map_or([0.0; 4], |p| (t.transpose() * p).as_vec4().to_array()),
            })
            .collect();
        self.casters.write(device, queue, bytemuck::cast_slice(&raw));
        let Some(casters) = &self.casters.buffer else { return };
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("shadow map"),
            color_attachments: &[],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &self.sun,
                depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Store }),
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_pipeline(if plane.is_some() { &self.cut } else { &self.plain });
        pass.set_vertex_buffer(1, casters.slice(..));
        // One draw per batch: its placements follow one another.
        for run in placed.chunk_by(|a, b| a.1 == b.1) {
            let (m, start, _) = &run[0];
            if let (Some(v), Some(i)) = (&m.vertices, &m.indices) {
                pass.set_vertex_buffer(0, v.slice(..));
                pass.set_index_buffer(i.slice(..), wgpu::IndexFormat::Uint32);
                pass.draw_indexed(0..m.index_count, 0, *start..*start + run.len() as u32);
            }
        }
    }

    /// The globals of a frame seen through `view`; shadows off when `on` is false.
    pub(crate) fn globals(&self, view: &DMat4, on: bool) -> ShadowGlobals {
        let vector = |v: DVec3, w: f64| {
            let v = view.transform_vector3(v);
            [v.x as f32, v.y as f32, v.z as f32, w as f32]
        };
        let sun = vector(SUN.normalize(), 0.0);
        let Some(fit) = self.fit.filter(|_| on) else {
            // Nothing casts: lit as with shadows, none.
            return ShadowGlobals { sun, params: [if on { 1.0 } else { 0.0 }, 0.0, 0.0, 0.0], ..Default::default() };
        };
        let back = view.inverse();
        ShadowGlobals { map: (fit.sun * back).as_mat4().to_cols_array_2d(), sun, params: [1.0, (fit.texel * 1.5) as f32, 1.0, 0.0] }
    }
}

/// What the map depends on: the casters, their meshes (`generation`), the section.
fn print(frame: &Frame<'_>, generation: u64) -> u64 {
    let mut h = std::hash::DefaultHasher::new();
    generation.hash(&mut h);
    let floats = |h: &mut std::hash::DefaultHasher, vs: &[f64]| vs.iter().for_each(|v| v.to_bits().hash(h));
    if let Some(s) = frame.style.section {
        floats(&mut h, &s.origin.to_array());
        floats(&mut h, &s.normal.to_array());
    }
    for b in frame.batches.iter().filter(|b| b.opaque()) {
        (b.key, b.placements.len()).hash(&mut h);
        b.placements.iter().for_each(|p| floats(&mut h, &p.transform.to_cols_array()));
    }
    h.finish()
}
