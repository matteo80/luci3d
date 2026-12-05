//! Vista 3D del palco con wgpu: si disegna su una texture fuori schermo (con antialiasing)
//! che egui mostra come immagine, come in Dima3D.

mod scene;

use eframe::egui_wgpu;
use egui::{pos2, vec2, Align2, Color32, FontId, Sense, Stroke};
use glam::{Mat4, Vec3};

pub use scene::Vertex;

const COLOR_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;
const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;

/// Camera che ruota attorno a un punto del palco
pub struct OrbitCamera {
    pub target: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub dist: f32,
    pub fov_y: f32,
}

impl OrbitCamera {
    pub fn audience(stage: [f32; 3]) -> Self {
        Self {
            target: Vec3::new(0.0, stage[1] * 0.4, 0.0),
            yaw: 0.0,
            pitch: 0.18,
            dist: stage[0].max(stage[2]) * 1.45 + 2.0,
            fov_y: 50f32.to_radians(),
        }
    }
    pub fn eye(&self) -> Vec3 {
        let (sy, cy) = self.yaw.sin_cos();
        let (sp, cp) = self.pitch.sin_cos();
        self.target + Vec3::new(cp * sy, sp, cp * cy) * self.dist
    }
    pub fn view_proj(&self, aspect: f32) -> Mat4 {
        let view = Mat4::look_at_rh(self.eye(), self.target, Vec3::Y);
        let proj = Mat4::perspective_rh(self.fov_y, aspect.max(0.1), 0.05, 300.0);
        proj * view
    }
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Uniforms {
    view_proj: [[f32; 4]; 4],
    eye: [f32; 4],
}

struct Targets {
    size: (u32, u32),
    msaa: u32,
    color_view: wgpu::TextureView,
    /// Solo con l'antialiasing acceso
    msaa_view: Option<wgpu::TextureView>,
    depth_view: wgpu::TextureView,
    texture_id: egui::TextureId,
}

pub struct Renderer3D {
    shader: wgpu::ShaderModule,
    layout: wgpu::PipelineLayout,
    /// Pipeline per il numero di campioni dell'antialiasing: (campioni, superfici, luce additiva)
    pipes: Option<(u32, wgpu::RenderPipeline, wgpu::RenderPipeline)>,
    uniform_buf: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
    vbuf_lit: Option<(wgpu::Buffer, u64)>,
    vbuf_add: Option<(wgpu::Buffer, u64)>,
    targets: Option<Targets>,
    /// Ultimo fotogramma disegnato (uniform + vertici): se non cambia nulla non si ridisegna
    last: Vec<u8>,
}

impl Renderer3D {
    pub fn new(device: &wgpu::Device) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("palco"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shader.wgsl").into()),
        });
        let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("palco_bgl"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let uniform_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("palco_uniform"),
            size: std::mem::size_of::<Uniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("palco_bg"),
            layout: &bgl,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: uniform_buf.as_entire_binding() }],
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("palco_layout"),
            bind_group_layouts: &[&bgl],
            push_constant_ranges: &[],
        });
        Self {
            shader,
            layout,
            pipes: None,
            uniform_buf,
            bind_group,
            vbuf_lit: None,
            vbuf_add: None,
            targets: None,
            last: Vec::new(),
        }
    }

    /// Pipeline per `msaa` campioni (si rifanno solo quando cambia l'antialiasing)
    fn ensure_pipelines(&mut self, device: &wgpu::Device, msaa: u32) {
        if self.pipes.as_ref().map(|p| p.0 == msaa).unwrap_or(false) {
            return;
        }
        let vlayout = wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<Vertex>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x4],
        };
        let make = |fs: &str, blend: Option<wgpu::BlendState>, depth_write: bool| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(fs),
                layout: Some(&self.layout),
                vertex: wgpu::VertexState {
                    module: &self.shader,
                    entry_point: Some("vs"),
                    buffers: &[vlayout.clone()],
                    compilation_options: Default::default(),
                },
                primitive: wgpu::PrimitiveState {
                    topology: wgpu::PrimitiveTopology::TriangleList,
                    cull_mode: None,
                    ..Default::default()
                },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: DEPTH_FORMAT,
                    depth_write_enabled: depth_write,
                    depth_compare: wgpu::CompareFunction::Less,
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: wgpu::MultisampleState { count: msaa, mask: !0, alpha_to_coverage_enabled: false },
                fragment: Some(wgpu::FragmentState {
                    module: &self.shader,
                    entry_point: Some(fs),
                    targets: &[Some(wgpu::ColorTargetState { format: COLOR_FORMAT, blend, write_mask: wgpu::ColorWrites::ALL })],
                    compilation_options: Default::default(),
                }),
                multiview: None,
                cache: None,
            })
        };
        let additive = wgpu::BlendState {
            color: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::One,
                dst_factor: wgpu::BlendFactor::One,
                operation: wgpu::BlendOperation::Add,
            },
            alpha: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::Zero,
                dst_factor: wgpu::BlendFactor::One,
                operation: wgpu::BlendOperation::Add,
            },
        };
        let lit = make("fs_lit", None, true);
        let add = make("fs_add", Some(additive), false);
        self.pipes = Some((msaa, lit, add));
    }

    fn upload(device: &wgpu::Device, queue: &wgpu::Queue, slot: &mut Option<(wgpu::Buffer, u64)>, data: &[Vertex]) {
        let bytes: &[u8] = bytemuck::cast_slice(data);
        let need = (bytes.len() as u64).max(64);
        if slot.as_ref().map(|(_, cap)| *cap < need).unwrap_or(true) {
            let cap = need.next_power_of_two();
            let buf = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("palco_vertici"),
                size: cap,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            *slot = Some((buf, cap));
        }
        if !bytes.is_empty() {
            queue.write_buffer(&slot.as_ref().unwrap().0, 0, bytes);
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn render(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        egui_renderer: &mut egui_wgpu::Renderer,
        size: (u32, u32),
        msaa: u32,
        cam: &OrbitCamera,
        lit: &[Vertex],
        add: &[Vertex],
    ) -> egui::TextureId {
        let size = (size.0.max(1), size.1.max(1));
        let msaa = if msaa >= 4 { 4 } else { 1 };
        self.ensure_pipelines(device, msaa);
        if self.targets.as_ref().map(|t| t.size != size || t.msaa != msaa).unwrap_or(true) {
            let desc = wgpu::TextureDescriptor {
                label: Some("palco_colore"),
                size: wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: COLOR_FORMAT,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            };
            let color = device.create_texture(&desc);
            let color_view = color.create_view(&Default::default());
            let msaa_view = (msaa > 1).then(|| {
                device
                    .create_texture(&wgpu::TextureDescriptor {
                        label: Some("palco_msaa"),
                        sample_count: msaa,
                        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                        ..desc
                    })
                    .create_view(&Default::default())
            });
            let depth = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("palco_depth"),
                sample_count: msaa,
                format: DEPTH_FORMAT,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                ..desc
            });
            let texture_id = match &self.targets {
                Some(t) => {
                    egui_renderer.update_egui_texture_from_wgpu_texture(device, &color_view, wgpu::FilterMode::Linear, t.texture_id);
                    t.texture_id
                }
                None => egui_renderer.register_native_texture(device, &color_view, wgpu::FilterMode::Linear),
            };
            self.targets = Some(Targets {
                size,
                msaa,
                color_view,
                msaa_view,
                depth_view: depth.create_view(&Default::default()),
                texture_id,
            });
            self.last.clear();
        }
        let t = self.targets.as_ref().unwrap();
        let u = Uniforms {
            view_proj: cam.view_proj(size.0 as f32 / size.1 as f32).to_cols_array_2d(),
            eye: cam.eye().extend(1.0).to_array(),
        };
        // Stessa camera e stessa geometria del fotogramma prima: la texture è già giusta
        let lit_b: &[u8] = bytemuck::cast_slice(lit);
        let add_b: &[u8] = bytemuck::cast_slice(add);
        let key_len = std::mem::size_of::<Uniforms>() + 16 + lit_b.len() + add_b.len();
        if self.last.len() == key_len {
            let (a, rest) = self.last.split_at(std::mem::size_of::<Uniforms>());
            let (n, rest) = rest.split_at(16);
            let (l, d) = rest.split_at(lit_b.len());
            if a == bytemuck::bytes_of(&u) && n == [lit.len() as u64, add.len() as u64].map(u64::to_le_bytes).concat() && l == lit_b && d == add_b {
                return t.texture_id;
            }
        }
        self.last.clear();
        self.last.extend_from_slice(bytemuck::bytes_of(&u));
        self.last.extend_from_slice(&(lit.len() as u64).to_le_bytes());
        self.last.extend_from_slice(&(add.len() as u64).to_le_bytes());
        self.last.extend_from_slice(lit_b);
        self.last.extend_from_slice(add_b);
        queue.write_buffer(&self.uniform_buf, 0, bytemuck::bytes_of(&u));
        Self::upload(device, queue, &mut self.vbuf_lit, lit);
        Self::upload(device, queue, &mut self.vbuf_add, add);

        let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("palco") });
        {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("palco"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: t.msaa_view.as_ref().unwrap_or(&t.color_view),
                    resolve_target: t.msaa_view.as_ref().map(|_| &t.color_view),
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color { r: 0.004, g: 0.004, b: 0.007, a: 1.0 }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &t.depth_view,
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Discard }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_bind_group(0, &self.bind_group, &[]);
            let (_, pipe_lit, pipe_add) = self.pipes.as_ref().unwrap();
            if !lit.is_empty() {
                pass.set_pipeline(pipe_lit);
                pass.set_vertex_buffer(0, self.vbuf_lit.as_ref().unwrap().0.slice(..));
                pass.draw(0..lit.len() as u32, 0..1);
            }
            if !add.is_empty() {
                pass.set_pipeline(pipe_add);
                pass.set_vertex_buffer(0, self.vbuf_add.as_ref().unwrap().0.slice(..));
                pass.draw(0..add.len() as u32, 0..1);
            }
        }
        queue.submit(Some(enc.finish()));
        t.texture_id
    }
}

