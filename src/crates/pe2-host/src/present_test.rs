//! Optional offscreen smoke test. No surface, window, or program data.
use wgpu::*;

#[test]
fn scene_on_vulkan() {
    if std::env::var_os("PE2_TEST_VULKAN").is_none() {
        return;
    }
    let mut options = InstanceDescriptor::new_without_display_handle();
    options.backends = Backends::VULKAN;
    let instance = Instance::new(options);
    let adapter = pollster::block_on(instance.request_adapter(&Default::default())).unwrap();
    println!("offscreen: {}", adapter.get_info().name);
    let (device, queue) = pollster::block_on(adapter.request_device(&DeviceDescriptor::default())).unwrap();
    let shader = device
        .create_shader_module(ShaderModuleDescriptor { label: None, source: ShaderSource::Wgsl(super::SHADER.into()) });
    let format = TextureFormat::Rgba8Unorm;
    let pipeline = device.create_render_pipeline(&RenderPipelineDescriptor {
        label: None,
        layout: None,
        vertex: VertexState {
            module: &shader,
            entry_point: Some("vs"),
            buffers: &[],
            compilation_options: Default::default(),
        },
        fragment: Some(FragmentState {
            module: &shader,
            entry_point: Some("fs"),
            targets: &[Some(format.into())],
            compilation_options: Default::default(),
        }),
        primitive: Default::default(),
        depth_stencil: None,
        multisample: Default::default(),
        multiview_mask: None,
        cache: None,
    });
    for real in [false, true] {
        let (width, height) = if real { (960u32, 720u32) } else { (64, 64) };
        let size = Extent3d { width, height, depth_or_array_layers: 1 };
        let texture = |usage| {
            device.create_texture(&TextureDescriptor {
                label: None,
                size,
                mip_level_count: 1,
                sample_count: 1,
                dimension: TextureDimension::D2,
                format,
                usage,
                view_formats: &[],
            })
        };
        let src = texture(TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST);
        let dst = texture(TextureUsages::RENDER_ATTACHMENT | TextureUsages::COPY_SRC);
        let layout = TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(4 * width), rows_per_image: Some(height) };
        let mut data = vec![0u8; 64 * 64 * 4];
        for (i, p) in data.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let v = match i % 64 {
                0..=19 => 0,
                20..=36 => 255,
                _ => 128,
            };
            p.copy_from_slice(&[v, v, v, 255]);
        }
        if real {
            let Ok(path) = std::env::var("PE2_TEST_WEATHER") else { continue };
            let pic = crate::mods::read_png(std::path::Path::new(&path), false).unwrap();
            data = crate::mods::resize(&pic, width, height);
        }
        let original = data.clone();
        let clean = texture(TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST);
        queue.write_texture(clean.as_image_copy(), &data, layout, size);
        if real {
            for y in 220..265 {
                for x in 380..415 {
                    let i = (y * 960 + x) * 4;
                    data[i..i + 4].copy_from_slice(&[252, 4, 83, 255]);
                }
            }
        }
        queue.write_texture(src.as_image_copy(), &data, layout, size);
        let sampler = device.create_sampler(&SamplerDescriptor {
            mag_filter: FilterMode::Linear,
            min_filter: FilterMode::Linear,
            ..Default::default()
        });
        let uniform = device.create_buffer(&BufferDescriptor {
            label: None,
            size: 32,
            usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bind = device.create_bind_group(&BindGroupDescriptor {
            label: None,
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[
                BindGroupEntry {
                    binding: 0,
                    resource: BindingResource::TextureView(&src.create_view(&Default::default())),
                },
                BindGroupEntry { binding: 1, resource: BindingResource::Sampler(&sampler) },
                BindGroupEntry { binding: 2, resource: uniform.as_entire_binding() },
                BindGroupEntry {
                    binding: 3,
                    resource: BindingResource::TextureView(&clean.create_view(&Default::default())),
                },
            ],
        });
        let view = dst.create_view(&Default::default());
        let run = |mode: f32, time: f32, live: f32| {
            queue.write_buffer(
                &uniform,
                0,
                &[240., mode, width as f32, height as f32, time, live, 0., 0.].map(f32::to_le_bytes).concat(),
            );
            let out = device.create_buffer(&BufferDescriptor {
                label: None,
                size: u64::from(width * height * 4),
                usage: BufferUsages::COPY_DST | BufferUsages::MAP_READ,
                mapped_at_creation: false,
            });
            let mut encoder = device.create_command_encoder(&Default::default());
            {
                let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
                    color_attachments: &[Some(RenderPassColorAttachment {
                        view: &view,
                        depth_slice: None,
                        resolve_target: None,
                        ops: Operations { load: LoadOp::Clear(Color::BLACK), store: StoreOp::Store },
                    })],
                    ..Default::default()
                });
                pass.set_pipeline(&pipeline);
                pass.set_bind_group(0, &bind, &[]);
                pass.draw(0..3, 0..1);
            }
            let copy = super::capture::Readback::encode(&device, &mut encoder, &dst);
            encoder.copy_texture_to_buffer(dst.as_image_copy(), TexelCopyBufferInfo { buffer: &out, layout }, size);
            queue.submit([encoder.finish()]);
            out.map_async(MapMode::Read, .., |result| result.unwrap());
            device
                .poll(PollType::Wait { submission_index: None, timeout: Some(std::time::Duration::from_secs(15)) })
                .unwrap();
            let mapped = out.get_mapped_range(..).unwrap();
            let mut rgb = Vec::new();
            assert_eq!(copy.read(&device, &mut rgb), Some((width as usize, height as usize)));
            assert!(mapped.as_chunks::<4>().0.iter().zip(&rgb).all(|(p, v)| p[..3] == v.to_be_bytes()[1..]));
            if real && live == 1. && time == 4. {
                let path = std::env::temp_dir().join(format!("final-frame-{}.png", std::process::id()));
                crate::video::write_png(&path, width as usize, height as usize, &rgb).unwrap();
                let png = crate::mods::read_png(&path, false).unwrap();
                assert_eq!((png.width, png.height), (width, height));
                assert_eq!(png.rgba.as_slice(), &mapped[..]);
                std::fs::remove_file(path).unwrap();
            }
            mapped.to_vec()
        };
        if real {
            let a = run(0., 0., 1.);
            let b = run(0., 4., 1.);
            let changed = |x: usize, y: usize, w: usize, h: usize| {
                (y..y + h)
                    .map(|j| {
                        (x..x + w)
                            .filter(|i| {
                                let k = (j * 960 + i) * 4;
                                a[k..k + 3] != b[k..k + 3]
                            })
                            .count()
                    })
                    .sum::<usize>()
            };
            let sky = changed(310, 130, 190, 70);
            let grains = changed(240, 490, 350, 160);
            println!("clouds: {sky}/13300, isolated grains: {grains}/56000");
            assert!(sky > 5);
            assert!((1..1120).contains(&grains));
            assert_eq!(changed(803, 488, 60, 28), 0);
            assert_eq!(changed(0, 300, 960, 124), 0);
            assert_eq!(changed(385, 225, 25, 30), 0);
            assert_eq!(changed(720, 110, 180, 240), 0);
            assert_eq!(changed(61, 63, 220, 50), 0);
            if let Ok(path) = std::env::var("PE2_WEATHER_PREVIEW") {
                use std::io::Write;
                let mut file = std::fs::File::create(path).unwrap();
                queue.write_texture(src.as_image_copy(), &original, layout, size);
                for frame in 0..144 {
                    file.write_all(&run(0., frame as f32 / 24., 1.)).unwrap();
                }
            }
            continue;
        }
        let samples = |frame: Vec<u8>| [5, 19, 28, 50].map(|x: usize| frame[32 * 256 + 4 * x]);
        let before = samples(run(2., 0., 0.));
        let after = samples(run(6., 0., 0.));
        assert_eq!(run(2., 0., 0.), run(2., 12., 0.));
        let first = run(2., 0., 1.);
        let later = run(2., 7., 1.);
        assert_eq!(&first[27 * 256..37 * 256], &later[27 * 256..37 * 256]);
        assert_eq!(&first[..256], &later[..256]);
        println!("black, edge, white, grey: {before:?} -> {after:?}");
        assert_eq!(after[0], 0);
        assert_eq!(after[2], 255);
        assert!(after[1] > before[1]);
        assert!((128..=132).contains(&after[3]));
    }
}
