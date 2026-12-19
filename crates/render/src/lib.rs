//! Own renderer on top of wgpu. Two pipelines: full-screen terrain with procedural background, and instanced quads.
//! Terrain materials use tileable textures when set, else a procedural look.
//! Platform shells create the wgpu surface and hand it in.

use bytemuck::{Pod, Zeroable};
pub use wgpu;

mod mip;
mod soft;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable, Debug, Default)]
pub struct Camera {
    /// World pixel at the screen top-left.
    pub origin: [f32; 2],
    /// Screen pixels per world pixel.
    pub zoom: f32,
    /// Ignored: the renderer fills it with its animation time (see `Renderer::set_time`).
    pub _pad: f32,
    pub screen: [f32; 2],
    pub world: [f32; 2],
}

/// Camera as the shaders see it: the public camera plus the backdrop theme, padded to 16 bytes.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable, Debug, Default)]
struct GpuCamera {
    camera: Camera,
    theme: u32,
    menu: u32,
    gate: [f32; 2],
}

/// Backdrop theme for `Renderer::set_theme`: night sky with a moon and hills.
pub const THEME_MEADOW: u32 = 0;
/// Backdrop theme: dark rock, stalactites, crystal specks and dust.
pub const THEME_CAVERNS: u32 = 1;
/// Backdrop theme: stars, nebula, a ringed planet and shooting stars. The default.
pub const THEME_STARDUST: u32 = 2;

/// Coordinate space of a quad.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Space {
    World,
    Screen,
}

/// Atlas page handle. Page 0 is a built-in white pixel for plain colored quads.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Page(pub u32);

/// Frame rectangle inside an atlas page, normalized 0..1.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Uv {
    pub u0: f32,
    pub v0: f32,
    pub u1: f32,
    pub v1: f32,
}

impl Uv {
    pub const FULL: Uv = Uv { u0: 0.0, v0: 0.0, u1: 1.0, v1: 1.0 };

    /// Pixel rectangle (x, y, w, h) in a page of size (pw, ph).
    pub fn from_pixels(x: u32, y: u32, w: u32, h: u32, pw: u32, ph: u32) -> Self {
        let (pw, ph) = (pw as f32, ph as f32);
        Uv { u0: x as f32 / pw, v0: y as f32 / ph, u1: (x + w) as f32 / pw, v1: (y + h) as f32 / ph }
    }

    pub fn flipped_x(self) -> Self {
        Uv { u0: self.u1, u1: self.u0, ..self }
    }
}

/// Screen-space symbols with coverage computed at the final pixel size.
/// Values correspond to the symbol branches in shaders.wgsl.
#[repr(u8)]
#[derive(Clone, Copy)]
pub enum Symbol {
    Play = 4,
    Restart,
    Left,
    Right,
    Down,
    Star,
}

/// Painted terrain layers. The values match vs_quad and fs_quad.
#[repr(u8)]
#[derive(Clone, Copy)]
pub enum Band {
    Grass = 13,
    Earth,
    Gold = 16,
}

/// One instanced rectangle. Size is in the units of its space, so source frame size never matters.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable, Debug)]
pub struct Quad {
    pub pos: [f32; 2],
    pub size: [f32; 2],
    pub uv: [f32; 4],
    /// Straight-alpha tint, multiplied with the texel.
    pub color: [f32; 4],
    space: f32,
    /// Corner radius in the units of its space. 0 for sharp corners.
    radius: f32,
    // 0 sprite, 1 water, 2 vortex, 3 gate, 4-9 symbol, 10 button, 11 painted soil, 12 soft foreground, 13-16 bands, 17 shaft.
    kind: f32,
    // Horizontal bounds of a complete continuous turf path.
    bounds: [f32; 2],
    page: u32,
}

