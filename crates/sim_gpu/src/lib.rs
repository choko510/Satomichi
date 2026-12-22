//! 土の計算のGPU版。
//!
//! `sim_core` と同じ整数の式を WGSL で書いたもの。CPU版と1単位の違いもないことを、
//! テストで（つながっているすべてのGPUについて）確かめる。

use sim_core::{Shape, Terrain, soil};
use wgpu::util::DeviceExt;

/// 計算に使うGPU。
pub struct Gpu {
    pub name: String,
    device: wgpu::Device,
    queue: wgpu::Queue,
}

fn instance() -> wgpu::Instance {
    wgpu::Instance::new(wgpu::InstanceDescriptor {
        backends: wgpu::Backends::from_env().unwrap_or(wgpu::Backends::VULKAN | wgpu::Backends::DX12),
        ..wgpu::InstanceDescriptor::new_without_display_handle()
    })
}

/// 使えるGPUの一覧。同じGPUがVulkanとDX12の両方で見えるときは、両方を返す。
pub fn adapters() -> Vec<wgpu::Adapter> {
    pollster::block_on(instance().enumerate_adapters(wgpu::Backends::all()))
        .into_iter()
        .filter(|a| a.get_info().device_type != wgpu::DeviceType::Cpu)
        .collect()
}

impl Gpu {
    /// `WGPU_ADAPTER_NAME` があれば名前の一部が合うGPUを、なければ外付けGPUを選ぶ。
    pub fn pick() -> Option<Gpu> {
        let want = std::env::var("WGPU_ADAPTER_NAME").ok().map(|s| s.to_lowercase());
        let mut list = adapters();
        list.sort_by_key(|a| a.get_info().device_type != wgpu::DeviceType::DiscreteGpu);
        let a = match want {
            Some(w) => list.into_iter().find(|a| a.get_info().name.to_lowercase().contains(&w))?,
            None => list.into_iter().next()?,
        };
        Some(Gpu::open(&a))
    }

    pub fn open(adapter: &wgpu::Adapter) -> Gpu {
        let info = adapter.get_info();
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("sim_gpu"),
            required_limits: adapter.limits(),
            ..Default::default()
        }))
        .expect("GPUを開けません");
        Gpu { name: format!("{} ({:?})", info.name, info.backend), device, queue }
    }

    fn storage<T: bytemuck::Pod>(&self, data: &[T], usage: wgpu::BufferUsages) -> wgpu::Buffer {
        self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: None,
            contents: bytemuck::cast_slice(data),
            usage,
        })
    }

    fn pipeline(
        &self,
        module: &wgpu::ShaderModule,
        layout: &wgpu::PipelineLayout,
        entry: &str,
    ) -> wgpu::ComputePipeline {
        self.device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some(entry),
            layout: Some(layout),
            module,
            entry_point: Some(entry),
            compilation_options: Default::default(),
            cache: None,
        })
    }

    /// 結果を取り出す。テストと道具のためのもので、ゲーム中は使わない（待って止まるため）。
    fn read<T: bytemuck::Pod>(&self, buf: &wgpu::Buffer) -> Vec<T> {
        let staging = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: buf.size(),
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mut enc = self.device.create_command_encoder(&Default::default());
        enc.copy_buffer_to_buffer(buf, 0, &staging, 0, buf.size());
        self.queue.submit([enc.finish()]);
        staging.slice(..).map_async(wgpu::MapMode::Read, |r| r.expect("読み戻し"));
        self.device.poll(wgpu::PollType::wait_indefinitely()).expect("GPUの待機");
        bytemuck::cast_slice(&staging.slice(..).get_mapped_range().expect("読み戻し")).to_vec()
    }

    fn layout(&self, kinds: &[Option<bool>]) -> wgpu::BindGroupLayout {
        let entries: Vec<_> = kinds
            .iter()
            .enumerate()
            .map(|(i, k)| wgpu::BindGroupLayoutEntry {
                binding: i as u32,
                visibility: wgpu::ShaderStages::COMPUTE,
                ty: wgpu::BindingType::Buffer {
                    ty: match k {
                        None => wgpu::BufferBindingType::Uniform,
                        Some(read_only) => wgpu::BufferBindingType::Storage { read_only: *read_only },
                    },
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            })
            .collect();
        self.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: None, entries: &entries })
    }

    fn bind(&self, layout: &wgpu::BindGroupLayout, bufs: &[&wgpu::Buffer]) -> wgpu::BindGroup {
        let entries: Vec<_> = bufs
            .iter()
            .enumerate()
            .map(|(i, b)| wgpu::BindGroupEntry { binding: i as u32, resource: b.as_entire_binding() })
            .collect();
        self.device.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout, entries: &entries })
    }
}

