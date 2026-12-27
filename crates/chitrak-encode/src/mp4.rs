//! A small MP4 writer for one H.264 track with an exact frame rate.
//!
//! Frames go to disk as they arrive; the index is written at the end.

use crate::VideoSpec;
use std::io::{self, Seek, SeekFrom, Write};

pub struct Mp4Writer<W: Write + Seek> {
    out: W,
    spec: VideoSpec,
    sizes: Vec<u32>,
    /// Numbers, from 1, of the frames that a player can start from.
    key_frames: Vec<u32>,
    sps: Vec<u8>,
    pps: Vec<u8>,
}

/// Bytes before the first frame: `ftyp` (32) and the long `mdat` header (16).
const DATA_START: u64 = 48;

fn bad(text: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, text)
}

fn atom(name: &[u8; 4], parts: &[&[u8]]) -> Vec<u8> {
    let size = 8 + parts.iter().map(|p| p.len()).sum::<usize>();
    let mut b = Vec::with_capacity(size);
    b.extend((size as u32).to_be_bytes());
    b.extend(name);
    parts.iter().for_each(|p| b.extend(*p));
    b
}

fn numbers(values: &[u32]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_be_bytes()).collect()
}

/// Splits a stream at its 00 00 01 start codes.
fn units(data: &[u8]) -> Vec<&[u8]> {
    let mut starts = Vec::new();
    let mut i = 0;
    while i + 3 <= data.len() {
        if data[i..i + 3] == [0, 0, 1] {
            starts.push(i);
            i += 3;
        } else {
            i += 1;
        }
    }
    let ends = starts.iter().skip(1).copied().chain([data.len()]);
    starts
        .iter()
        .zip(ends)
        .map(|(&s, e)| {
            let unit = &data[s + 3..e];
            // Zeros before the next start code are padding, not data.
            let len = unit.iter().rposition(|&b| b != 0).map_or(0, |p| p + 1);
            &unit[..len]
        })
        .filter(|u| !u.is_empty())
        .collect()
}

impl<W: Write + Seek> Mp4Writer<W> {
    pub fn new(mut out: W, spec: VideoSpec) -> io::Result<Self> {
        out.write_all(&atom(
            b"ftyp",
            &[b"isom", &512u32.to_be_bytes(), b"isomiso2avc1mp41"],
        ))?;
        // Size 1 means "read the 64-bit size", which `finish` fills in.
        out.write_all(&[0, 0, 0, 1])?;
        out.write_all(b"mdat")?;
        out.write_all(&[0; 8])?;
        Ok(Self {
            out,
            spec,
            sizes: vec![],
            key_frames: vec![],
            sps: vec![],
            pps: vec![],
        })
    }

    /// Adds one encoded frame in H.264 "Annex B" form, as encoders return it.
    pub fn add_frame(&mut self, annex_b: &[u8]) -> io::Result<()> {
        let mut size = 0;
        let mut key = false;
        for unit in units(annex_b) {
            match unit[0] & 31 {
                7 => self.sps = unit.to_vec(),
                8 => self.pps = unit.to_vec(),
                9 => {} // frame separator, not used in MP4
                kind => {
                    key |= kind == 5;
                    self.out.write_all(&(unit.len() as u32).to_be_bytes())?;
                    self.out.write_all(unit)?;
                    size += 4 + unit.len() as u32;
                }
            }
        }
        if size == 0 {
            return Err(bad("the encoder returned a frame with no picture data"));
        }
        self.sizes.push(size);
        if key {
            self.key_frames.push(self.sizes.len() as u32);
        }
        Ok(())
    }

    /// Writes the index and returns the number of frames.
    pub fn finish(mut self) -> io::Result<u32> {
        if self.sps.len() < 4 || self.pps.is_empty() || self.key_frames.first() != Some(&1) {
            return Err(bad("the encoder's first frame cannot start a video"));
        }
        let index = self.index()?;
        self.out.write_all(&index)?;
        let data: u64 = self.sizes.iter().map(|&s| u64::from(s)).sum();
        self.out.seek(SeekFrom::Start(DATA_START - 8))?;
        self.out.write_all(&(data + 16).to_be_bytes())?;
        self.out.flush()?;
        Ok(self.sizes.len() as u32)
    }

