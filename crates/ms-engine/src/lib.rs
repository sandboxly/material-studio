//! GPU evaluation of material graphs with wgpu compute shaders.
//!
//! Results are cached by content hash: a node's hash covers its type, parameters, the
//! resolution and the hashes of its inputs, so changing a parameter re-runs only the nodes
//! downstream of it, and undo reuses textures that are still cached.
use ms_graph::{def, Channel, Graph, NodeId, PortKind};
use std::collections::hash_map::DefaultHasher;
use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};
use wgpu::util::DeviceExt;

pub const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
const PARAM_FLOATS: usize = 128;

#[derive(Debug, thiserror::Error)]
pub enum EngineError {
    #[error("no compatible GPU adapter was found: {0}")]
    NoAdapter(String),
    #[error("could not create the GPU device: {0}")]
    Device(String),
    #[error("invalid graph: {0}")]
    Graph(#[from] ms_graph::GraphError),
    #[error("node {0:?} has no result; evaluate the graph first")]
    NotEvaluated(NodeId),
    #[error("GPU readback failed: {0}")]
    Readback(String),
    #[error("image input (node {0}) could not read {1}: {2}")]
    Image(u64, String, String),
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Uniforms {
    size: [f32; 2],
    pass_index: f32,
    _pad: f32,
    p: [f32; PARAM_FLOATS],
}

macro_rules! shaders {
    ($($k:literal),* $(,)?) => { &[$(($k, include_str!(concat!("shaders/", $k, ".wgsl")))),*] };
}
/// Node kinds plus the engine-internal `to_gray` and `downsample`. `output` has no shader:
/// it just forwards its input.
static SHADERS: &[(&str, &str)] = shaders!(
    "uniform_color", "uniform_gray", "perlin", "voronoi", "checker", "bricks", "gradient", "shape",
    "invert", "bands", "levels", "blend", "blur", "warp", "transform", "gradient_map", "hsl",
    "normal_from_height", "ao_from_height", "wood_grain", "shingles", "curvature", "directional_blur",
    "scatter", "cracks", "stones", "combine", "to_gray", "downsample", "image", "uv_remap", "flake_scars",
);

/// An 8-bit RGBA image read back from the GPU. Values are written unchanged: base color is
/// authored in sRGB and data maps are linear, which is what Godot expects from each.
#[derive(Clone, Debug, PartialEq)]
pub struct Image8 {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// Linear float pixels, for tests and high-precision export.
pub struct ImageF32 {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<[f32; 4]>,
}

impl ImageF32 {
    pub fn at(&self, x: u32, y: u32) -> [f32; 4] {
        self.rgba[(y * self.width + x) as usize]
    }
    pub fn to_image8(&self) -> Image8 {
        let mut rgba = Vec::with_capacity(self.rgba.len() * 4);
        for p in &self.rgba {
            for v in p {
                rgba.push((v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8);
            }
        }
        Image8 { width: self.width, height: self.height, rgba }
    }
}

#[derive(Default, Clone, Copy, Debug, PartialEq)]
pub struct EvalStats {
    pub executed: usize,
    pub reused: usize,
}

pub struct Engine {
    device: wgpu::Device,
    queue: wgpu::Queue,
    layout: wgpu::BindGroupLayout,
    pipelines: HashMap<&'static str, wgpu::ComputePipeline>,
    cache: HashMap<u64, wgpu::Texture>,
    /// Texture hash of each node from the last evaluation.
    node_hash: HashMap<NodeId, u64>,
    defaults: HashMap<u32, wgpu::Texture>,
    /// Image inputs' files as uploaded, by (path, modified, length): a file rewritten on disk
    /// is read again, an unchanged one is not. Dropped when no node reads it any more.
    files: HashMap<FileKey, wgpu::Texture>,
    adapter_name: String,
}

/// What identifies one version of a file on disk.
type FileKey = (std::path::PathBuf, Option<std::time::SystemTime>, u64);

fn file_key(path: &std::path::Path) -> std::io::Result<FileKey> {
    let m = std::fs::metadata(path)?;
    Ok((path.to_path_buf(), m.modified().ok(), m.len()))
}

/// Decodes a PNG to linear float RGBA as stored (no colour-space change): 8- and 16-bit,
/// gray, gray-alpha, RGB, RGBA and palette.
fn decode_png(path: &std::path::Path) -> Result<(u32, u32, Vec<[f32; 4]>), String> {
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut dec = png::Decoder::new(std::io::BufReader::new(file));
    dec.set_transformations(png::Transformations::EXPAND);
    let mut reader = dec.read_info().map_err(|e| e.to_string())?;
    let mut buf = vec![0; reader.output_buffer_size().ok_or("the image is too large")?];
    let info = reader.next_frame(&mut buf).map_err(|e| e.to_string())?;
    let (w, h) = (info.width, info.height);
    let channels = info.color_type.samples();
    let wide = info.bit_depth == png::BitDepth::Sixteen;
    let sample = |i: usize| -> f32 {
        if wide {
            u16::from_be_bytes([buf[2 * i], buf[2 * i + 1]]) as f32 / 65535.0
        } else {
            buf[i] as f32 / 255.0
        }
    };
    let mut out = Vec::with_capacity((w * h) as usize);
    for p in 0..(w * h) as usize {
        let s = |c: usize| sample(p * channels + c);
        out.push(match channels {
            1 => [s(0), s(0), s(0), 1.0],
            2 => [s(0), s(0), s(0), s(1)],
            3 => [s(0), s(1), s(2), 1.0],
            _ => [s(0), s(1), s(2), s(3)],
        });
    }
    Ok((w, h, out))
}

fn hash_of(h: impl Hash) -> u64 {
    let mut s = DefaultHasher::new();
    h.hash(&mut s);
    s.finish()
}

fn bits(v: &[f32]) -> Vec<u32> {
    v.iter().map(|f| f.to_bits()).collect()
}

impl Engine {
    pub fn new() -> Result<Self, EngineError> {
        pollster::block_on(Self::new_async())
    }

    async fn new_async() -> Result<Self, EngineError> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                ..Default::default()
            })
            .await
            .map_err(|e| EngineError::NoAdapter(e.to_string()))?;
        let adapter_name = adapter.get_info().name;
        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor {
                label: Some("ms-engine"),
                required_limits: adapter.limits(),
                ..Default::default()
            })
            .await
            .map_err(|e| EngineError::Device(e.to_string()))?;

        let tex = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: false },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("node"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::StorageTexture {
                        access: wgpu::StorageTextureAccess::WriteOnly,
                        format: FORMAT,
                        view_dimension: wgpu::TextureViewDimension::D2,
                    },
                    count: None,
                },
                tex(2),
                tex(3),
                tex(4),
            ],
        });
        let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("node"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let prelude = include_str!("shaders/prelude.wgsl");
        let main = include_str!("shaders/main.wgsl");
        let mut pipelines = HashMap::new();
        for (kind, src) in SHADERS {
            let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some(kind),
                source: wgpu::ShaderSource::Wgsl(format!("{prelude}\n{src}\n{main}").into()),
            });
            let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(kind),
                layout: Some(&pl),
                module: &module,
                entry_point: Some("main"),
                compilation_options: Default::default(),
                cache: None,
            });
            pipelines.insert(*kind, pipeline);
        }
        Ok(Engine {
            device,
            queue,
            layout,
            pipelines,
            cache: HashMap::new(),
            node_hash: HashMap::new(),
            defaults: HashMap::new(),
            files: HashMap::new(),
            adapter_name,
        })
    }

    pub fn adapter_name(&self) -> &str {
        &self.adapter_name
    }

    pub fn has_shader(kind: &str) -> bool {
        SHADERS.iter().any(|(k, _)| *k == kind)
    }

    fn new_texture(&self, size: u32) -> wgpu::Texture {
        self.device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d { width: size, height: size, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: FORMAT,
            usage: wgpu::TextureUsages::STORAGE_BINDING
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_SRC
                | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        })
    }

    /// 1x1 constant texture standing in for an unconnected input.
    fn default_texture(&mut self, value: f32) -> wgpu::Texture {
        let key = value.to_bits();
        if let Some(t) = self.defaults.get(&key) {
            return t.clone();
        }
        let t = self.new_texture(1);
        let h = half::f16::from_f32(value).to_bits();
        let one = half::f16::from_f32(1.0).to_bits();
        self.queue.write_texture(
            t.as_image_copy(),
            bytemuck::cast_slice(&[h, h, h, one]),
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(8), rows_per_image: None },
            wgpu::Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
        );
        self.defaults.insert(key, t.clone());
        t
    }

    /// An image input's file as a texture of its own size (uploaded once per version).
    fn file_texture(&mut self, key: &FileKey) -> Result<wgpu::Texture, String> {
        if let Some(t) = self.files.get(key) {
            return Ok(t.clone());
        }
        let (w, h, px) = decode_png(&key.0)?;
        let limit = self.device.limits().max_texture_dimension_2d;
        if w == 0 || h == 0 || w > limit || h > limit {
            return Err(format!("{w}x{h} is not a size the GPU can hold"));
        }
        let t = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("image input"),
            size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: FORMAT,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let halves: Vec<u16> = px.iter().flatten().map(|v| half::f16::from_f32(*v).to_bits()).collect();
        self.queue.write_texture(
            t.as_image_copy(),
            bytemuck::cast_slice(&halves),
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(w * 8), rows_per_image: None },
            wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        );
        self.files.insert(key.clone(), t.clone());
        Ok(t)
    }

    #[allow(clippy::too_many_arguments)]
    fn dispatch(
        &self,
        enc: &mut wgpu::CommandEncoder,
        kind: &str,
        dst: &wgpu::Texture,
        inputs: [&wgpu::Texture; 3],
        params: &[f32],
        pass_index: u32,
    ) {
        let size = dst.width();
        let mut u = Uniforms {
            size: [size as f32, size as f32],
            pass_index: pass_index as f32,
            _pad: 0.0,
            p: [0.0; PARAM_FLOATS],
        };
        u.p[..params.len()].copy_from_slice(params);
        let buf = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: None,
            contents: bytemuck::bytes_of(&u),
            usage: wgpu::BufferUsages::UNIFORM,
        });
        let view = |t: &wgpu::Texture| t.create_view(&Default::default());
        let (v0, v1, v2, vd) = (view(inputs[0]), view(inputs[1]), view(inputs[2]), view(dst));
        let bg = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: buf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&vd) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&v0) },
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(&v1) },
                wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::TextureView(&v2) },
            ],
        });
        let mut pass = enc.begin_compute_pass(&Default::default());
        pass.set_pipeline(&self.pipelines[kind]);
        pass.set_bind_group(0, &bg, &[]);
        let groups = size.div_ceil(8);
        pass.dispatch_workgroups(groups, groups, 1);
    }

    /// Evaluates what changed since the previous call. Unused cached textures are released.
    pub fn evaluate(&mut self, g: &Graph) -> Result<EvalStats, EngineError> {
        g.validate()?;
        let order = g.topo_order()?;
        let mut stats = EvalStats::default();
        let mut enc = self.device.create_command_encoder(&Default::default());
        let mut node_hash: HashMap<NodeId, u64> = HashMap::new();
        let mut live: HashSet<u64> = HashSet::new();
        let mut live_files: HashSet<FileKey> = HashSet::new();

        for id in order {
            let node = g.node(id).ok_or(EngineError::NotEvaluated(id))?;
            let d = def(&node.kind).expect("validated");

            if node.kind == "output" {
                // Forwards its input, converting to gray for grayscale channels.
                if let Some(src) = g.input_of(id, "input") {
                    let src_hash = node_hash[&src];
                    let src_kind = g.node(src).and_then(|n| n.def()).and_then(|d| d.output);
                    let want_gray = !matches!(
                        node.channel(),
                        Some(Channel::BaseColor | Channel::Normal | Channel::Emission)
                    );
                    let h = if want_gray && src_kind == Some(PortKind::Color) {
                        self.gray_converted(&mut enc, src_hash, &mut stats, &mut live)
                    } else {
                        src_hash
                    };
                    node_hash.insert(id, h);
                }
                continue;
            }

            let mut input_hashes = Vec::new();
            let mut textures: Vec<wgpu::Texture> = Vec::new();
            for port in d.inputs {
                match g.input_of(id, port.name) {
                    Some(src) => {
                        let mut h = node_hash[&src];
                        let src_kind = g.node(src).and_then(|n| n.def()).and_then(|d| d.output);
                        if port.kind == PortKind::Gray && src_kind == Some(PortKind::Color) {
                            h = self.gray_converted(&mut enc, h, &mut stats, &mut live);
                        }
                        input_hashes.push(h);
                        textures.push(self.cache[&h].clone());
                    }
                    None => {
                        input_hashes.push(hash_of(port.default.to_bits()));
                        textures.push(self.default_texture(port.default));
                    }
                }
            }
            // An image input's file is its first input, and its version is part of the hash.
            if node.kind == "image" {
                let path = node.text("path");
                if path.trim().is_empty() {
                    input_hashes.push(hash_of("no file"));
                    textures.push(self.default_texture(0.0));
                } else {
                    let full = g.resolve_path(path.trim());
                    let err = |e: String| EngineError::Image(id.0, full.display().to_string(), e);
                    let key = file_key(&full).map_err(|e| err(e.to_string()))?;
                    textures.push(self.file_texture(&key).map_err(err)?);
                    input_hashes.push(hash_of(&key));
                    live_files.insert(key);
                }
            }
            let fallback = self.default_texture(0.0);
            while textures.len() < 3 {
                textures.push(fallback.clone());
            }

            let params = node.packed_params();
            let h = hash_of((&node.kind, bits(&params), g.resolution, &input_hashes));
            node_hash.insert(id, h);
            live.insert(h);
            if self.cache.contains_key(&h) {
                stats.reused += 1;
                continue;
            }
            stats.executed += 1;
            let out = self.new_texture(g.resolution);
            if d.passes == 1 {
                self.dispatch(&mut enc, d.kind, &out, [&textures[0], &textures[1], &textures[2]], &params, 0);
            } else {
                // Each pass reads the previous one as in0; the last writes `out`.
                let mut prev = textures[0].clone();
                for pass in 0..d.passes {
                    let target = if pass + 1 == d.passes { out.clone() } else { self.new_texture(g.resolution) };
                    self.dispatch(&mut enc, d.kind, &target, [&prev, &textures[1], &textures[2]], &params, pass);
                    prev = target;
                }
            }
            self.cache.insert(h, out);
        }
        self.queue.submit([enc.finish()]);
        self.cache.retain(|h, _| live.contains(h));
        self.files.retain(|k, _| live_files.contains(k));
        self.node_hash = node_hash;
        Ok(stats)
    }

    fn gray_converted(
        &mut self,
        enc: &mut wgpu::CommandEncoder,
        src_hash: u64,
        stats: &mut EvalStats,
        live: &mut HashSet<u64>,
    ) -> u64 {
        let h = hash_of(("to_gray", src_hash));
        live.insert(h);
        if self.cache.contains_key(&h) {
            stats.reused += 1;
            return h;
        }
        stats.executed += 1;
        let src = self.cache[&src_hash].clone();
        let out = self.new_texture(src.width());
        let fallback = self.default_texture(0.0);
        self.dispatch(enc, "to_gray", &out, [&src, &fallback, &fallback], &[], 0);
        self.cache.insert(h, out);
        h
    }

    fn texture_of(&self, id: NodeId) -> Result<wgpu::Texture, EngineError> {
        self.node_hash
            .get(&id)
            .and_then(|h| self.cache.get(h))
            .cloned()
            .ok_or(EngineError::NotEvaluated(id))
    }

    /// Content hash of a node's result from the last evaluation. Changes exactly when the
    /// node's pixels may have changed, so callers can skip work such as re-reading thumbnails.
    pub fn node_hash(&self, id: NodeId) -> Option<u64> {
        self.node_hash.get(&id).copied()
    }

    /// Full-resolution pixels of a node from the last evaluation.
    pub fn read(&self, id: NodeId) -> Result<ImageF32, EngineError> {
        self.read_texture(&self.texture_of(id)?)
    }

    /// Thumbnail of a node's output, reduced on the GPU to avoid reading the full texture.
    pub fn read_thumbnail(&mut self, id: NodeId, size: u32) -> Result<Image8, EngineError> {
        let src = self.texture_of(id)?;
        if src.width() <= size {
            return Ok(self.read_texture(&src)?.to_image8());
        }
        let out = self.new_texture(size);
        let fallback = self.default_texture(0.0);
        let mut enc = self.device.create_command_encoder(&Default::default());
        self.dispatch(&mut enc, "downsample", &out, [&src, &fallback, &fallback], &[], 0);
        self.queue.submit([enc.finish()]);
        Ok(self.read_texture(&out)?.to_image8())
    }

    fn read_texture(&self, tex: &wgpu::Texture) -> Result<ImageF32, EngineError> {
        let (w, h) = (tex.width(), tex.height());
        let row = (w * 8).div_ceil(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT) * wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let buf = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: (row * h) as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut enc = self.device.create_command_encoder(&Default::default());
        enc.copy_texture_to_buffer(
            tex.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buf,
                layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: None },
            },
            wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        );
        self.queue.submit([enc.finish()]);
        let (tx, rx) = std::sync::mpsc::channel();
        buf.slice(..).map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        self.device
            .poll(wgpu::PollType::wait_indefinitely())
            .map_err(|e| EngineError::Readback(e.to_string()))?;
        rx.recv()
            .map_err(|e| EngineError::Readback(e.to_string()))?
            .map_err(|e| EngineError::Readback(e.to_string()))?;
        let data = buf.slice(..).get_mapped_range().map_err(|e| EngineError::Readback(e.to_string()))?;
        let mut rgba = Vec::with_capacity((w * h) as usize);
        for y in 0..h as usize {
            let start = y * row as usize;
            for px in data[start..start + w as usize * 8].chunks_exact(8) {
                let v = |i: usize| half::f16::from_le_bytes([px[i], px[i + 1]]).to_f32();
                rgba.push([v(0), v(2), v(4), v(6)]);
            }
        }
        Ok(ImageF32 { width: w, height: h, rgba })
    }

    /// Bytes currently held by cached node textures.
    pub fn cache_bytes(&self) -> u64 {
        self.cache.values().map(|t| t.width() as u64 * t.height() as u64 * 8).sum()
    }
}
