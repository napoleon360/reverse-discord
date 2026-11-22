pub const HEADER_LEN: usize = 16;
pub const VIDEO_KIND: u8 = 1;
pub const AUDIO_KIND: u8 = 2;
pub const I420_FORMAT: u8 = 1;
pub const MIN_SIDE: u32 = 16;
pub const MAX_SIDE: u32 = 4096;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Size {
    pub width: u32,
    pub height: u32,
}

pub fn even(value: u32) -> u32 {
    (value & !1).max(2)
}

pub fn fit(source: Size, bounds: Size) -> Size {
    if source.width == 0 || source.height == 0 {
        return Size {
            width: even(bounds.width.min(MAX_SIDE)),
            height: even(bounds.height.min(MAX_SIDE)),
        };
    }
    let box_width = bounds.width.clamp(MIN_SIDE, MAX_SIDE) as u64;
    let box_height = bounds.height.clamp(MIN_SIDE, MAX_SIDE) as u64;
    let width = source.width as u64;
    let height = source.height as u64;
    let (fitted_width, fitted_height) = if width <= box_width && height <= box_height {
        (width, height)
    } else if width * box_height > height * box_width {
        (box_width, (height * box_width / width).max(1))
    } else {
        ((width * box_height / height).max(1), box_height)
    };
    Size {
        width: even(fitted_width as u32),
        height: even(fitted_height as u32),
    }
}

pub fn i420_len(size: Size) -> usize {
    let luma = size.width as usize * size.height as usize;
    luma + luma / 2
}

fn luma(blue: i32, green: i32, red: i32) -> u8 {
    (((47 * red + 157 * green + 16 * blue + 128) >> 8) + 16).clamp(16, 235) as u8
}

fn chroma_blue(blue: i32, green: i32, red: i32) -> u8 {
    (((-26 * red - 86 * green + 112 * blue + 128) >> 8) + 128).clamp(16, 240) as u8
}

fn chroma_red(blue: i32, green: i32, red: i32) -> u8 {
    (((112 * red - 102 * green - 10 * blue + 128) >> 8) + 128).clamp(16, 240) as u8
}

fn write_header(
    out: &mut Vec<u8>,
    kind: u8,
    detail: u8,
    first: u16,
    second: u16,
    timestamp_us: u64,
) {
    out.push(kind);
    out.push(detail);
    out.extend_from_slice(&first.to_le_bytes());
    out.extend_from_slice(&second.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&timestamp_us.to_le_bytes());
}

pub fn encode_video(bgra: &[u8], size: Size, stride: usize, timestamp_us: u64, out: &mut Vec<u8>) {
    let width = size.width as usize;
    let height = size.height as usize;
    out.clear();
    out.reserve(HEADER_LEN + i420_len(size));
    write_header(
        out,
        VIDEO_KIND,
        I420_FORMAT,
        size.width as u16,
        size.height as u16,
        timestamp_us,
    );
    for row in 0..height {
        let line = &bgra[row * stride..row * stride + width * 4];
        out.extend(line.as_chunks::<4>().0.iter().map(|pixel| {
            luma(
                i32::from(pixel[0]),
                i32::from(pixel[1]),
                i32::from(pixel[2]),
            )
        }));
    }
    let half_width = width / 2;
    let half_height = height / 2;
    let mut averages = Vec::with_capacity(half_width * half_height);
    for row in 0..half_height {
        let top = &bgra[2 * row * stride..];
        let bottom = &bgra[(2 * row + 1) * stride..];
        for column in 0..half_width {
            let at = column * 8;
            let mut sums = [0i32; 3];
            for pixel in [
                &top[at..at + 4],
                &top[at + 4..at + 8],
                &bottom[at..at + 4],
                &bottom[at + 4..at + 8],
            ] {
                sums[0] += i32::from(pixel[0]);
                sums[1] += i32::from(pixel[1]);
                sums[2] += i32::from(pixel[2]);
            }
            averages.push([(sums[0] + 2) >> 2, (sums[1] + 2) >> 2, (sums[2] + 2) >> 2]);
        }
    }
    out.extend(
        averages
            .iter()
            .map(|[blue, green, red]| chroma_blue(*blue, *green, *red)),
    );
    out.extend(
        averages
            .iter()
            .map(|[blue, green, red]| chroma_red(*blue, *green, *red)),
    );
}

pub fn encode_audio(
    samples: &[f32],
    channels: u16,
    sample_rate: u32,
    timestamp_us: u64,
) -> Vec<u8> {
    let mut out = Vec::with_capacity(HEADER_LEN + samples.len() * 4);
    out.push(AUDIO_KIND);
    out.push(channels.min(u16::from(u8::MAX)) as u8);
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&sample_rate.to_le_bytes());
    out.extend_from_slice(&timestamp_us.to_le_bytes());
    for sample in samples {
        out.extend_from_slice(&sample.to_le_bytes());
    }
    out
}
