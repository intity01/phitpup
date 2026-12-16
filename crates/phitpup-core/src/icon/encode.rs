//! PNG files with no dependencies: chunks, checksums and a small zlib (fixed Huffman codes).

/// A PNG file of `size` × `size` RGBA pixels.
pub fn png(rgba: &[u8], size: u32) -> Vec<u8> {
    png_wh(rgba, size, size)
}

/// A PNG file of `w` × `h` RGBA pixels.
pub fn png_wh(rgba: &[u8], w: u32, h: u32) -> Vec<u8> {
    let row = w as usize * 4;
    // Filter "Up" for every row: flat areas and vertical gradients become
    // runs that compress well.
    let mut raw = Vec::with_capacity(rgba.len() + h as usize);
    for y in 0..h as usize {
        raw.push(2);
        for x in 0..row {
            let above = if y == 0 { 0 } else { rgba[(y - 1) * row + x] };
            raw.push(rgba[y * row + x].wrapping_sub(above));
        }
    }

    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut ihdr = Vec::new();
    ihdr.extend(w.to_be_bytes());
    ihdr.extend(h.to_be_bytes());
    ihdr.extend([8, 6, 0, 0, 0]); // 8-bit RGBA, no interlace
    chunk(&mut out, b"IHDR", &ihdr);
    chunk(&mut out, b"IDAT", &zlib(&raw));
    chunk(&mut out, b"IEND", &[]);
    out
}

fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend((data.len() as u32).to_be_bytes());
    let start = out.len();
    out.extend(kind);
    out.extend(data);
    let crc = crc32(&out[start..]);
    out.extend(crc.to_be_bytes());
}

pub(super) fn crc32(data: &[u8]) -> u32 {
    let mut crc = !0u32;
    for &b in data {
        crc ^= b as u32;
        for _ in 0..8 {
            crc = if crc & 1 != 0 {
                (crc >> 1) ^ 0xEDB8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

pub(super) fn adler32(data: &[u8]) -> u32 {
    let (mut a, mut b) = (1u32, 0u32);
    for &x in data {
        a = (a + x as u32) % 65521;
        b = (b + a) % 65521;
    }
    b << 16 | a
}

/// Writes bits least-significant first, as deflate wants.
struct Bits {
    out: Vec<u8>,
    acc: u32,
    n: u32,
}

impl Bits {
    fn put(&mut self, value: u32, count: u32) {
        self.acc |= value << self.n;
        self.n += count;
        while self.n >= 8 {
            self.out.push(self.acc as u8);
            self.acc >>= 8;
            self.n -= 8;
        }
    }

    /// A Huffman code, which deflate stores most-significant bit first.
    fn code(&mut self, code: u32, len: u32) {
        self.put(code.reverse_bits() >> (32 - len), len);
    }

    fn literal(&mut self, sym: u32) {
        match sym {
            0..=143 => self.code(0x30 + sym, 8),
            144..=255 => self.code(0x190 + sym - 144, 9),
            256..=279 => self.code(sym - 256, 7),
            _ => self.code(0xC0 + sym - 280, 8),
        }
    }
}

const LENGTH_BASE: [u32; 29] = [
    3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131,
    163, 195, 227, 258,
];
const LENGTH_EXTRA: [u32; 29] = [
    0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0,
];
const DIST_BASE: [u32; 30] = [
    1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537,
    2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577,
];
const DIST_EXTRA: [u32; 30] = [
    0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13,
    13,
];

/// zlib stream: one fixed-Huffman deflate block with greedy LZ77 matching.
fn zlib(data: &[u8]) -> Vec<u8> {
    const WINDOW: usize = 32768;
    let mut bits = Bits {
        out: vec![0x78, 0x01],
        acc: 0,
        n: 0,
    };
    bits.put(1, 1); // last block
    bits.put(1, 2); // fixed Huffman codes

    let hash = |i: usize| {
        ((data[i] as usize) << 10 ^ (data[i + 1] as usize) << 5 ^ data[i + 2] as usize) & 0x7FFF
    };
    let mut head = vec![usize::MAX; 0x8000];
    let mut i = 0;
    while i < data.len() {
        let mut best = (0usize, 0usize);
        if i + 3 <= data.len() {
            let h = hash(i);
            let j = head[h];
            head[h] = i;
            if j != usize::MAX && i - j <= WINDOW {
                let max = (data.len() - i).min(258);
                let len = (0..max).take_while(|&k| data[j + k] == data[i + k]).count();
                if len >= 3 {
                    best = (len, i - j);
                }
            }
        }
        if best.0 == 0 {
            bits.literal(data[i] as u32);
            i += 1;
            continue;
        }
        let (len, dist) = (best.0 as u32, best.1 as u32);
        let li = LENGTH_BASE.iter().rposition(|&b| b <= len).unwrap();
        bits.literal(257 + li as u32);
        bits.put(len - LENGTH_BASE[li], LENGTH_EXTRA[li]);
        let di = DIST_BASE.iter().rposition(|&b| b <= dist).unwrap();
        bits.code(di as u32, 5);
        bits.put(dist - DIST_BASE[di], DIST_EXTRA[di]);
        // Index the skipped positions so later matches can find them.
        for k in i + 1..(i + best.0).min(data.len().saturating_sub(2)) {
            head[hash(k)] = k;
        }
        i += best.0;
    }
    bits.literal(256); // end of block
    bits.put(0, 7); // flush the last partial byte
    let mut out = bits.out;
    out.extend(adler32(data).to_be_bytes());
    out
}