impl Quad {
    /// Plain colored rectangle.
    pub fn new(space: Space, x: f32, y: f32, w: f32, h: f32, color: [f32; 4]) -> Self {
        Self::sprite(space, x, y, w, h, Page(0), Uv::FULL, color)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn sprite(space: Space, x: f32, y: f32, w: f32, h: f32, page: Page, uv: Uv, tint: [f32; 4]) -> Self {
        let space = if space == Space::World { 0.0 } else { 1.0 };
        Self { pos: [x, y], size: [w, h], uv: [uv.u0, uv.v0, uv.u1, uv.v1], color: tint, space, radius: 0.0, kind: 0.0, bounds: [0.0; 2], page: page.0 }
    }

    /// Water body in world space, drawn with an animated water material (waves, caustics, bubbles).
    pub fn water(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { pos: [x, y], size: [w, h], uv: [x, y, x + w, y + h], color: [1.0; 4], space: 0.0, radius: 0.0, kind: 1.0, bounds: [0.0; 2], page: 0 }
    }

    /// Portal effects carry continuous time and light intensity in place of sprite UVs.
    pub fn vortex(space: Space, center: [f32; 2], size: f32, time: f32, pulse: f32) -> Self {
        let [x, y] = center;
        let mut q = Self::new(space, x - size * 0.5, y - size * 0.5, size, size, [1.0; 4]);
        q.kind = 2.0;
        q.uv = [time, pulse, time, pulse];
        q
    }

    /// A painted frame over an animated doorway. The anchor is at ground level.
    pub fn gate(space: Space, page: Page, feet: [f32; 2], size: f32, time: f32, pulse: f32) -> Self {
        let [x, y] = feet;
        let mut q = Self::new(space, x - size * 0.5, y - size, size, size, [1.0; 4]);
        q.kind = 3.0;
        q.page = page.0;
        q.uv = [time, pulse, time, pulse];
        q
    }

    pub fn symbol(icon: Symbol, x: f32, y: f32, size: f32, tint: [f32; 4]) -> Self {
        let mut q = Self::new(Space::Screen, x - size * 0.5, y - size * 0.5, size, size, tint);
        q.kind = icon as u8 as f32;
        q
    }

    /// Distance along the surface and the local tangent are shared across
    /// adjoining columns. Reuse the tint slots for this per-edge data.
    #[allow(clippy::too_many_arguments)]
    pub fn surface(
        band: Band,
        page: Page,
        uv: Uv,
        pos: [f32; 2],
        delta: [f32; 2],
        height: f32,
        arc: [f32; 2],
        slope: [f32; 2],
        bounds: [f32; 2],
    ) -> Self {
        let profile = [arc[0], slope[0], arc[1], slope[1]];
        let q = Self::sprite(Space::World, pos[0], pos[1], delta[0], height, page, uv, profile);
        Self { kind: band as u8 as f32, radius: delta[1], bounds, ..q }
    }

    pub fn end_cap(self, join: f32) -> Self {
        Self { kind: 15.0, radius: join, ..self }
    }

    pub fn shaft(x: f32, y: f32, width: f32, depth: f32, cut: f32) -> Self {
        let q = Self::new(Space::World, x - 2.0, y, width + 4.0, depth, [1.0; 4]);
        Self { kind: 17.0, radius: cut, ..q }
    }

    /// Bias mip selection only for the soft near plane.
    pub fn defocused(self) -> Self {
        Self { kind: 12.0, ..self }
    }

    /// Clip the painting to the current soil pixels on the GPU.
    pub fn on_soil(self) -> Self {
        Self { kind: 11.0, ..self }
    }

    /// The padded sprite includes a soft shadow and an outer gleam.
    pub fn enamel(x: f32, y: f32, w: f32, h: f32, radius: f32, scale: f32, face: [f32; 4], selected: bool) -> Self {
        let pad = 7.0 * scale;
        let mut q = Self::new(Space::Screen, x - pad, y - pad, w + 2.0 * pad, h + 2.0 * pad, face);
        let light = if selected { 1.0 } else { 0.0 };
        q.uv = [scale, light, scale, light];
        q.kind = 10.0;
        q.radius = radius;
        q
    }

    /// Plain colored rectangle with rounded corners, anti-aliased.
    pub fn rounded(space: Space, x: f32, y: f32, w: f32, h: f32, radius: f32, color: [f32; 4]) -> Self {
        Self { radius: radius.min(w * 0.5).min(h * 0.5).max(0.0), ..Self::new(space, x, y, w, h, color) }
    }
}

/// One RGBA8 straight-alpha image for `Renderer::set_terrain_textures`.
#[derive(Clone, Copy, Debug)]
pub struct TerrainImage<'a> {
    pub rgba: &'a [u8],
    pub width: u32,
    pub height: u32,
}

