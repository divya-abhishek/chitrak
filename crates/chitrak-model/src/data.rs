//! The numbers inside a model file.
use gltf::accessor::{DataType, sparse::IndexType};
use gltf::buffer::{Source, View};
use gltf::{Accessor, Document};

use crate::Problem;

pub type Check<T> = Result<T, Problem>;

const EXPORT: &str = "Export the model again from the program that made it";

pub fn broken<T>(what: impl std::fmt::Display) -> Check<T> {
    Err((format!("cannot be used: {what}"), EXPORT.into()))
}

/// Takes bytes from the room that is left, before they are allocated.
pub fn reserve(count: usize, each: usize, room: &mut u64) -> Check<()> {
    let left = (count as u64)
        .checked_mul(each as u64)
        .and_then(|need| room.checked_sub(need));
    *room = left.ok_or_else(|| {
        (
            "does not fit: the models and pictures of this scene need more than 2 GB".to_string(),
            "Use fewer or smaller models".to_string(),
        )
    })?;
    Ok(())
}

pub struct Data {
    buffers: Vec<Vec<u8>>,
}

impl Data {
    pub fn new(
        document: &Document,
        mut inside: Option<Vec<u8>>,
        read: &dyn Fn(&str) -> Result<Vec<u8>, String>,
        room: &mut u64,
    ) -> Check<Data> {
        let mut buffers = vec![];
        for buffer in document.buffers() {
            let bytes = match buffer.source() {
                Source::Bin => match inside.take() {
                    Some(bytes) => bytes,
                    None => return broken("its data is incomplete"),
                },
                Source::Uri(uri) => file(uri, read)?,
            };
            reserve(bytes.len(), 1, room)?;
            if bytes.len() < buffer.length() {
                return broken("its data is incomplete");
            }
            buffers.push(bytes);
        }
        Ok(Data { buffers })
    }

    pub fn view(&self, view: &View) -> Check<&[u8]> {
        let bytes = self.buffers.get(view.buffer().index());
        let end = view.offset().checked_add(view.length());
        bytes
            .zip(end)
            .and_then(|(b, end)| b.get(view.offset()..end))
            .map_or_else(|| broken("its data is incomplete"), Ok)
    }

    /// `count` pieces of `size` bytes, each `stride` bytes after the one before.
    fn pieces<'a>(
        &'a self,
        view: &View,
        offset: usize,
        count: usize,
        size: usize,
        stride: usize,
    ) -> Check<impl Iterator<Item = &'a [u8]> + use<'a>> {
        let bytes = self.view(view)?;
        let end = count.checked_sub(1).and_then(|last| {
            last.checked_mul(stride)?
                .checked_add(offset)?
                .checked_add(size)
        });
        if count > 0 && end.is_none_or(|end| end > bytes.len()) {
            return broken("its data is incomplete");
        }
        Ok((0..count).map(move |i| &bytes[offset + i * stride..][..size]))
    }

    /// Reads an accessor, turning every group of `N` numbers into a `T`.
    pub fn read<T: Clone, const N: usize>(
        &self,
        a: &Accessor,
        room: &mut u64,
        make: impl Fn([f64; N]) -> T,
    ) -> Check<Vec<T>> {
        let (kind, whole) = (a.data_type(), a.normalized());
        let wide = kind.size();
        if a.dimensions().multiplicity() != N {
            return broken("some of its data has the wrong shape");
        }
        // Columns of small matrices are padded; only matrices of full numbers are used here.
        let size = wide * N;
        reserve(a.count(), size_of::<T>(), room)?;
        let take = |bytes: &[u8]| -> [f64; N] {
            std::array::from_fn(|i| number(&bytes[i * wide..][..wide], kind, whole))
        };
        let mut out: Vec<T> = match a.view() {
            Some(view) => {
                let stride = view.stride().unwrap_or(size);
                let pieces = self.pieces(&view, a.offset(), a.count(), size, stride)?;
                pieces.map(|b| make(take(b))).collect()
            }
            None => vec![make([0.0; N]); a.count()],
        };
        if let Some(sparse) = a.sparse() {
            let (places, values) = (sparse.indices(), sparse.values());
            let kind = match places.index_type() {
                IndexType::U8 => DataType::U8,
                IndexType::U16 => DataType::U16,
                IndexType::U32 => DataType::U32,
            };
            let count = sparse.count();
            let places = self.pieces(
                &places.view(),
                places.offset(),
                count,
                kind.size(),
                kind.size(),
            )?;
            let values = self.pieces(&values.view(), values.offset(), count, size, size)?;
            for (place, value) in places.zip(values) {
                match out.get_mut(number(place, kind, false) as usize) {
                    Some(old) => *old = make(take(value)),
                    None => return broken("some of its data has the wrong shape"),
                }
            }
        }
        Ok(out)
    }

    pub fn floats<const N: usize>(&self, a: &Accessor, room: &mut u64) -> Check<Vec<[f32; N]>> {
        let all = self.read(a, room, |v: [f64; N]| v.map(|n| n as f32))?;
        if all.iter().flatten().all(|n| n.is_finite()) {
            Ok(all)
        } else {
            broken("some of its numbers are infinite or not numbers")
        }
    }
}

