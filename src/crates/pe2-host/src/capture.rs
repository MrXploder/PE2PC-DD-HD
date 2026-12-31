//! Copy only requested frames. GPU waits and PNG compression run on the caller's
//! worker, never in the window event loop.
use std::sync::{Mutex, mpsc};
use std::time::Duration;
use wgpu::*;

pub(super) type Ticket = std::sync::Arc<mpsc::Sender<Readback>>;
static REQUESTS: Mutex<Vec<Ticket>> = Mutex::new(Vec::new());

pub(super) fn pending() -> Vec<Ticket> {
    std::mem::take(&mut *REQUESTS.lock().unwrap())
}

pub(crate) fn snapshot(frame: &mut Vec<u32>) -> Option<(usize, usize)> {
    let gfx = crate::gfx::get()?;
    let (tx, rx) = mpsc::channel();
    let tx = std::sync::Arc::new(tx);
    REQUESTS.lock().unwrap().push(tx.clone());
    let Ok(copy) = rx.recv_timeout(Duration::from_secs(5)) else {
        REQUESTS.lock().unwrap().retain(|s| !std::sync::Arc::ptr_eq(s, &tx));
        eprintln!("pe2: no presented frame for capture");
        return None;
    };
    copy.read(&gfx.device, frame)
}

pub(super) struct Readback {
    buffer: Buffer,
    width: u32,
    height: u32,
    stride: u32,
    bgra: bool,
}
impl Readback {
    pub(super) fn encode(device: &Device, encoder: &mut CommandEncoder, source: &Texture) -> Self {
        let (width, height) = (source.width(), source.height());
        let stride = (width * 4).next_multiple_of(COPY_BYTES_PER_ROW_ALIGNMENT);
        let buffer = device.create_buffer(&BufferDescriptor {
            label: Some("presented screenshot"),
            size: u64::from(stride) * u64::from(height),
            usage: BufferUsages::COPY_DST | BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        encoder.copy_texture_to_buffer(
            source.as_image_copy(),
            TexelCopyBufferInfo {
                buffer: &buffer,
                layout: TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(stride), rows_per_image: Some(height) },
            },
            source.size(),
        );
        let bgra = matches!(source.format(), TextureFormat::Bgra8Unorm | TextureFormat::Bgra8UnormSrgb);
        Self { buffer, width, height, stride, bgra }
    }
    pub(super) fn read(self, device: &Device, frame: &mut Vec<u32>) -> Option<(usize, usize)> {
        let (tx, rx) = mpsc::channel();
        self.buffer.map_async(MapMode::Read, .., move |r| {
            let _ = tx.send(r);
        });
        device.poll(PollType::Wait { submission_index: None, timeout: Some(Duration::from_secs(10)) }).ok()?;
        rx.recv_timeout(Duration::from_secs(1)).ok()?.ok()?;
        let bytes = self.buffer.get_mapped_range(..).ok()?;
        unpack(&bytes, self.stride as usize, self.width as usize, self.bgra, frame);
        Some((self.width as usize, self.height as usize))
    }
}

fn unpack(bytes: &[u8], stride: usize, width: usize, bgra: bool, frame: &mut Vec<u32>) {
    frame.clear();
    for row in bytes.chunks_exact(stride) {
        frame.extend(row[..width * 4].as_chunks::<4>().0.iter().map(|&[a, g, b, _]| {
            let (r, b) = if bgra { (b, a) } else { (a, b) };
            u32::from_be_bytes([0, r, g, b])
        }));
    }
}
#[test]
fn screenshot_channels_and_row_padding() {
    let mut frame = vec![99];
    for (bgra, expected) in [(true, [0x30201, 0x60504]), (false, [0x10203, 0x40506])] {
        unpack(&[1, 2, 3, 255, 7, 7, 7, 7, 4, 5, 6, 0, 8, 8, 8, 8], 8, 1, bgra, &mut frame);
        assert_eq!(frame, expected);
    }
}