    fn index(&self) -> io::Result<Vec<u8>> {
        let VideoSpec {
            width,
            height,
            fps_num,
            fps_den,
            ..
        } = self.spec;
        let side = |v: u32| u16::try_from(v).map_err(|_| bad("the video is too large for MP4"));
        let (w, h) = (side(width)?.to_be_bytes(), side(height)?.to_be_bytes());
        let frames = self.sizes.len() as u32;
        // One frame lasts `step` ticks of 1/`scale` second, so no rounding.
        // Players expect a fine clock, so whole rates use 1000 ticks per frame.
        let fine = if fps_num < 1000 { 1000 } else { 1 };
        let too_long = || bad("the video is too long for this frame rate");
        let scale = fps_num.checked_mul(fine).ok_or_else(too_long)?;
        let step = fps_den.checked_mul(fine).ok_or_else(too_long)?;
        let length = step.checked_mul(frames).ok_or_else(too_long)?;
        let matrix = numbers(&[0x10000, 0, 0, 0, 0x10000, 0, 0, 0, 0x4000_0000]);

        let mvhd = atom(
            b"mvhd",
            &[
                &numbers(&[0, 0, 0, scale, length, 0x10000, 0x0100_0000, 0, 0]),
                &matrix,
                &[0; 24],
                &numbers(&[2]),
            ],
        );
        let tkhd = atom(
            b"tkhd",
            &[
                &numbers(&[3, 0, 0, 1, 0, length, 0, 0, 0, 0]),
                &matrix,
                &numbers(&[width << 16, height << 16]),
            ],
        );
        // 0x55C4 is the language code "und": not stated.
        let mdhd = atom(b"mdhd", &[&numbers(&[0, 0, 0, scale, length, 0x55C4_0000])]);
        let hdlr = atom(
            b"hdlr",
            &[&numbers(&[0, 0]), b"vide", &[0; 12], b"VideoHandler\0"],
        );
        let mut avcc = vec![1, self.sps[1], self.sps[2], self.sps[3], 0xFF, 0xE1];
        avcc.extend((self.sps.len() as u16).to_be_bytes());
        avcc.extend(&self.sps);
        avcc.push(1);
        avcc.extend((self.pps.len() as u16).to_be_bytes());
        avcc.extend(&self.pps);
        if self.sps[1] >= 100 {
            avcc.extend([0xFD, 0xF8, 0xF8, 0]); // 4:2:0, 8 bits
        }
        // BT.709 primaries, transfer and matrix; limited range.
        let colr = atom(b"colr", &[b"nclx", &[0, 1, 0, 1, 0, 1, 0]]);
        let avc1 = atom(
            b"avc1",
            &[
                &[0, 0, 0, 0, 0, 0, 0, 1],
                &[0; 16],
                &w,
                &h,
                &numbers(&[0x48_0000, 0x48_0000, 0]),
                &[0, 1],
                &[0; 32],
                &[0, 0x18, 0xFF, 0xFF],
                &atom(b"avcC", &[&avcc]),
                &colr,
            ],
        );
        let stbl = atom(
            b"stbl",
            &[
                &atom(b"stsd", &[&numbers(&[0, 1]), &avc1]),
                &atom(b"stts", &[&numbers(&[0, 1, frames, step])]),
                &atom(
                    b"stss",
                    &[
                        &numbers(&[0, self.key_frames.len() as u32]),
                        &numbers(&self.key_frames),
                    ],
                ),
                &atom(b"stsc", &[&numbers(&[0, 1, 1, frames, 1])]),
                &atom(b"stsz", &[&numbers(&[0, 0, frames]), &numbers(&self.sizes)]),
                &atom(b"co64", &[&numbers(&[0, 1]), &DATA_START.to_be_bytes()]),
            ],
        );
        let url = atom(b"url ", &[&numbers(&[1])]);
        let minf = atom(
            b"minf",
            &[
                &atom(b"vmhd", &[&numbers(&[1, 0, 0])]),
                &atom(b"dinf", &[&atom(b"dref", &[&numbers(&[0, 1]), &url])]),
                &stbl,
            ],
        );
        let trak = atom(b"trak", &[&tkhd, &atom(b"mdia", &[&mdhd, &hdlr, &minf])]);
        Ok(atom(b"moov", &[&mvhd, &trak]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_units_and_drops_padding() {
        let data = [
            0, 0, 0, 1, 7, 1, 0, 0, 0, 1, 8, 2, 0, 0, 1, 0x65, 0, 0, 3, 1,
        ];
        assert_eq!(units(&data), [&[7, 1][..], &[8, 2], &[0x65, 0, 0, 3, 1]]);
        assert!(units(&[1, 2]).is_empty());
    }

    #[test]
    fn refuses_a_video_without_a_key_frame() {
        let spec = VideoSpec {
            width: 2,
            height: 2,
            fps_num: 30,
            fps_den: 1,
            bitrate: 1,
        };
        let mut w = Mp4Writer::new(io::Cursor::new(Vec::new()), spec).unwrap();
        w.add_frame(&[0, 0, 1, 0x41, 9]).unwrap();
        assert!(w.finish().is_err());
    }
}