/// Stato della vista 3D nell'interfaccia
pub struct View3D {
    renderer: Option<Renderer3D>,
    pub cam: OrbitCamera,
    cam_stage: [f32; 3],
    /// Foschia di sala per rendere visibili i fasci anche senza fumo
    pub haze: f32,
    /// Vertici riusati da un fotogramma all'altro
    lit: Vec<Vertex>,
    add: Vec<Vertex>,
    /// Millisecondi spesi nella vista 3D nell'ultimo fotogramma (geometria + invio alla scheda video)
    pub last_ms: f32,
    /// Dimensione in pixel dell'ultima vista disegnata (la prova delle prestazioni usa la stessa)
    last_px: Option<(u32, u32)>,
}

impl View3D {
    pub fn new(rs: Option<&egui_wgpu::RenderState>, stage: [f32; 3]) -> Self {
        Self {
            renderer: rs.map(|rs| Renderer3D::new(&rs.device)),
            cam: OrbitCamera::audience(stage),
            cam_stage: stage,
            haze: 0.35,
            lit: Vec::with_capacity(4096),
            add: Vec::with_capacity(8192),
            last_ms: 0.0,
            last_px: None,
        }
    }

    /// Prova delle prestazioni: disegna il palco `project` con la qualità `q` e la camera girata di `step`,
    /// aspetta che la scheda video finisca e restituisce i millisecondi impiegati.
    pub fn bench_frame(&mut self, rs: &egui_wgpu::RenderState, project: &crate::model::Project, dmx: &[u8], q: &crate::perf::Quality, step: usize) -> f32 {
        let Some(renderer) = &mut self.renderer else { return 0.0 };
        let t0 = std::time::Instant::now();
        let cam = OrbitCamera { yaw: step as f32 * 0.07 - 0.6, ..OrbitCamera::audience(project.stage) };
        let (w, h) = self.last_px.unwrap_or((1000, 560));
        let px = (((w as f32) * q.scale) as u32, ((h as f32) * q.scale) as u32);
        scene::build(project, dmx, step as f64 / 40.0, cam.eye(), None, self.haze, q.detail as usize, &mut self.lit, &mut self.add);
        {
            let mut er = rs.renderer.write();
            renderer.render(&rs.device, &rs.queue, &mut er, px, q.msaa, &cam, &self.lit, &self.add);
        }
        let _ = rs.device.poll(wgpu::Maintain::Wait);
        t0.elapsed().as_secs_f32() * 1000.0
    }