/// Square tileable texture per solid material, in material order: soil, rock, plank, crystal.
pub const TERRAIN_MATERIALS: usize = 4;

/// Sampling of an atlas page when scaled up. Downscaling always uses mipmaps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Filter {
    /// Hard pixel edges, for pixel art.
    Nearest,
    /// Smooth, for painted or high resolution art.
    Linear,
}

pub struct Renderer {
    device: wgpu::Device,
    queue: wgpu::Queue,
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    camera_buf: wgpu::Buffer,
    bind_layout: wgpu::BindGroupLayout,
    bind_group: wgpu::BindGroup,
    terrain_tex: wgpu::Texture,
    /// Blurred solid coverage of the material map, for smooth anti-aliased edges (see `soft`).
    soft_tex: wgpu::Texture,
    contact_tex: wgpu::Texture,
    sampler_clamp: wgpu::Sampler,
    terrain_size: (u32, u32),
    /// Material textures (array, one layer per material) and the grass cap strip.
    mat_tex: wgpu::Texture,
    grass_tex: wgpu::Texture,
    sampler_repeat: wgpu::Sampler,
    sampler_strip: wgpu::Sampler,
    terrain_pipe: wgpu::RenderPipeline,
    quad_pipe: wgpu::RenderPipeline,
    quad_buf: wgpu::Buffer,
    quad_cap: usize,
    page_layout: wgpu::BindGroupLayout,
    sampler_nearest: wgpu::Sampler,
    sampler_linear: wgpu::Sampler,
    pages: Vec<wgpu::BindGroup>,
    scenery: Option<wgpu::BindGroup>,
    menu: bool,
    gate: [f32; 2],
    /// Animation time set by the game. None: derived from the frame count at 60 fps.
    time: Option<f32>,
    frames: u64,
    theme: u32,
}

