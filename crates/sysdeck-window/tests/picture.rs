//! Draws a sample screen without a window and saves it, to look at. Needs a GPU, so it is run
//! by hand: `cargo test -p sysdeck-window --test picture -- --ignored`.

use std::{io::Write, num::NonZeroU16};

use sysdeck_window::{grid, render::Renderer};

const WIDTH: u32 = 640;
const HEIGHT: u32 = 200;

fn crc(bytes: &[u8]) -> u32 {
    !bytes.iter().fold(!0_u32, |crc, byte| {
        (0..8).fold(crc ^ u32::from(*byte), |c, _| {
            (c >> 1) ^ (0xedb8_8320 & (0_u32.wrapping_sub(c & 1)))
        })
    })
}

fn chunk(out: &mut Vec<u8>, name: &[u8; 4], data: &[u8]) {
    out.extend((data.len() as u32).to_be_bytes());
    let body = [&name[..], data].concat();
    out.extend(&body);
    out.extend(crc(&body).to_be_bytes());
}

/// A PNG with its data stored without compression.
fn png(rgba: &[u8]) -> Vec<u8> {
    let rows: Vec<u8> = rgba
        .chunks(WIDTH as usize * 4)
        .flat_map(|row| [&[0][..], row].concat())
        .collect();
    let mut zlib = vec![0x78, 0x01];
    let blocks: Vec<_> = rows.chunks(0xffff).collect();
    for (at, block) in blocks.iter().enumerate() {
        zlib.push(u8::from(at + 1 == blocks.len()));
        let length = block.len() as u16;
        zlib.extend(length.to_le_bytes());
        zlib.extend((!length).to_le_bytes());
        zlib.extend(*block);
    }
    let (a, b) = rows.iter().fold((1_u32, 0_u32), |(a, b), byte| {
        let a = (a + u32::from(*byte)) % 65_521;
        (a, (b + a) % 65_521)
    });
    zlib.extend(((b << 16) | a).to_be_bytes());
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let header = [
        &WIDTH.to_be_bytes()[..],
        &HEIGHT.to_be_bytes(),
        &[8, 6, 0, 0, 0],
    ]
    .concat();
    chunk(&mut out, b"IHDR", &header);
    chunk(&mut out, b"IDAT", &zlib);
    chunk(&mut out, b"IEND", &[]);
    out
}

#[test]
#[ignore = "needs a GPU"]
fn a_screen_is_drawn_to_a_picture() {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let adapter =
        pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default()))
            .expect("a GPU");
    let (device, queue) =
        pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default())).unwrap();
    let format = wgpu::TextureFormat::Rgba8UnormSrgb;
    let mut renderer = Renderer::new(&device, &queue, format, 18.0);

    let mut parser =
        vt100::Parser::new(NonZeroU16::new(8).unwrap(), NonZeroU16::new(56).unwrap(), 0);
    parser.process(
        "\x1b[1msysdeck\x1b[0m  window  \u{f132} \u{f233} \u{f04b}\r\n\
         \x1b[38;2;137;180;250m┌──────────────┬───────────┐\x1b[0m\r\n\
         \x1b[38;2;137;180;250m│\x1b[0m \x1b[7m Firewall   \x1b[0m \x1b[38;2;137;180;250m│\x1b[0m áéíóú ñ ¿? \x1b[38;2;137;180;250m\r\n\
         └──────────────┴───────────┘\x1b[0m\r\n\
         \x1b[41m red \x1b[42m green \x1b[44m blue \x1b[0m \x1b[3mitalic\x1b[0m \x1b[4munder\x1b[0m\r\n\
         wide: 世界  bars: ▁▂▃▄▅▆▇█\r\n$ "
            .as_bytes(),
    );

    let size = wgpu::Extent3d {
        width: WIDTH,
        height: HEIGHT,
        depth_or_array_layers: 1,
    };
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    let mut kept = grid::Grid::default();
    let rows = kept.update(parser.screen());
    renderer
        .draw(
            &device,
            &queue,
            &view,
            (WIDTH, HEIGHT),
            rows,
            grid::cursor(parser.screen()),
        )
        .unwrap();

    // WIDTH * 4 is already a multiple of the 256 the copy wants.
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: u64::from(WIDTH * HEIGHT * 4),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    encoder.copy_texture_to_buffer(
        texture.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(WIDTH * 4),
                rows_per_image: Some(HEIGHT),
            },
        },
        size,
    );
    queue.submit(Some(encoder.finish()));
    buffer
        .slice(..)
        .map_async(wgpu::MapMode::Read, |result| result.unwrap());
    device
        .poll(wgpu::PollType::wait_indefinitely())
        .expect("the GPU finishes");
    let pixels = buffer.slice(..).get_mapped_range().unwrap().to_vec();

    let path = std::env::var("PICTURE").unwrap_or_else(|_| "/tmp/sysdeck-window.png".into());
    std::fs::File::create(&path)
        .unwrap()
        .write_all(&png(&pixels))
        .unwrap();
    println!("saved {path} with {}", adapter.get_info().name);
}