    pub fn available(&self) -> bool {
        self.renderer.is_some()
    }

    /// Disegna il palco. Restituisce l'indice della luce cliccata, se c'è.
    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        rs: Option<&egui_wgpu::RenderState>,
        project: &crate::model::Project,
        dmx: &[u8],
        time_s: f64,
        selected: Option<usize>,
        q: &crate::perf::Quality,
    ) -> Option<usize> {
        ui.horizontal(|ui| {
            ui.label("Camera:");
            let st = project.stage;
            if ui.button("Pubblico").clicked() {
                self.cam = OrbitCamera::audience(st);
            }
            if ui.button("Dall'alto").clicked() {
                self.cam = OrbitCamera { pitch: 1.35, yaw: 0.0, ..OrbitCamera::audience(st) };
            }
            if ui.button("Lato").clicked() {
                self.cam = OrbitCamera { yaw: 1.35, pitch: 0.2, ..OrbitCamera::audience(st) };
            }
            if ui.button("Regia").clicked() {
                self.cam = OrbitCamera { yaw: 0.35, pitch: 0.32, dist: st[0].max(st[2]) * 2.0 + 4.0, ..OrbitCamera::audience(st) };
            }
            ui.add(egui::Slider::new(&mut self.haze, 0.0..=1.5).show_value(false).text("Foschia"));
            ui.small("trascina: ruota · tasto destro/centrale: sposta · rotella: zoom");
        });
        if self.cam_stage != project.stage {
            self.cam_stage = project.stage;
        }
        let avail = ui.available_size();
        let (resp, painter) = ui.allocate_painter(avail, Sense::click_and_drag());
        let rect = resp.rect;
        let (Some(renderer), Some(rs)) = (&mut self.renderer, rs) else {
            painter.rect_filled(rect, 0.0, Color32::from_gray(20));
            painter.text(rect.center(), Align2::CENTER_CENTER, "Vista 3D non disponibile su questa scheda video: usa le viste 2D", FontId::proportional(14.0), Color32::LIGHT_GRAY);
            return None;
        };

        // Comandi della camera
        if resp.dragged_by(egui::PointerButton::Primary) {
            let d = resp.drag_delta();
            self.cam.yaw -= d.x * 0.008;
            self.cam.pitch = (self.cam.pitch + d.y * 0.006).clamp(-0.1, 1.5);
        }
        if resp.dragged_by(egui::PointerButton::Secondary) || resp.dragged_by(egui::PointerButton::Middle) {
            let d = resp.drag_delta();
            let eye = self.cam.eye();
            let fwd = (self.cam.target - eye).normalize();
            let right = fwd.cross(Vec3::Y).normalize();
            let up = right.cross(fwd);
            let k = self.cam.dist * 0.0018;
            self.cam.target += (-right * d.x + up * d.y) * k;
        }
        if resp.hovered() {
            let scroll = ui.input(|i| i.smooth_scroll_delta.y);
            if scroll != 0.0 {
                self.cam.dist = (self.cam.dist * (-scroll * 0.0015).exp()).clamp(1.0, 120.0);
            }
        }

        let t0 = std::time::Instant::now();
        scene::build(project, dmx, time_s, self.cam.eye(), selected, self.haze, q.detail as usize, &mut self.lit, &mut self.add);
        let ppp = ui.ctx().pixels_per_point();
        let full = ((rect.width() * ppp).round() as u32, (rect.height() * ppp).round() as u32);
        self.last_px = Some(full);
        // Risoluzione ridotta: meno pixel da calcolare, l'immagine viene poi allargata
        let px = (((full.0 as f32) * q.scale).round() as u32, ((full.1 as f32) * q.scale).round() as u32);
        let tex = {
            let mut er = rs.renderer.write();
            renderer.render(&rs.device, &rs.queue, &mut er, px, q.msaa, &self.cam, &self.lit, &self.add)
        };
        self.last_ms = t0.elapsed().as_secs_f32() * 1000.0;
        painter.image(tex, rect, egui::Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);

        // Nomi delle luci e selezione col clic
        let vp = self.cam.view_proj(rect.width() / rect.height());
        let to_screen = |p: Vec3| -> Option<egui::Pos2> {
            let c = vp * p.extend(1.0);
            if c.w <= 0.01 {
                return None;
            }
            let n = c.truncate() / c.w;
            Some(pos2(rect.left() + (n.x * 0.5 + 0.5) * rect.width(), rect.top() + (0.5 - n.y * 0.5) * rect.height()))
        };
        let mut hit = None;
        let click = if resp.clicked() { resp.interact_pointer_pos() } else { None };
        let mut best = 14.0;
        for (i, f) in project.fixtures.iter().enumerate() {
            let Some(s) = to_screen(Vec3::from(f.pos)) else { continue };
            if !rect.contains(s) {
                continue;
            }
            let col = if selected == Some(i) { Color32::WHITE } else { Color32::from_gray(170) };
            painter.text(s + vec2(0.0, -14.0), Align2::CENTER_BOTTOM, &f.name, FontId::proportional(11.0), col);
            if selected == Some(i) {
                painter.circle_stroke(s, 10.0, Stroke::new(1.5_f32, Color32::WHITE));
            }
            if let Some(c) = click {
                let d = c.distance(s);
                if d < best {
                    best = d;
                    hit = Some(i);
                }
            }
        }
        hit
    }
}