impl Renderer {
    pub async fn new(
        instance: &wgpu::Instance,
        surface: wgpu::Surface<'static>,
        width: u32,
        height: u32,
    ) -> Result<Self, String> {
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                compatible_surface: Some(&surface),
                force_fallback_adapter: false,
                apply_limit_buckets: false,
            })
            .await
            .map_err(|e| format!("no GPU adapter: {e}"))?;
        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor {
                label: Some("device"),
                required_limits: wgpu::Limits::downlevel_webgl2_defaults().using_resolution(adapter.limits()),
                ..Default::default()
            })
            .await
            .map_err(|e| format!("no GPU device: {e}"))?;

        let mut config = surface
            .get_default_config(&adapter, width.max(1), height.max(1))
            .ok_or("surface not supported by adapter")?;
        // Shaders output final colors, so use a linear (non-sRGB) target.
        config.format = config.format.remove_srgb_suffix();
        config.present_mode = wgpu::PresentMode::AutoVsync;
        surface.configure(&device, &config);

        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("shaders"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders.wgsl").into()),
        });

        let camera_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("camera"),
            size: std::mem::size_of::<GpuCamera>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let filtered_texture = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let bind_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("main"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Uint,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2Array,
                        multisampled: false,
                    },
                    count: None,
                },
                filtered_texture(3),
                wgpu::BindGroupLayoutEntry {
                    binding: 4,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 5,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                filtered_texture(6),
                wgpu::BindGroupLayoutEntry {
                    binding: 7,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                filtered_texture(8),
            ],
        });

        let page_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("atlas page"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });

        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("main"),
            bind_group_layouts: &[Some(&bind_layout), Some(&page_layout)],
            immediate_size: 0,
        });

        let blend = Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING);
        let target = [Some(wgpu::ColorTargetState {
            format: config.format,
            blend,
            write_mask: wgpu::ColorWrites::ALL,
        })];

        let make_pipe = |label: &str, vs: &str, fs: &str, buffers: &[Option<wgpu::VertexBufferLayout>]| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some(vs),
                    compilation_options: Default::default(),
                    buffers,
                },
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(fs),
                    compilation_options: Default::default(),
                    targets: &target,
                }),
                multiview_mask: None,
                cache: None,
            })
        };

        let terrain_pipe = make_pipe("terrain", "vs_terrain", "fs_terrain", &[]);
        let quad_attrs = wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x2, 2 => Float32x4, 3 => Float32x4, 4 => Float32, 5 => Float32, 6 => Float32, 7 => Float32x2];
        let quad_pipe = make_pipe(
            "quads",
            "vs_quad",
            "fs_quad",
            &[Some(wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<Quad>() as u64,
                step_mode: wgpu::VertexStepMode::Instance,
                attributes: &quad_attrs,
            })],
        );

        let terrain_tex = Self::make_terrain_tex(&device, 1, 1);
        let soft_tex = Self::make_soft_tex(&device, 1, 1, wgpu::TextureFormat::Rgba8Unorm);
        let contact_tex = Self::make_soft_tex(&device, 1, 1, wgpu::TextureFormat::Rg8Unorm);
        let sampler_clamp = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("terrain coverage"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        // 1x1 transparent placeholders: the shader then draws the procedural terrain
        let mat_tex = Self::make_mat_tex(&device, 1, 1);
        let grass_tex = Self::make_grass_tex(&device, 1, 1, 1);
        Self::write_rgba(&queue, &grass_tex, 0, &[(vec![0; 4], 1, 1)]);
        for layer in 0..TERRAIN_MATERIALS as u32 {
            Self::write_rgba(&queue, &mat_tex, layer, &[(vec![0; 4], 1, 1)]);
        }
        let terrain_sampler = |v| {
            device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("terrain textures"),
                address_mode_u: wgpu::AddressMode::Repeat,
                address_mode_v: v,
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                mipmap_filter: wgpu::MipmapFilterMode::Linear,
                ..Default::default()
            })
        };
        let sampler_repeat = terrain_sampler(wgpu::AddressMode::Repeat);
        let sampler_strip = terrain_sampler(wgpu::AddressMode::ClampToEdge);
        let bind_group = Self::make_bind_group(
            &device,
            &bind_layout,
            &camera_buf,
            [&terrain_tex, &mat_tex, &grass_tex, &soft_tex, &contact_tex],
            [&sampler_repeat, &sampler_strip, &sampler_clamp],
        );
        let quad_cap = 1024;
        let quad_buf = Self::make_quad_buf(&device, quad_cap);
        let sampler = |filter| {
            device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("atlas"),
                mag_filter: filter,
                min_filter: wgpu::FilterMode::Linear,
                mipmap_filter: wgpu::MipmapFilterMode::Linear,
                ..Default::default()
            })
        };
        let sampler_nearest = sampler(wgpu::FilterMode::Nearest);
        let sampler_linear = sampler(wgpu::FilterMode::Linear);

        let mut me = Self {
            device,
            queue,
            surface,
            config,
            camera_buf,
            bind_layout,
            bind_group,
            terrain_tex,
            soft_tex,
            contact_tex,
            sampler_clamp,
            terrain_size: (1, 1),
            mat_tex,
            grass_tex,
            sampler_repeat,
            sampler_strip,
            terrain_pipe,
            quad_pipe,
            quad_buf,
            quad_cap,
            page_layout,
            sampler_nearest,
            sampler_linear,
            pages: Vec::new(),
            scenery: None,
            menu: false,
            gate: [0.0; 2],
            time: None,
            theme: THEME_STARDUST,
            frames: 0,
        };
        me.add_atlas_page(&[255, 255, 255, 255], 1, 1, Filter::Nearest)?;
        Ok(me)
    }

    /// Number of atlas pages, including the built-in white page.
    pub fn page_count(&self) -> usize {
        self.pages.len()
    }

    /// Drops every page from index `n` on, to reload art. Page 0 always stays.
    pub fn truncate_pages(&mut self, n: usize) {
        self.pages.truncate(n.max(1));
    }

    /// Largest atlas page side this device accepts.
    pub fn max_page_size(&self) -> u32 {
        self.device.limits().max_texture_dimension_2d
    }

    /// Uploads an RGBA8 straight-alpha image as a new atlas page with a full mip chain.
    pub fn add_atlas_page(&mut self, rgba: &[u8], width: u32, height: u32, filter: Filter) -> Result<Page, String> {
        let max = self.max_page_size();
        if width == 0 || height == 0 || width > max || height > max {
            return Err(format!("atlas page {width}x{height} outside 1..={max}"));
        }
        if rgba.len() != (width * height * 4) as usize {
            return Err("atlas page byte length does not match its size".into());
        }
        let levels = mip::chain(rgba, width, height);
        let tex = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("atlas page"),
            size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
            mip_level_count: levels.len() as u32,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        for (i, (data, w, h)) in levels.iter().enumerate() {
            self.queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &tex,
                    mip_level: i as u32,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                data,
                wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(w * 4), rows_per_image: Some(*h) },
                wgpu::Extent3d { width: *w, height: *h, depth_or_array_layers: 1 },
            );
        }
        let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
        let sampler = match filter {
            Filter::Nearest => &self.sampler_nearest,
            Filter::Linear => &self.sampler_linear,
        };
        let group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("atlas page"),
            layout: &self.page_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&view) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(sampler) },
            ],
        });
        self.pages.push(group);
        Ok(Page(self.pages.len() as u32 - 1))
    }

    fn make_terrain_tex(device: &wgpu::Device, w: u32, h: u32) -> wgpu::Texture {
        device.create_texture(&wgpu::TextureDescriptor {
            label: Some("terrain"),
            size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R8Uint,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        })
    }

    fn make_soft_tex(device: &wgpu::Device, w: u32, h: u32, format: wgpu::TextureFormat) -> wgpu::Texture {
        device.create_texture(&wgpu::TextureDescriptor {
            label: Some("terrain coverage"),
            size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: Some(wgpu::TextureViewDimension::D2),
        })
    }

    /// Material texture array, one layer per solid material, with a full mip chain.
    fn make_mat_tex(device: &wgpu::Device, size: u32, levels: u32) -> wgpu::Texture {
        device.create_texture(&wgpu::TextureDescriptor {
            label: Some("terrain materials"),
            size: wgpu::Extent3d { width: size, height: size, depth_or_array_layers: TERRAIN_MATERIALS as u32 },
            mip_level_count: levels,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: Some(wgpu::TextureViewDimension::D2Array),
        })
    }

    fn make_grass_tex(device: &wgpu::Device, w: u32, h: u32, levels: u32) -> wgpu::Texture {
        device.create_texture(&wgpu::TextureDescriptor {
            label: Some("terrain grass"),
            size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
            mip_level_count: levels,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: Some(wgpu::TextureViewDimension::D2),
        })
    }

    /// Writes a mip chain into one array layer of `tex`.
    fn write_rgba(queue: &wgpu::Queue, tex: &wgpu::Texture, layer: u32, levels: &[(Vec<u8>, u32, u32)]) {
        for (i, (data, w, h)) in levels.iter().enumerate() {
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: tex,
                    mip_level: i as u32,
                    origin: wgpu::Origin3d { x: 0, y: 0, z: layer },
                    aspect: wgpu::TextureAspect::All,
                },
                data,
                wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(w * 4), rows_per_image: Some(*h) },
                wgpu::Extent3d { width: *w, height: *h, depth_or_array_layers: 1 },
            );
        }
    }

    /// textures: material map, material array, grass strip, coverage, contacts. samplers: repeat, strip, clamp.
    fn make_bind_group(
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        camera: &wgpu::Buffer,
        textures: [&wgpu::Texture; 5],
        samplers: [&wgpu::Sampler; 3],
    ) -> wgpu::BindGroup {
        let map = textures[0].create_view(&wgpu::TextureViewDescriptor::default());
        let mats = textures[1].create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::D2Array),
            ..Default::default()
        });
        let grass = textures[2].create_view(&wgpu::TextureViewDescriptor::default());
        let soft = textures[3].create_view(&wgpu::TextureViewDescriptor::default());
        let contact = textures[4].create_view(&wgpu::TextureViewDescriptor::default());
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("main"),
            layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: camera.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&map) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&mats) },
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(&grass) },
                wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::Sampler(samplers[0]) },
                wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::Sampler(samplers[1]) },
                wgpu::BindGroupEntry { binding: 6, resource: wgpu::BindingResource::TextureView(&soft) },
                wgpu::BindGroupEntry { binding: 7, resource: wgpu::BindingResource::Sampler(samplers[2]) },
                wgpu::BindGroupEntry { binding: 8, resource: wgpu::BindingResource::TextureView(&contact) },
            ],
        })
    }

    fn rebuild_bind_group(&mut self) {
        self.bind_group = Self::make_bind_group(
            &self.device,
            &self.bind_layout,
            &self.camera_buf,
            [&self.terrain_tex, &self.mat_tex, &self.grass_tex, &self.soft_tex, &self.contact_tex],
            [&self.sampler_repeat, &self.sampler_strip, &self.sampler_clamp],
        );
    }

    /// Sets the tileable terrain textures, sampled in world space by material.
    /// `materials` holds soil, rock, plank and crystal; the given ones must be square and share one size.
    /// A missing material keeps its procedural look. `grass` is a horizontally tileable strip
    /// for the cap on soil under air, top row at the surface. Pass all `None` to go back to procedural.
    pub fn set_terrain_textures(
        &mut self,
        materials: [Option<TerrainImage>; TERRAIN_MATERIALS],
        grass: Option<TerrainImage>,
    ) -> Result<(), String> {
        let max = self.max_page_size();
        let check = |name: &str, i: &TerrainImage| {
            if i.width == 0 || i.height == 0 || i.width > max || i.height > max {
                return Err(format!("terrain {name} {}x{} outside 1..={max}", i.width, i.height));
            }
            if i.rgba.len() != (i.width * i.height * 4) as usize {
                return Err(format!("terrain {name}: byte length does not match its size"));
            }
            Ok(())
        };
        let mut size = None;
        for (n, m) in materials.iter().enumerate() {
            let Some(m) = m else { continue };
            check(&format!("material {n}"), m)?;
            if m.width != m.height {
                return Err(format!("terrain material {n} is {}x{}, not square", m.width, m.height));
            }
            if size.is_some_and(|s| s != m.width) {
                return Err("terrain materials differ in size".into());
            }
            size = Some(m.width);
        }
        if let Some(g) = &grass {
            check("grass", g)?;
        }

        let size = size.unwrap_or(1);
        let empty = vec![0u8; (size * size * 4) as usize];
        let chains: Vec<_> = materials.iter().map(|m| mip::chain(m.map_or(&empty[..], |m| m.rgba), size, size)).collect();
        self.mat_tex = Self::make_mat_tex(&self.device, size, chains[0].len() as u32);
        for (layer, chain) in chains.iter().enumerate() {
            Self::write_rgba(&self.queue, &self.mat_tex, layer as u32, chain);
        }
        let chain = match &grass {
            Some(g) => mip::chain(g.rgba, g.width, g.height),
            None => vec![(vec![0; 4], 1, 1)],
        };
        self.grass_tex = Self::make_grass_tex(&self.device, chain[0].1, chain[0].2, chain.len() as u32);
        Self::write_rgba(&self.queue, &self.grass_tex, 0, &chain);
        self.rebuild_bind_group();
        Ok(())
    }

    fn make_quad_buf(device: &wgpu::Device, cap: usize) -> wgpu::Buffer {
        device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("quads"),
            size: (cap * std::mem::size_of::<Quad>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
    }

    /// Sets the time in seconds for ambient animation (star twinkle, crystal sheen).
    /// Without a call, time advances by 1/60 s per rendered frame.
    pub fn set_time(&mut self, seconds: f32) {
        self.time = Some(seconds);
    }

    /// Only the current landscape lives on the GPU. It shares the atlas layout
    /// but stays independent of the reloadable sprite page indices.
    pub fn set_scenery(&mut self, rgba: &[u8], width: u32, height: u32) -> Result<(), String> {
        self.add_atlas_page(rgba, width, height, Filter::Linear)?;
        self.scenery = self.pages.pop();
        Ok(())
    }

    pub fn set_view(&mut self, menu: bool, gate: [f32; 2]) {
        self.menu = menu;
        self.gate = gate;
    }

    /// Sets the landscape palette and procedural fallback.
    pub fn set_theme(&mut self, theme: u32) {
        self.theme = theme;
    }

    pub fn size(&self) -> (u32, u32) {
        (self.config.width, self.config.height)
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        if width == 0 || height == 0 {
            return;
        }
        self.config.width = width;
        self.config.height = height;
        self.surface.configure(&self.device, &self.config);
    }

    /// Uploads the region `rect` (x, y, w, h) of a `width`-wide material map.
    /// A different map size recreates the texture; pass the full rect then.
    pub fn upload_terrain(&mut self, cells: &[u8], width: u32, height: u32, rect: (u32, u32, u32, u32)) {
        if self.terrain_size != (width, height) {
            self.terrain_tex = Self::make_terrain_tex(&self.device, width, height);
            self.soft_tex = Self::make_soft_tex(&self.device, width, height, wgpu::TextureFormat::Rgba8Unorm);
            self.contact_tex = Self::make_soft_tex(&self.device, width, height, wgpu::TextureFormat::Rg8Unorm);
            self.rebuild_bind_group();
            self.terrain_size = (width, height);
        }
        let (x, y, w, h) = rect;
        if w == 0 || h == 0 {
            return;
        }
        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &self.terrain_tex,
                mip_level: 0,
                origin: wgpu::Origin3d { x, y, z: 0 },
                aspect: wgpu::TextureAspect::All,
            },
            &cells[(y * width + x) as usize..],
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(width), rows_per_image: Some(h) },
            wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        );
        let coverage = soft::coverage(cells, width, height, rect);
        let (sx, sy, sw, sh) = coverage.rect;
        for (texture, bytes, stride) in [(&self.soft_tex, &coverage.solid, 4), (&self.contact_tex, &coverage.contact, 2)] {
            self.queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture,
                    mip_level: 0,
                    origin: wgpu::Origin3d { x: sx, y: sy, z: 0 },
                    aspect: wgpu::TextureAspect::All,
                },
                bytes,
                wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(sw * stride), rows_per_image: Some(sh) },
                wgpu::Extent3d { width: sw, height: sh, depth_or_array_layers: 1 },
            );
        }
    }

    /// Draws one frame. The terrain pass paints the space background over the whole screen,
    /// so `clear` only shows if that pass fails.
    pub fn render(&mut self, camera: Camera, quads: &[Quad], clear: [f64; 4]) {
        let frame = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(f) | wgpu::CurrentSurfaceTexture::Suboptimal(f) => f,
            wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                self.surface.configure(&self.device, &self.config);
                return;
            }
            _ => return,
        };
        let view = frame.texture.create_view(&wgpu::TextureViewDescriptor::default());

        let enc = self.encode_frame(&view, camera, quads, clear);
        self.queue.submit([enc.finish()]);
        self.queue.present(frame);
    }

    /// Render into an offscreen target with the same pipeline as the window.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn capture(&mut self, camera: Camera, quads: &[Quad], clear: [f64; 4]) -> Result<Vec<u8>, String> {
        use wgpu::TextureFormat::{Bgra8Unorm, Rgba8Unorm};
        let format = self.config.format;
        if !matches!(format, Bgra8Unorm | Rgba8Unorm) {
            return Err(format!("unsupported screenshot format {format:?}"));
        }
        let (width, height) = self.size();
        let size = wgpu::Extent3d { width, height, depth_or_array_layers: 1 };
        let target = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("screenshot"),
            texture_binding_view_dimension: None,
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let stride = (width * 4).div_ceil(align) * align;
        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("screenshot readback"),
            size: u64::from(stride) * u64::from(height),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let view = target.create_view(&Default::default());
        let mut enc = self.encode_frame(&view, camera, quads, clear);
        enc.copy_texture_to_buffer(
            target.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(stride), rows_per_image: None },
            },
            size,
        );
        self.queue.submit([enc.finish()]);
        let slice = buffer.slice(..);
        let (send, recv) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |result| {
            let _ = send.send(result);
        });
        self.device.poll(wgpu::PollType::wait_indefinitely()).map_err(|e| e.to_string())?;
        recv.recv().map_err(|e| e.to_string())?.map_err(|e| e.to_string())?;
        let mut rgba = Vec::with_capacity((width * height * 4) as usize);
        for row in slice.get_mapped_range().map_err(|e| e.to_string())?.chunks_exact(stride as usize) {
            rgba.extend_from_slice(&row[..width as usize * 4]);
        }
        buffer.unmap();
        if format == Bgra8Unorm {
            for pixel in rgba.chunks_exact_mut(4) {
                pixel.swap(0, 2);
            }
        }
        Ok(rgba)
    }

    fn encode_frame(&mut self, view: &wgpu::TextureView, mut camera: Camera, quads: &[Quad], clear: [f64; 4]) -> wgpu::CommandEncoder {
        self.frames += 1;
        // Wrap to keep f32 precision for the shader's sin() calls.
        let t = self.time.unwrap_or(self.frames as f32 / 60.0);
        camera._pad = t % 3600.0;
        let gpu = GpuCamera { camera, theme: self.theme, menu: self.menu as u32, gate: self.gate };
        self.queue.write_buffer(&self.camera_buf, 0, bytemuck::bytes_of(&gpu));
        if quads.len() > self.quad_cap {
            self.quad_cap = quads.len().next_power_of_two();
            self.quad_buf = Self::make_quad_buf(&self.device, self.quad_cap);
        }
        if !quads.is_empty() {
            self.queue.write_buffer(&self.quad_buf, 0, bytemuck::cast_slice(quads));
        }

        let mut enc = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("frame") });
        {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("main"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color { r: clear[0], g: clear[1], b: clear[2], a: clear[3] }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            pass.set_bind_group(0, &self.bind_group, &[]);
            pass.set_bind_group(1, self.scenery.as_ref().unwrap_or(&self.pages[0]), &[]);
            pass.set_pipeline(&self.terrain_pipe);
            pass.draw(0..3, 0..1);
            if !quads.is_empty() {
                pass.set_pipeline(&self.quad_pipe);
                pass.set_vertex_buffer(0, self.quad_buf.slice(..));
                // One draw per run of quads on the same page, so submission order is kept.
                let mut start = 0;
                while start < quads.len() {
                    let page = quads[start].page;
                    let end = quads[start..].iter().position(|q| q.page != page).map_or(quads.len(), |n| start + n);
                    let group = self.pages.get(page as usize).unwrap_or(&self.pages[0]);
                    pass.set_bind_group(1, group, &[]);
                    pass.draw(0..6, start as u32..end as u32);
                    start = end;
                }
            }
        }
        enc
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[test]
fn game_shader_is_valid() {
    use wgpu::naga::{front::wgsl, valid};
    let source = include_str!("shaders.wgsl");
    let module = wgsl::parse_str(source).unwrap_or_else(|e| panic!("{}", e.emit_to_string(source)));
    valid::Validator::new(valid::ValidationFlags::all(), valid::Capabilities::empty())
        .validate(&module)
        .unwrap_or_else(|e| panic!("{}", e.emit_to_string(source)));
}
