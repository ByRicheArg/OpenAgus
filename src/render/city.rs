//! The place in 3D (`crate::city`) in the view: each tile's triangles with their picture as it
//! was taken, under the map's own things. Seen through by leaving pixels out, so that nothing
//! has to be drawn in order.

use std::collections::HashMap;

use glam::DVec3;
use wgpu::util::DeviceExt;

use super::{sampler_entry, texture_entry, DEPTH};
use crate::city::{City, Look};
use crate::gpu::Gpu;

/// Tiles taken in in a frame.
const A_FRAME: usize = 5;

struct Tile {
    at: DVec3,
    parts: Vec<(wgpu::Buffer, wgpu::Buffer, u32, usize)>,
    pictures: Vec<wgpu::BindGroup>,
}

pub struct CityView {
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    plain: wgpu::BindGroup,
    tiles: HashMap<usize, Tile>,
    places: Option<(wgpu::Buffer, usize)>,
    draws: Vec<usize>,
    /// The map's own ground is not drawn.
    pub bare: bool,
    /// The city whose tiles these are (another's are let go of).
    of: u64,
}

impl CityView {
    pub fn new(gpu: &Gpu, globals: &wgpu::BindGroupLayout) -> CityView {
        let device = &gpu.device;
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some("city"), entries: &[texture_entry(0, wgpu::TextureViewDimension::D2), sampler_entry(1)] });
        let code = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("city"), source: wgpu::ShaderSource::Wgsl(format!("{}\n{}", include_str!("common.wgsl"), include_str!("city.wgsl")).into()) });
        let pipes = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("city"), bind_group_layouts: &[Some(globals), Some(&layout)], immediate_size: 0 });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("city"),
            layout: Some(&pipes),
            vertex: wgpu::VertexState {
                module: &code,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[
                    wgpu::VertexBufferLayout { array_stride: 20, step_mode: wgpu::VertexStepMode::Vertex, attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x2] },
                    wgpu::VertexBufferLayout { array_stride: 16, step_mode: wgpu::VertexStepMode::Instance, attributes: &wgpu::vertex_attr_array![2 => Float32x4] },
                ],
            },
            primitive: wgpu::PrimitiveState { cull_mode: None, ..Default::default() },
            depth_stencil: Some(wgpu::DepthStencilState { format: DEPTH, depth_write_enabled: Some(true), depth_compare: Some(wgpu::CompareFunction::GreaterEqual), stencil: Default::default(), bias: Default::default() }),
            multisample: wgpu::MultisampleState { count: gpu.samples, ..Default::default() },
            fragment: Some(wgpu::FragmentState { module: &code, entry_point: Some("fs"), compilation_options: Default::default(), targets: &[Some(gpu.scene_format.into())] }),
            multiview_mask: None,
            cache: None,
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor { label: Some("city"), address_mode_u: wgpu::AddressMode::ClampToEdge, address_mode_v: wgpu::AddressMode::ClampToEdge, mag_filter: wgpu::FilterMode::Linear, min_filter: wgpu::FilterMode::Linear, mipmap_filter: wgpu::MipmapFilterMode::Linear, anisotropy_clamp: 4, ..Default::default() });
        let plain = bind(device, &layout, &sampler, &super::solid_texture(device, &gpu.queue, [150, 150, 148, 255], true));
        CityView { pipeline, layout, sampler, plain, tiles: HashMap::new(), places: None, draws: Vec::new(), bare: false, of: 0 }
    }

    /// What has come since the last frame taken in, what went let go of, and where each stands.
    pub fn sync(&mut self, gpu: &Gpu, city: Option<(&mut City, &Look)>, origin: DVec3) {
        let Some((city, look)) = city else {
            if !self.tiles.is_empty() { self.tiles.clear() }
            (self.bare, self.of) = (false, 0);
            self.draws.clear();
            return;
        };
        if self.of != city.id {
            self.tiles.clear();
            self.of = city.id;
            city.forget();
        }
        for i in city.gone.drain(..) { self.tiles.remove(&i); }
        let n = city.fresh.len().min(A_FRAME);
        for (i, m) in city.fresh.drain(..n) {
            let device = &gpu.device;
            let pictures = m.images.iter().map(|p| bind(device, &self.layout, &self.sampler, &super::imagery::texture(gpu, p))).collect();
            let buffer = |b: &[u8], usage| device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("city"), contents: b, usage });
            let parts = m.parts.iter().filter(|p| !p.1.is_empty()).map(|(v, t, p)| (buffer(bytemuck::cast_slice(v), wgpu::BufferUsages::VERTEX), buffer(bytemuck::cast_slice(t), wgpu::BufferUsages::INDEX), t.len() as u32, p.unwrap_or(usize::MAX))).collect();
            self.tiles.insert(i, Tile { at: m.at, parts, pictures });
            city.taken.push(i);
        }
        // (one not taken in yet: as a whole it was chosen, a frame or two late it comes)
        self.draws = city.draws.iter().copied().filter(|i| self.tiles.contains_key(i)).collect();
        self.bare = look.bare && !self.draws.is_empty();
        let up = DVec3::Z * city.raise(look);
        let at: Vec<[f32; 4]> = self.draws.iter().map(|i| (self.tiles[i].at + up - origin).as_vec3().extend(look.solid.clamp(0.05, 1.0)).to_array()).collect();
        if at.is_empty() { return }
        if self.places.as_ref().is_none_or(|p| p.1 < at.len()) {
            let n = at.len().next_power_of_two().max(64);
            self.places = Some((gpu.device.create_buffer(&wgpu::BufferDescriptor { label: Some("city places"), size: n as u64 * 16, usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false }), n));
        }
        gpu.queue.write_buffer(&self.places.as_ref().unwrap().0, 0, bytemuck::cast_slice(&at));
    }

    pub(super) fn draw(&self, pass: &mut wgpu::RenderPass) -> u32 {
        let Some((places, _)) = self.places.as_ref().filter(|_| !self.draws.is_empty()) else { return 0 };
        pass.set_pipeline(&self.pipeline);
        pass.set_vertex_buffer(1, places.slice(..));
        let mut calls = 0;
        for (k, i) in self.draws.iter().enumerate() {
            let t = &self.tiles[i];
            for (v, x, n, p) in &t.parts {
                pass.set_bind_group(1, t.pictures.get(*p).unwrap_or(&self.plain), &[]);
                pass.set_vertex_buffer(0, v.slice(..));
                pass.set_index_buffer(x.slice(..), wgpu::IndexFormat::Uint32);
                pass.draw_indexed(0..*n, 0, k as u32..k as u32 + 1);
                calls += 1;
            }
        }
        calls
    }
}

fn bind(device: &wgpu::Device, layout: &wgpu::BindGroupLayout, sampler: &wgpu::Sampler, view: &wgpu::TextureView) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("city"), layout, entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(view) }, wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(sampler) }] })
}