fn number(b: &[u8], kind: DataType, whole: bool) -> f64 {
    let (n, most) = match (kind, b) {
        (DataType::I8, &[a]) => (f64::from(a as i8), 127.0),
        (DataType::U8, &[a]) => (f64::from(a), 255.0),
        (DataType::I16, &[a, b]) => (f64::from(i16::from_le_bytes([a, b])), 32767.0),
        (DataType::U16, &[a, b]) => (f64::from(u16::from_le_bytes([a, b])), 65535.0),
        (DataType::U32, &[a, b, c, d]) => (f64::from(u32::from_le_bytes([a, b, c, d])), 1.0),
        (DataType::F32, &[a, b, c, d]) => {
            return f64::from(f32::from_le_bytes([a, b, c, d]));
        }
        _ => return 0.0,
    };
    if whole { (n / most).max(-1.0) } else { n }
}

/// The bytes of a file that the model names, or of data written into its text.
pub fn file(uri: &str, read: &dyn Fn(&str) -> Result<Vec<u8>, String>) -> Check<Vec<u8>> {
    if let Some(rest) = uri.strip_prefix("data:") {
        let text = rest.split_once(";base64,").map(|(_, text)| text);
        return text
            .and_then(base64)
            .map_or_else(|| broken("the data inside it cannot be read"), Ok);
    }
    if uri.contains("://") {
        return Err((
            format!("needs a file from the internet, {uri}"),
            "Download that file yourself, and export the model as one .glb file".into(),
        ));
    }
    let name = plain(uri);
    read(&name).map_err(|e| {
        (
            format!("needs the file {name}, which cannot be opened: {e}"),
            "Put it where the model expects it, or export the model as one .glb file".into(),
        )
    })
}

/// Turns `my%20file` into `my file`.
fn plain(uri: &str) -> String {
    let (mut out, bytes, mut i) = (vec![], uri.as_bytes(), 0);
    while i < bytes.len() {
        let hex = uri
            .get(i + 1..i + 3)
            .and_then(|h| u8::from_str_radix(h, 16).ok());
        match hex.filter(|_| bytes[i] == b'%') {
            Some(b) => {
                out.push(b);
                i += 3;
            }
            None => {
                out.push(bytes[i]);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn base64(text: &str) -> Option<Vec<u8>> {
    let (mut out, mut hold, mut have) = (Vec::with_capacity(text.len() / 4 * 3), 0u32, 0);
    for b in text.trim_end_matches('=').bytes() {
        let six = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        hold = hold << 6 | u32::from(six);
        have += 6;
        if have >= 8 {
            have -= 8;
            out.push((hold >> have) as u8);
        }
    }
    Some(out)
}
