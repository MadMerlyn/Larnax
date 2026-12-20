//! Reading an Xbox program's (XBE's) title from the start of the file.
//!
//! An XBE begins with an image header: the magic `XBEH`, then at 0x104 the
//! base address the image loads at, and at 0x118 the address of its
//! certificate. Addresses are as loaded, so the certificate's place in the
//! file is its address minus the base. The certificate holds the title ID
//! (at +0x08) and the title name (at +0x0C, 40 UTF-16LE characters,
//! zero-padded). Both sit in the headers, within the first few KB.
//!
//! A program's icon (its "title image") is the section named `$$XTIMAGE`,
//! usually near the end of the file. The section table, at the address
//! stored at 0x120 (0x11C holds the count), is in the headers, so the head
//! says where the image is; it is then read on its own. The image is an
//! XPR0 resource: a small header, a Direct3D texture header whose format
//! word gives the pixel format and size, then the pixels (usually DXT1,
//! 128×128). Some homebrew stores a DDS or BMP file there instead.

/// How much of an XBE to read to find its title.
pub const HEAD_BYTES: usize = 16 * 1024;

const BASE_AT: usize = 0x104;
const CERT_AT: usize = 0x118;
const TITLE_ID_AT: usize = 0x08;
const NAME_AT: usize = 0x0C;
const NAME_CHARS: usize = 40;
const SECTION_COUNT_AT: usize = 0x11C;
const SECTIONS_AT: usize = 0x120;
const SECTION_SIZE: usize = 0x38;
const TITLE_IMAGE: &[u8] = b"$$XTIMAGE";

/// The largest title image read: a 256×256 uncompressed picture.
pub const IMAGE_MAX: u32 = 256 * 1024 + 64;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct XbeInfo {
    /// The title name, trimmed; may be empty for some homebrew.
    pub title: String,
    pub title_id: u32,
    /// Where the title image is in the file, if it has one.
    pub image: Option<Span>,
}

/// A run of bytes in a file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span {
    pub offset: u64,
    pub len: u32,
}

/// A decoded picture, 8-bit RGBA, unpremultiplied, row by row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Icon {
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<u8>,
}

impl XbeInfo {
    /// The title ID as usually written: the publisher's two letters and
    /// the game number, e.g. `MS-004` for 0x4D530004.
    pub fn title_id_text(&self) -> String {
        let [a, b, ..] = self.title_id.to_be_bytes();
        let n = self.title_id & 0xFFFF;
        if a.is_ascii_alphanumeric() && b.is_ascii_alphanumeric() {
            format!("{}{}-{n:03}", a as char, b as char)
        } else {
            format!("{:08X}", self.title_id)
        }
    }
}

