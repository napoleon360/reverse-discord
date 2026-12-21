pub const HEADER_LEN: usize = 16;
pub const VIDEO_KIND: u8 = 1;
pub const AUDIO_KIND: u8 = 2;
pub const SHARED_VIDEO_KIND: u8 = 3;
pub const I420_FORMAT: u8 = 1;
pub const MIN_SIDE: u32 = 16;
pub const MAX_SIDE: u32 = 4096;
const WEIGHT_ONE: u32 = 256;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Size {
    pub width: u32,
    pub height: u32,
}

#[derive(Clone, Copy)]
pub struct Picture<'a> {
    pub pixels: &'a [u8],
    pub size: Size,
    pub stride: usize,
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

fn write_header(out: &mut [u8], kind: u8, detail: u8, first: u16, second: u16, timestamp_us: u64) {
    out[0] = kind;
    out[1] = detail;
    out[2..4].copy_from_slice(&first.to_le_bytes());
    out[4..6].copy_from_slice(&second.to_le_bytes());
    out[6..8].copy_from_slice(&0u16.to_le_bytes());
    out[8..16].copy_from_slice(&timestamp_us.to_le_bytes());
}

fn convert_pair(
    top: &[u8],
    bottom: &[u8],
    luma_top: &mut [u8],
    luma_bottom: &mut [u8],
    blue_row: &mut [u8],
    red_row: &mut [u8],
) {
    let blocks = top
        .as_chunks::<8>()
        .0
        .iter()
        .zip(bottom.as_chunks::<8>().0.iter())
        .zip(
            luma_top
                .as_chunks_mut::<2>()
                .0
                .iter_mut()
                .zip(luma_bottom.as_chunks_mut::<2>().0.iter_mut()),
        )
        .zip(blue_row.iter_mut().zip(red_row.iter_mut()));
    for (((upper, lower), (high, low)), (blue_out, red_out)) in blocks {
        let (b0, g0, r0) = (
            i32::from(upper[0]),
            i32::from(upper[1]),
            i32::from(upper[2]),
        );
        let (b1, g1, r1) = (
            i32::from(upper[4]),
            i32::from(upper[5]),
            i32::from(upper[6]),
        );
        let (b2, g2, r2) = (
            i32::from(lower[0]),
            i32::from(lower[1]),
            i32::from(lower[2]),
        );
        let (b3, g3, r3) = (
            i32::from(lower[4]),
            i32::from(lower[5]),
            i32::from(lower[6]),
        );
        high[0] = luma(b0, g0, r0);
        high[1] = luma(b1, g1, r1);
        low[0] = luma(b2, g2, r2);
        low[1] = luma(b3, g3, r3);
        let blue = (b0 + b1 + b2 + b3 + 2) >> 2;
        let green = (g0 + g1 + g2 + g3 + 2) >> 2;
        let red = (r0 + r1 + r2 + r3 + 2) >> 2;
        *blue_out = chroma_blue(blue, green, red);
        *red_out = chroma_red(blue, green, red);
    }
}

struct Planes<'a> {
    luma: &'a mut [u8],
    blue: &'a mut [u8],
    red: &'a mut [u8],
    width: usize,
}

impl Planes<'_> {
    fn rows(&mut self, pair: usize) -> (&mut [u8], &mut [u8], &mut [u8], &mut [u8]) {
        let width = self.width;
        let half = width / 2;
        let (luma_top, luma_bottom) =
            self.luma[2 * pair * width..(2 * pair + 2) * width].split_at_mut(width);
        let blue = &mut self.blue[pair * half..(pair + 1) * half];
        let red = &mut self.red[pair * half..(pair + 1) * half];
        (luma_top, luma_bottom, blue, red)
    }
}

pub fn frame_len(size: Size) -> usize {
    HEADER_LEN + i420_len(size)
}

pub fn video_header(size: Size, timestamp_us: u64) -> [u8; HEADER_LEN] {
    let mut header = [0u8; HEADER_LEN];
    write_header(
        &mut header,
        VIDEO_KIND,
        I420_FORMAT,
        size.width as u16,
        size.height as u16,
        timestamp_us,
    );
    header
}

pub fn shared_header(header: [u8; HEADER_LEN], slot: usize) -> [u8; HEADER_LEN] {
    let mut shared = header;
    shared[0] = SHARED_VIDEO_KIND;
    shared[6..8].copy_from_slice(&(slot as u16).to_le_bytes());
    shared
}

fn frame_buffer(out: &mut [u8], size: Size, timestamp_us: u64) -> Planes<'_> {
    out[..HEADER_LEN].copy_from_slice(&video_header(size, timestamp_us));
    let width = size.width as usize;
    let luma_len = width * size.height as usize;
    let (luma, chroma) = out[HEADER_LEN..frame_len(size)].split_at_mut(luma_len);
    let (blue, red) = chroma.split_at_mut(luma_len / 4);
    Planes {
        luma,
        blue,
        red,
        width,
    }
}

fn sized(out: &mut Vec<u8>, size: Size) -> &mut [u8] {
    let total = frame_len(size);
    if out.len() != total {
        out.clear();
        out.resize(total, 0);
    }
    out
}