/// GPUに置いた地形。
pub struct GpuTerrain<'g> {
    gpu: &'g Gpu,
    size: u32,
    soil: wgpu::Buffer,
    meta: wgpu::Buffer,
    group: wgpu::BindGroup,
    passes: [wgpu::ComputePipeline; 3],
}

impl<'g> GpuTerrain<'g> {
    pub fn new(gpu: &'g Gpu, t: &Terrain) -> Self {
        use wgpu::BufferUsages as U;
        let n = t.size * t.size;
        let params = gpu.storage(&[t.size as u32, 0, 0, 0], U::UNIFORM);
        let bedrock = gpu.storage(&t.bedrock, U::STORAGE);
        let soil = gpu.storage(&t.soil, U::STORAGE | U::COPY_SRC);
        let meta = gpu.storage(&t.meta, U::STORAGE | U::COPY_SRC);
        let flows = gpu.storage(&vec![0u32; n * 8], U::STORAGE);
        let next = gpu.storage(&vec![0u32; n], U::STORAGE);
        let table: Vec<i32> = soil::REPOSE.iter().chain(&soil::REPOSE_DIAG).copied().collect();
        let table = gpu.storage(&table, U::STORAGE);
        let rw = Some(false);
        let layout = gpu.layout(&[None, Some(true), rw, rw, rw, rw, Some(true)]);
        let group = gpu.bind(&layout, &[&params, &bedrock, &soil, &meta, &flows, &next, &table]);
        let pl = gpu.device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[Some(&layout)],
            ..Default::default()
        });
        let module = gpu.device.create_shader_module(wgpu::include_wgsl!("flow.wgsl"));
        let passes = ["compute_flow", "apply_flow", "commit_meta"].map(|e| gpu.pipeline(&module, &pl, e));
        Self { gpu, size: t.size as u32, soil, meta, group, passes }
    }

    /// 流れを `times` 回計算する。CPU版の `flow::step` を同じ回数だけ呼ぶのと同じ結果になる。
    pub fn step(&self, times: u32) {
        let mut enc = self.gpu.device.create_command_encoder(&Default::default());
        {
            let mut pass = enc.begin_compute_pass(&Default::default());
            pass.set_bind_group(0, &self.group, &[]);
            let n = self.size.div_ceil(8);
            for _ in 0..times {
                for p in &self.passes {
                    pass.set_pipeline(p);
                    pass.dispatch_workgroups(n, n, 1);
                }
            }
        }
        self.gpu.queue.submit([enc.finish()]);
    }

    pub fn read(&self) -> (Vec<u32>, Vec<u32>) {
        (self.gpu.read(&self.soil), self.gpu.read(&self.meta))
    }

    /// 計算が終わるまで待つ（計測用）。
    pub fn wait(&self) {
        self.gpu.device.poll(wgpu::PollType::wait_indefinitely()).expect("GPUの待機");
    }
}

/// 工具の形を距離の配列へ反映する。`origin` から1辺 `n` マスの範囲。
pub fn carve(gpu: &Gpu, shape: &Shape, origin: [i32; 3], n: u32, dist: &[i32]) -> Vec<i32> {
    use wgpu::BufferUsages as U;
    let v = |a: [i32; 3], w: i32| [a[0], a[1], a[2], w];
    let tool = [
        v(shape.center, 0),
        v(shape.ax.map(i32::from), 0),
        v(shape.ay(), 0),
        v(shape.az.map(i32::from), 0),
        v(shape.half.map(i32::from), shape.round as i32),
        v(origin, n as i32),
    ];
    let params = gpu.storage(&tool, U::UNIFORM);
    let buf = gpu.storage(dist, U::STORAGE | U::COPY_SRC);
    let layout = gpu.layout(&[None, Some(false)]);
    let group = gpu.bind(&layout, &[&params, &buf]);
    let pl = gpu.device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: None,
        bind_group_layouts: &[Some(&layout)],
        ..Default::default()
    });
    let module = gpu.device.create_shader_module(wgpu::include_wgsl!("sdf.wgsl"));
    let p = gpu.pipeline(&module, &pl, "carve");
    let mut enc = gpu.device.create_command_encoder(&Default::default());
    {
        let mut pass = enc.begin_compute_pass(&Default::default());
        pass.set_bind_group(0, &group, &[]);
        pass.set_pipeline(&p);
        let g = n.div_ceil(4);
        pass.dispatch_workgroups(g, g, g);
    }
    gpu.queue.submit([enc.finish()]);
    gpu.read(&buf)
}