fn u32_at(data: &[u8], at: usize) -> Option<u32> {
    let b = data.get(at..at.checked_add(4)?)?;
    Some(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

/// The title of the XBE whose first bytes are `data`, or `None` if it
/// isn't an XBE or its certificate lies beyond `data`.
pub fn parse(data: &[u8]) -> Option<XbeInfo> {
    if data.get(..4)? != b"XBEH" {
        return None;
    }
    let base = u32_at(data, BASE_AT)?;
    let cert = u32_at(data, CERT_AT)?.checked_sub(base)? as usize;
    let title_id = u32_at(data, cert.checked_add(TITLE_ID_AT)?)?;
    let name_at = cert.checked_add(NAME_AT)?;
    let raw = data.get(name_at..name_at + NAME_CHARS * 2)?;
    let units: Vec<u16> = raw
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&c| u16::from_le_bytes(c))
        .take_while(|&u| u != 0)
        .collect();
    let title = String::from_utf16_lossy(&units)
        .chars()
        .filter(|c| !c.is_control())
        .collect::<String>()
        .trim()
        .to_string();
    let image = image_span(data, base);
    Some(XbeInfo {
        title,
        title_id,
        image,
    })
}

/// Finds the `$$XTIMAGE` section in the section table.
fn image_span(data: &[u8], base: u32) -> Option<Span> {
    let count = u32_at(data, SECTION_COUNT_AT)? as usize;
    let table = u32_at(data, SECTIONS_AT)?.checked_sub(base)? as usize;
    for i in 0..count.min(256) {
        let at = table.checked_add(i * SECTION_SIZE)?;
        let raw_addr = u32_at(data, at + 0x0C)?;
        let raw_size = u32_at(data, at + 0x10)?;
        let Some(name_at) = u32_at(data, at + 0x14)?.checked_sub(base) else {
            continue;
        };
        let name_at = name_at as usize;
        let Some(name) = data.get(name_at..name_at + TITLE_IMAGE.len() + 1) else {
            continue;
        };
        if &name[..TITLE_IMAGE.len()] == TITLE_IMAGE && name[TITLE_IMAGE.len()] == 0 {
            return (raw_size > 0 && raw_size <= IMAGE_MAX).then_some(Span {
                offset: raw_addr as u64,
                len: raw_size,
            });
        }
    }
    None
}

/// Decodes a title image section: XPR0 (DXT1/3/5, or 32-bit colour,
/// swizzled or linear), DDS (DXT1/3/5) or BMP (uncompressed 24 or 32-bit).
/// `None` for anything else, such as a packed XBE's scrambled sections.
pub fn decode_image(data: &[u8]) -> Option<Icon> {
    match data.get(..4)? {
        b"XPR0" => decode_xpr(data),
        b"DDS " => decode_dds(data),
        [b'B', b'M', ..] => decode_bmp(data),
        _ => None,
    }
}

fn decode_bmp(data: &[u8]) -> Option<Icon> {
    let pixels_at = u32_at(data, 10)? as usize;
    let width = u32_at(data, 18)? as i32;
    let height = u32_at(data, 22)? as i32;
    let bpp = u16::from_le_bytes(data.get(28..30)?.try_into().ok()?) as usize;
    let compression = u32_at(data, 30)?;
    // BI_RGB, or BI_BITFIELDS with the usual 32-bit layout.
    if !matches!((bpp, compression), (24, 0) | (32, 0) | (32, 3)) {
        return None;
    }
    let (w, h) = (
        width.unsigned_abs() as usize,
        height.unsigned_abs() as usize,
    );
    if width <= 0 || !(4..=512).contains(&w) || !(4..=512).contains(&h) {
        return None;
    }
    let stride = (w * bpp / 8).div_ceil(4) * 4;
    let src = data.get(pixels_at..pixels_at.checked_add(stride * h)?)?;
    let mut rgba = vec![0u8; w * h * 4];
    for y in 0..h {
        // Rows run bottom-up unless the height is negative.
        let sy = if height > 0 { h - 1 - y } else { y };
        for x in 0..w {
            let p = &src[sy * stride + x * bpp / 8..];
            let a = if bpp == 32 && compression == 3 {
                p[3]
            } else {
                255
            };
            rgba[(y * w + x) * 4..][..4].copy_from_slice(&[p[2], p[1], p[0], a]);
        }
    }
    Some(Icon {
        width: w,
        height: h,
        rgba,
    })
}

#[derive(Clone, Copy, PartialEq)]
enum Pixels {
    Dxt1,
    Dxt3,
    Dxt5,
    /// 32-bit BGRA in memory; `alpha` false means X8R8G8B8.
    Argb {
        swizzled: bool,
        alpha: bool,
    },
    /// 16 bits a pixel.
    Rgb16 {
        kind: Kind16,
        swizzled: bool,
    },
}

#[derive(Clone, Copy, PartialEq)]
enum Kind16 {
    Argb1555,
    Xrgb1555,
    Argb4444,
    Rgb565,
}

fn decode_xpr(data: &[u8]) -> Option<Icon> {
    // The pixels start after the header, at the texture's own offset
    // into the data that follows it (usually 0).
    let header_size = (u32_at(data, 8)? as usize).checked_add(u32_at(data, 12 + 4)? as usize)?;
    // The texture header follows the 12-byte XPR header: Common, Data,
    // Lock, Format, Size.
    let format = u32_at(data, 12 + 12)?;
    let code = (format >> 8) & 0xFF;
    let pixels = match code {
        0x02 | 0x10 => Pixels::Rgb16 {
            kind: Kind16::Argb1555,
            swizzled: code == 0x02,
        },
        0x03 | 0x1C => Pixels::Rgb16 {
            kind: Kind16::Xrgb1555,
            swizzled: code == 0x03,
        },
        0x04 | 0x1D => Pixels::Rgb16 {
            kind: Kind16::Argb4444,
            swizzled: code == 0x04,
        },
        0x05 | 0x11 => Pixels::Rgb16 {
            kind: Kind16::Rgb565,
            swizzled: code == 0x05,
        },
        0x06 => Pixels::Argb {
            swizzled: true,
            alpha: true,
        },
        0x07 => Pixels::Argb {
            swizzled: true,
            alpha: false,
        },
        0x12 => Pixels::Argb {
            swizzled: false,
            alpha: true,
        },
        0x1E => Pixels::Argb {
            swizzled: false,
            alpha: false,
        },
        0x0C => Pixels::Dxt1,
        0x0E => Pixels::Dxt3,
        0x0F => Pixels::Dxt5,
        _ => return None,
    };
    let linear = matches!(code, 0x10 | 0x11 | 0x12 | 0x1C | 0x1D | 0x1E);
    if linear {
        // A linear texture's size and row length are in the Size word.
        let size = u32_at(data, 12 + 16)? as usize;
        let (w, h) = ((size & 0xFFF) + 1, ((size >> 12) & 0xFFF) + 1);
        let pitch = ((size >> 24) + 1) * 64;
        return decode_pixels(data.get(header_size..)?, w, h, pitch, pixels);
    }
    let width = 1usize << ((format >> 20) & 0xF);
    let height = 1usize << ((format >> 24) & 0xF);
    decode_pixels(data.get(header_size..)?, width, height, 0, pixels)
}

fn decode_dds(data: &[u8]) -> Option<Icon> {
    let height = u32_at(data, 12)? as usize;
    let width = u32_at(data, 16)? as usize;
    let pixels = match data.get(84..88)? {
        b"DXT1" => Pixels::Dxt1,
        b"DXT2" | b"DXT3" => Pixels::Dxt3,
        b"DXT4" | b"DXT5" => Pixels::Dxt5,
        _ => return None,
    };
    decode_pixels(data.get(128..)?, width, height, 0, pixels)
}

/// `pitch` is the bytes from one row to the next of a linear texture (0:
/// no gaps between rows).
fn decode_pixels(
    src: &[u8],
    width: usize,
    height: usize,
    pitch: usize,
    pixels: Pixels,
) -> Option<Icon> {
    if !(4..=512).contains(&width) || !(4..=512).contains(&height) {
        return None;
    }
    let mut rgba = vec![0u8; width * height * 4];
    match pixels {
        Pixels::Rgb16 { kind, swizzled } => {
            let row = if pitch == 0 { width * 2 } else { pitch };
            if row < width * 2 {
                return None;
            }
            src.get(..if swizzled {
                width * height * 2
            } else {
                row * (height - 1) + width * 2
            })?;
            let (mx, my) = swizzle_masks(width, height);
            for y in 0..height {
                for x in 0..width {
                    let at = if swizzled {
                        (deposit(x, mx) | deposit(y, my)) * 2
                    } else {
                        y * row + x * 2
                    };
                    let v = u16::from_le_bytes([src[at], src[at + 1]]);
                    let five = |n: u16| ((n << 3) | (n >> 2)) as u8;
                    let px = match kind {
                        Kind16::Rgb565 => {
                            let [r, g, b] = rgb565(v);
                            [r, g, b, 255]
                        }
                        Kind16::Argb1555 | Kind16::Xrgb1555 => [
                            five((v >> 10) & 31),
                            five((v >> 5) & 31),
                            five(v & 31),
                            if kind == Kind16::Argb1555 && v & 0x8000 == 0 {
                                0
                            } else {
                                255
                            },
                        ],
                        Kind16::Argb4444 => [
                            ((v >> 8) & 15) as u8 * 17,
                            ((v >> 4) & 15) as u8 * 17,
                            (v & 15) as u8 * 17,
                            (v >> 12) as u8 * 17,
                        ],
                    };
                    rgba[(y * width + x) * 4..][..4].copy_from_slice(&px);
                }
            }
        }
        Pixels::Argb { swizzled, alpha } => {
            let row = if pitch == 0 { width * 4 } else { pitch };
            if row < width * 4 {
                return None;
            }
            src.get(..if swizzled {
                width * height * 4
            } else {
                row * (height - 1) + width * 4
            })?;
            let (mx, my) = swizzle_masks(width, height);
            for y in 0..height {
                for x in 0..width {
                    let at = if swizzled {
                        (deposit(x, mx) | deposit(y, my)) * 4
                    } else {
                        y * row + x * 4
                    };
                    let [b, g, r, a] = [src[at], src[at + 1], src[at + 2], src[at + 3]];
                    let out = (y * width + x) * 4;
                    rgba[out..out + 4].copy_from_slice(&[r, g, b, if alpha { a } else { 255 }]);
                }
            }
        }
        _ => {
            let block = if pixels == Pixels::Dxt1 { 8 } else { 16 };
            let (bw, bh) = (width.div_ceil(4), height.div_ceil(4));
            src.get(..bw * bh * block)?;
            for by in 0..bh {
                for bx in 0..bw {
                    let b = &src[(by * bw + bx) * block..][..block];
                    let texels = match pixels {
                        Pixels::Dxt1 => dxt_colours(b, true),
                        Pixels::Dxt3 => {
                            let mut t = dxt_colours(&b[8..], false);
                            for (i, px) in t.iter_mut().enumerate() {
                                let nib = (b[i / 2] >> ((i % 2) * 4)) & 0xF;
                                px[3] = nib * 17;
                            }
                            t
                        }
                        _ => {
                            let mut t = dxt_colours(&b[8..], false);
                            let alphas = dxt5_alphas(b[0], b[1]);
                            let bits = b[2..8]
                                .iter()
                                .rev()
                                .fold(0u64, |acc, &x| (acc << 8) | x as u64);
                            for (i, px) in t.iter_mut().enumerate() {
                                px[3] = alphas[((bits >> (i * 3)) & 7) as usize];
                            }
                            t
                        }
                    };
                    for (i, px) in texels.iter().enumerate() {
                        let (x, y) = (bx * 4 + i % 4, by * 4 + i / 4);
                        if x < width && y < height {
                            let out = (y * width + x) * 4;
                            rgba[out..out + 4].copy_from_slice(px);
                        }
                    }
                }
            }
        }
    }
    Some(Icon {
        width,
        height,
        rgba,
    })
}

fn rgb565(c: u16) -> [u8; 3] {
    let r = (c >> 11) & 0x1F;
    let g = (c >> 5) & 0x3F;
    let b = c & 0x1F;
    [
        ((r << 3) | (r >> 2)) as u8,
        ((g << 2) | (g >> 4)) as u8,
        ((b << 3) | (b >> 2)) as u8,
    ]
}

/// The 16 texels of a DXT colour block. With `one_bit_alpha` (DXT1), a
/// block whose first colour isn't greater than its second has three
/// colours and a transparent one.
fn dxt_colours(b: &[u8], one_bit_alpha: bool) -> [[u8; 4]; 16] {
    let c0 = u16::from_le_bytes([b[0], b[1]]);
    let c1 = u16::from_le_bytes([b[2], b[3]]);
    let (p0, p1) = (rgb565(c0), rgb565(c1));
    let mix = |a: u8, b: u8, wa: u16, wb: u16| ((a as u16 * wa + b as u16 * wb) / (wa + wb)) as u8;
    let mut pal = [[0u8; 4]; 4];
    pal[0] = [p0[0], p0[1], p0[2], 255];
    pal[1] = [p1[0], p1[1], p1[2], 255];
    if c0 > c1 || !one_bit_alpha {
        for k in 0..3 {
            pal[2][k] = mix(p0[k], p1[k], 2, 1);
            pal[3][k] = mix(p0[k], p1[k], 1, 2);
        }
        pal[2][3] = 255;
        pal[3][3] = 255;
    } else {
        for k in 0..3 {
            pal[2][k] = mix(p0[k], p1[k], 1, 1);
        }
        pal[2][3] = 255;
        pal[3] = [0, 0, 0, 0];
    }
    let idx = u32::from_le_bytes([b[4], b[5], b[6], b[7]]);
    std::array::from_fn(|i| pal[((idx >> (i * 2)) & 3) as usize])
}

fn dxt5_alphas(a0: u8, a1: u8) -> [u8; 8] {
    let (x, y) = (a0 as u16, a1 as u16);
    let mut a = [a0, a1, 0, 0, 0, 0, 0, 255];
    if a0 > a1 {
        for i in 1..7u16 {
            a[i as usize + 1] = (((7 - i) * x + i * y) / 7) as u8;
        }
    } else {
        for i in 1..5u16 {
            a[i as usize + 1] = (((5 - i) * x + i * y) / 5) as u8;
        }
        a[6] = 0;
    }
    a
}

/// The bit masks that spread x and y over a swizzled (Morton-order)
/// offset: bits alternate x, y from the lowest, and once the smaller side
/// runs out the larger one takes the rest.
fn swizzle_masks(width: usize, height: usize) -> (usize, usize) {
    let (mut mx, mut my, mut bit, mut i) = (0, 0, 1usize, 1usize);
    while i < width || i < height {
        if i < width {
            mx |= bit;
            bit <<= 1;
        }
        if i < height {
            my |= bit;
            bit <<= 1;
        }
        i <<= 1;
    }
    (mx, my)
}

/// Spreads the low bits of `v` over the set bits of `mask`.
fn deposit(mut v: usize, mask: usize) -> usize {
    let mut out = 0;
    let mut m = mask;
    while m != 0 {
        let low = m.isolate_lowest_one();
        if v & 1 != 0 {
            out |= low;
        }
        v >>= 1;
        m &= m - 1;
    }
    out
}

/// A copy of `icon` shrunk by averaging to at most `side` pixels across,
/// for drawing small without shimmering.
pub fn shrink(icon: &Icon, side: usize) -> Icon {
    let f = (icon.width.max(icon.height) / side.max(1)).max(1);
    if f == 1 {
        return icon.clone();
    }
    let (w, h) = (icon.width / f, icon.height / f);
    let mut rgba = vec![0u8; w * h * 4];
    for y in 0..h {
        for x in 0..w {
            // Average colour weighted by alpha, so transparent texels
            // don't darken the edges.
            let mut sum = [0u32; 4];
            for dy in 0..f {
                for dx in 0..f {
                    let at = ((y * f + dy) * icon.width + x * f + dx) * 4;
                    let a = icon.rgba[at + 3] as u32;
                    for k in 0..3 {
                        sum[k] += icon.rgba[at + k] as u32 * a;
                    }
                    sum[3] += a;
                }
            }
            let out = (y * w + x) * 4;
            for k in 0..3 {
                rgba[out + k] = sum[k].checked_div(sum[3]).unwrap_or(0) as u8;
            }
            rgba[out + 3] = (sum[3] / (f * f) as u32) as u8;
        }
    }
    Icon {
        width: w,
        height: h,
        rgba,
    }
}

/// Builds the start of an XBE with the given title, for tests here and
/// in the app.
#[doc(hidden)]
pub fn sample(title: &str, title_id: u32) -> Vec<u8> {
    sample_with_image(title, title_id, None)
}

/// Builds a whole small XBE with the given title and, if given, a title
/// image section (its bytes placed at 0x2000, after the headers).
#[doc(hidden)]
pub fn sample_with_image(title: &str, title_id: u32, image: Option<&[u8]>) -> Vec<u8> {
    let base: u32 = 0x10000;
    let cert: u32 = 0x178;
    let mut data = vec![0u8; 0x1000];
    data[..4].copy_from_slice(b"XBEH");
    data[BASE_AT..BASE_AT + 4].copy_from_slice(&base.to_le_bytes());
    data[CERT_AT..CERT_AT + 4].copy_from_slice(&(base + cert).to_le_bytes());
    let c = cert as usize;
    data[c..c + 4].copy_from_slice(&0x1D0u32.to_le_bytes());
    data[c + TITLE_ID_AT..c + TITLE_ID_AT + 4].copy_from_slice(&title_id.to_le_bytes());
    for (i, u) in title.encode_utf16().take(NAME_CHARS).enumerate() {
        let at = c + NAME_AT + i * 2;
        data[at..at + 2].copy_from_slice(&u.to_le_bytes());
    }
    // A section table of two: .text, then the title image if there is one.
    let table = 0x400usize;
    let names = 0x500usize;
    data[names..names + 6].copy_from_slice(b".text\0");
    data[names + 8..names + 18].copy_from_slice(b"$$XTIMAGE\0");
    let count = 1 + image.is_some() as u32;
    data[SECTION_COUNT_AT..SECTION_COUNT_AT + 4].copy_from_slice(&count.to_le_bytes());
    data[SECTIONS_AT..SECTIONS_AT + 4].copy_from_slice(&(base + table as u32).to_le_bytes());
    let mut section = |i: usize, raw: u32, size: u32, name: usize| {
        let at = table + i * SECTION_SIZE;
        data[at + 0x0C..at + 0x10].copy_from_slice(&raw.to_le_bytes());
        data[at + 0x10..at + 0x14].copy_from_slice(&size.to_le_bytes());
        data[at + 0x14..at + 0x18].copy_from_slice(&(base + name as u32).to_le_bytes());
    };
    section(0, 0x1000, 0x10, names);
    if let Some(img) = image {
        section(1, 0x2000, img.len() as u32, names + 8);
        data.resize(0x2000, 0);
        data.extend_from_slice(img);
    }
    data
}

/// An XPR0 title image of one colour: DXT1, or 32-bit swizzled when
/// `argb`. For tests.
#[doc(hidden)]
pub fn sample_xpr(width: usize, height: usize, rgb: [u8; 3], argb: bool) -> Vec<u8> {
    let log = |n: usize| n.trailing_zeros();
    let code: u32 = if argb { 0x06 } else { 0x0C };
    let format = (code << 8) | (log(width) << 20) | (log(height) << 24);
    let mut data = Vec::new();
    data.extend_from_slice(b"XPR0");
    let pixels: Vec<u8> = if argb {
        [rgb[2], rgb[1], rgb[0], 255].repeat(width * height)
    } else {
        let c = ((rgb[0] as u16 >> 3) << 11) | ((rgb[1] as u16 >> 2) << 5) | (rgb[2] as u16 >> 3);
        let mut block = c.to_le_bytes().to_vec();
        block.extend_from_slice(&0u16.to_le_bytes());
        block.extend_from_slice(&[0; 4]); // every texel colour 0
        block.repeat(width * height / 16)
    };
    let header = 0x800u32;
    data.extend_from_slice(&(header + pixels.len() as u32).to_le_bytes());
    data.extend_from_slice(&header.to_le_bytes());
    data.extend_from_slice(&[0; 12]); // Common, Data, Lock
    data.extend_from_slice(&format.to_le_bytes());
    data.resize(header as usize, 0xAD);
    data.extend_from_slice(&pixels);
    data
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_title_and_id() {
        let info = parse(&sample("Halo 2", 0x4D53_0064)).unwrap();
        assert_eq!(info.title, "Halo 2");
        assert_eq!(info.title_id_text(), "MS-100");
    }

    #[test]
    fn full_length_title_has_no_terminator() {
        let long = "A".repeat(40);
        assert_eq!(parse(&sample(&long, 1)).unwrap().title, long);
        // Longer names are cut at 40 when written, as on a real XBE.
        assert_eq!(parse(&sample(&"B".repeat(50), 1)).unwrap().title.len(), 40);
    }

    #[test]
    fn non_ascii_title() {
        assert_eq!(parse(&sample("ファミコン", 2)).unwrap().title, "ファミコン");
    }

    #[test]
    fn odd_title_ids_print_as_hex() {
        let info = parse(&sample("x", 0x0000_0001)).unwrap();
        assert_eq!(info.title_id_text(), "00000001");
    }

    #[test]
    fn rejects_other_files_and_short_reads() {
        assert!(parse(b"PK\x03\x04 not an xbe").is_none());
        assert!(parse(b"XBEH").is_none());
        let data = sample("Halo", 1);
        assert!(parse(&data[..0x180]).is_none()); // certificate cut off
    }

    #[test]
    fn no_image_section_means_no_image() {
        assert_eq!(parse(&sample("Halo", 1)).unwrap().image, None);
    }

    #[test]
    fn finds_and_decodes_a_dxt1_title_image() {
        let img = sample_xpr(128, 128, [0x10, 0x7C, 0x10], false);
        let xbe = sample_with_image("Halo", 1, Some(&img));
        let span = parse(&xbe[..HEAD_BYTES.min(xbe.len())])
            .unwrap()
            .image
            .unwrap();
        assert_eq!(
            span,
            Span {
                offset: 0x2000,
                len: img.len() as u32
            }
        );
        let at = span.offset as usize;
        let icon = decode_image(&xbe[at..at + span.len as usize]).unwrap();
        assert_eq!((icon.width, icon.height), (128, 128));
        // 565 rounding: 0x10 → 0x10, 0x7C → 0x7D.
        assert_eq!(&icon.rgba[..4], &[0x10, 0x7D, 0x10, 255]);
        assert!(icon.rgba.chunks(4).all(|p| p == &icon.rgba[..4]));
    }

    #[test]
    fn decodes_swizzled_argb() {
        let icon = decode_image(&sample_xpr(64, 32, [1, 2, 3], true)).unwrap();
        assert_eq!((icon.width, icon.height), (64, 32));
        assert!(icon.rgba.chunks(4).all(|p| p == [1, 2, 3, 255]));
    }

    /// An XPR0 file with the given texture header words and pixels.
    fn xpr(format: u32, size: u32, pixels: &[u8]) -> Vec<u8> {
        let mut d = b"XPR0".to_vec();
        d.extend_from_slice(&(0x800 + pixels.len() as u32).to_le_bytes());
        d.extend_from_slice(&0x800u32.to_le_bytes());
        d.extend_from_slice(&[0; 8]); // Common, Data
        d.extend_from_slice(&[0; 4]); // Lock
        d.extend_from_slice(&format.to_le_bytes());
        d.extend_from_slice(&size.to_le_bytes());
        d.resize(0x800, 0);
        d.extend_from_slice(pixels);
        d
    }

    #[test]
    fn decodes_16_bit_pictures() {
        // Swizzled 565 (0x05), 4×4, all pure red.
        let red565 = 0xF800u16.to_le_bytes().repeat(16);
        let swz = xpr(0x05 << 8 | 2 << 20 | 2 << 24, 0, &red565);
        let icon = decode_image(&swz).unwrap();
        assert_eq!((icon.width, icon.height), (4, 4));
        assert!(icon.rgba.chunks(4).all(|p| p == [255, 0, 0, 255]));
        // Linear 1555 (0x10), 8×4 in rows of 64 bytes (pitch code 0):
        // the left pixel opaque green, the rest transparent.
        let mut rows = vec![0u8; 64 * 4];
        for y in 0..4 {
            rows[y * 64..y * 64 + 2].copy_from_slice(&0x83E0u16.to_le_bytes());
        }
        let lin = xpr(0x10 << 8, 7 | 3 << 12, &rows);
        let icon = decode_image(&lin).unwrap();
        assert_eq!((icon.width, icon.height), (8, 4));
        assert_eq!(&icon.rgba[..4], &[0, 255, 0, 255]);
        assert_eq!(icon.rgba[7], 0);
        // 4444 (0x04, swizzled): half-transparent white.
        let argb4 = 0x8FFFu16.to_le_bytes().repeat(16);
        let icon = decode_image(&xpr(0x04 << 8 | 2 << 20 | 2 << 24, 0, &argb4)).unwrap();
        assert_eq!(&icon.rgba[..4], &[255, 255, 255, 136]);
        // Rows shorter than the picture are refused, as is cut-off data.
        assert!(decode_image(&xpr(0x11 << 8, 39 | 3 << 12, &rows)).is_none());
        assert!(decode_image(&xpr(0x05 << 8 | 2 << 20 | 2 << 24, 0, &red565[..20])).is_none());
    }

    #[test]
    fn swizzle_order() {
        // 4×4: offsets go x0 y0 x1 y1.
        let (mx, my) = swizzle_masks(4, 4);
        assert_eq!((mx, my), (0b0101, 0b1010));
        assert_eq!(deposit(1, mx) | deposit(1, my), 3);
        assert_eq!(deposit(2, mx) | deposit(0, my), 4);
        // Wider than tall: the extra x bits go on top.
        assert_eq!(swizzle_masks(8, 2), (0b1101, 0b0010));
    }

    #[test]
    fn dxt1_three_colour_block_has_transparency() {
        // c0 <= c1: index 3 is transparent.
        let block = [0, 0, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF];
        assert!(dxt_colours(&block, true).iter().all(|p| p[3] == 0));
    }

    #[test]
    fn decodes_bottom_up_24_bit_bmp() {
        // 4×4, bottom row red, the rest blue; rows padded to 12 bytes.
        let mut bmp = b"BM".to_vec();
        bmp.resize(54, 0);
        bmp[10] = 54;
        bmp[18] = 4;
        bmp[22] = 4;
        bmp[28] = 24;
        for row in 0..4 {
            let px: [u8; 3] = if row == 0 { [0, 0, 255] } else { [255, 0, 0] };
            bmp.extend(px.repeat(4));
        }
        let icon = decode_image(&bmp).unwrap();
        assert_eq!(&icon.rgba[..4], &[0, 0, 255, 255]); // top: blue
        assert_eq!(&icon.rgba[12 * 4..13 * 4], &[255, 0, 0, 255]); // bottom: red
    }

    #[test]
    fn bad_images_are_refused() {
        assert!(decode_image(b"XPR0").is_none());
        let mut img = sample_xpr(128, 128, [0, 0, 0], false);
        img.truncate(0x900); // pixels cut short
        assert!(decode_image(&img).is_none());
        assert!(decode_image(b"GIF89a").is_none());
    }

    #[test]
    fn shrinking_averages() {
        let icon = Icon {
            width: 2,
            height: 2,
            rgba: vec![255, 0, 0, 255, 0, 0, 255, 255, 255, 0, 0, 255, 0, 0, 0, 0],
        };
        let s = shrink(&icon, 1);
        assert_eq!((s.width, s.height), (1, 1));
        // The transparent texel adds no colour, only lowers alpha.
        assert_eq!(s.rgba, vec![170, 0, 85, 191]);
    }

    #[test]
    fn certificate_below_base_is_rejected() {
        let mut data = sample("x", 1);
        data[CERT_AT..CERT_AT + 4].copy_from_slice(&0x100u32.to_le_bytes());
        assert!(parse(&data).is_none());
    }
}