pub fn encode_video(bgra: &[u8], size: Size, stride: usize, timestamp_us: u64, out: &mut Vec<u8>) {
    encode_video_into(bgra, size, stride, timestamp_us, sized(out, size));
}

pub fn encode_video_into(
    bgra: &[u8],
    size: Size,
    stride: usize,
    timestamp_us: u64,
    out: &mut [u8],
) {
    let width = size.width as usize;
    let mut planes = frame_buffer(out, size, timestamp_us);
    for pair in 0..size.height as usize / 2 {
        let top = &bgra[2 * pair * stride..2 * pair * stride + width * 4];
        let bottom = &bgra[(2 * pair + 1) * stride..(2 * pair + 1) * stride + width * 4];
        let (luma_top, luma_bottom, blue, red) = planes.rows(pair);
        convert_pair(top, bottom, luma_top, luma_bottom, blue, red);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Tap {
    first: usize,
    second: usize,
    weight: u32,
}

fn taps(source: u32, target: u32) -> Vec<Tap> {
    let last = source.saturating_sub(1) as u64;
    (0..u64::from(target))
        .map(|index| {
            let centre = ((2 * index + 1) * u64::from(source) * u64::from(WEIGHT_ONE))
                / (2 * u64::from(target));
            let position = centre.saturating_sub(u64::from(WEIGHT_ONE) / 2);
            let first = (position / u64::from(WEIGHT_ONE)).min(last);
            Tap {
                first: first as usize,
                second: (first + 1).min(last) as usize,
                weight: (position % u64::from(WEIGHT_ONE)) as u32,
            }
        })
        .collect()
}

#[derive(Default)]
pub struct Converter {
    plan: Option<(Size, Size)>,
    columns: Vec<Tap>,
    rows: Vec<Tap>,
    scratch: Vec<u8>,
    blended: Vec<u16>,
}

impl Converter {
    fn prepare(&mut self, source: Size, target: Size) {
        if self.plan == Some((source, target)) {
            return;
        }
        self.columns = taps(source.width, target.width);
        self.rows = taps(source.height, target.height);
        self.scratch.clear();
        self.scratch.resize(target.width as usize * 8, 0);
        self.blended.clear();
        self.blended.resize(source.width as usize * 4, 0);
        self.plan = Some((source, target));
    }

    fn resample_row(
        columns: &[Tap],
        picture: Picture<'_>,
        row: Tap,
        blended: &mut [u16],
        out: &mut [u8],
    ) {
        let span = blended.len();
        let upper = &picture.pixels[row.first * picture.stride..row.first * picture.stride + span];
        let lower =
            &picture.pixels[row.second * picture.stride..row.second * picture.stride + span];
        let keep = WEIGHT_ONE as u16 - row.weight as u16;
        let take = row.weight as u16;
        for ((mixed, high), low) in blended.iter_mut().zip(upper).zip(lower) {
            *mixed = u16::from(*high) * keep + u16::from(*low) * take;
        }
        let texels = blended.as_chunks::<4>().0;
        for (pixel, column) in out.as_chunks_mut::<4>().0.iter_mut().zip(columns) {
            let (Some(left), Some(right)) = (texels.get(column.first), texels.get(column.second))
            else {
                continue;
            };
            let keep = WEIGHT_ONE - column.weight;
            for channel in 0..3 {
                let mixed =
                    u32::from(left[channel]) * keep + u32::from(right[channel]) * column.weight;
                pixel[channel] = ((mixed + WEIGHT_ONE * WEIGHT_ONE / 2) >> 16) as u8;
            }
        }
    }

    pub fn encode(
        &mut self,
        picture: Picture<'_>,
        target: Size,
        timestamp_us: u64,
        out: &mut Vec<u8>,
    ) {
        if picture.size == target {
            encode_video(picture.pixels, target, picture.stride, timestamp_us, out);
        } else {
            self.encode_into(picture, target, timestamp_us, sized(out, target));
        }
    }

    pub fn encode_into(
        &mut self,
        picture: Picture<'_>,
        target: Size,
        timestamp_us: u64,
        out: &mut [u8],
    ) {
        let cropped = target.width <= picture.size.width
            && target.height <= picture.size.height
            && picture.size.width - target.width < 2
            && picture.size.height - target.height < 2;
        if cropped {
            encode_video_into(picture.pixels, target, picture.stride, timestamp_us, out);
            return;
        }
        self.prepare(picture.size, target);
        let row_bytes = target.width as usize * 4;
        let mut planes = frame_buffer(out, target, timestamp_us);
        for pair in 0..target.height as usize / 2 {
            let (top, bottom) = self.scratch.split_at_mut(row_bytes);
            Self::resample_row(
                &self.columns,
                picture,
                self.rows[2 * pair],
                &mut self.blended,
                top,
            );
            Self::resample_row(
                &self.columns,
                picture,
                self.rows[2 * pair + 1],
                &mut self.blended,
                bottom,
            );
            let (luma_top, luma_bottom, blue, red) = planes.rows(pair);
            convert_pair(top, bottom, luma_top, luma_bottom, blue, red);
        }
    }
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
