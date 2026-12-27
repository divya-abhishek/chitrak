//! Media Foundation, the encoder built into Windows.
//!
//! We write the MP4 ourselves, because Windows rounds 30000/1001 to 29.97.

use crate::{VideoSpec, mp4::Mp4Writer};
use std::{fs::File, io::BufWriter, mem::ManuallyDrop, path::Path};
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
};
use windows::Win32::System::Variant::VARIANT;
use windows::core::{GUID, Interface};

/// Keeps COM and Media Foundation running while in scope.
struct Session {
    com: bool,
    media: bool,
}

impl Session {
    fn start() -> windows::core::Result<Self> {
        // SAFETY: both calls are paired with their shutdown in `drop`. COM may
        // already run in another mode on this thread; that is fine to share.
        let com = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok();
        let mut session = Self { com, media: false };
        unsafe { MFStartup(MF_VERSION, MFSTARTUP_NOSOCKET) }?;
        session.media = true;
        Ok(session)
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        // SAFETY: each shutdown matches one successful start.
        unsafe {
            if self.media {
                let _ = MFShutdown();
            }
            if self.com {
                CoUninitialize();
            }
        }
    }
}

pub fn encode(
    path: &Path,
    spec: VideoSpec,
    frames: u32,
    nv12: &mut dyn FnMut(u32) -> Result<Vec<u8>, String>,
) -> Result<(), String> {
    let explain = |e: windows::core::Error| format!("the Windows video encoder failed: {e}");
    let disk = |e: std::io::Error| format!("cannot write {}: {e}", path.display());
    let _session = Session::start().map_err(explain)?;
    let encoder = Encoder::open(spec).map_err(explain)?;
    let file = BufWriter::new(File::create(path).map_err(disk)?);
    let mut mp4 = Mp4Writer::new(file, spec).map_err(disk)?;
    // Windows counts time in units of 100 nanoseconds. This only guides the
    // encoder: the MP4 stores the exact frame rate.
    let time = |n: u32| {
        (u128::from(n) * 10_000_000 * u128::from(spec.fps_den) / u128::from(spec.fps_num)) as i64
    };
    let mut last = -1;
    let mut save = |(at, data): (i64, Vec<u8>)| {
        if at <= last {
            return Err("the Windows video encoder returned frames out of order".to_string());
        }
        last = at;
        mp4.add_frame(&data).map_err(disk)
    };
    for n in 0..frames {
        let data = nv12(n)?;
        encoder
            .push(&data, time(n), time(n + 1) - time(n))
            .map_err(explain)?;
        while let Some(packet) = encoder.pull().map_err(explain)? {
            save(packet)?;
        }
    }
    encoder.drain().map_err(explain)?;
    while let Some(packet) = encoder.pull().map_err(explain)? {
        save(packet)?;
    }
    let written = mp4.finish().map_err(disk)?;
    if written != frames {
        return Err(format!(
            "the Windows video encoder returned {written} of {frames} frames"
        ));
    }
    Ok(())
}

fn media_type(spec: VideoSpec) -> windows::core::Result<IMFMediaType> {
    let pair = |a: u32, b: u32| u64::from(a) << 32 | u64::from(b);
    // SAFETY: plain attribute setters on an object we own.
    unsafe {
        let t = MFCreateMediaType()?;
        t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
        t.SetUINT64(&MF_MT_FRAME_SIZE, pair(spec.width, spec.height))?;
        t.SetUINT64(&MF_MT_FRAME_RATE, pair(spec.fps_num, spec.fps_den))?;
        t.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pair(1, 1))?;
        t.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
        t.SetUINT32(&MF_MT_VIDEO_PRIMARIES, MFVideoPrimaries_BT709.0 as u32)?;
        t.SetUINT32(&MF_MT_TRANSFER_FUNCTION, MFVideoTransFunc_709.0 as u32)?;
        t.SetUINT32(&MF_MT_YUV_MATRIX, MFVideoTransferMatrix_BT709.0 as u32)?;
        t.SetUINT32(&MF_MT_VIDEO_NOMINAL_RANGE, MFNominalRange_16_235.0 as u32)?;
        Ok(t)
    }
}

/// Microsoft's H.264 encoder, part of Windows.
const H264_ENCODER: GUID = GUID::from_u128(0x6ca50344_051a_4ded_9779_a43305165e35);

struct Encoder {
    transform: IMFTransform,
    output_size: u32,
}

impl Encoder {
    fn open(spec: VideoSpec) -> windows::core::Result<Self> {
        // SAFETY: COM runs for as long as the session in `encode`, and every
        // object here is owned by us.
        unsafe {
            let transform: IMFTransform =
                CoCreateInstance(&H264_ENCODER, None, CLSCTX_INPROC_SERVER)?;
            let output = media_type(spec)?;
            output.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_H264)?;
            // Windows wants a number here, but ignores it when the quality is fixed.
            output.SetUINT32(&MF_MT_AVG_BITRATE, 20_000_000)?;
            output.SetUINT32(&MF_MT_MPEG2_PROFILE, eAVEncH264VProfile_High.0 as u32)?;
            // Without this the encoder stores frames out of display order.
            let settings: ICodecAPI = transform.cast()?;
            settings.SetValue(&CODECAPI_AVEncMPVDefaultBPictureCount, &VARIANT::from(0u32))?;
            // A fixed amount of data would make busy pictures worse and worse.
            let mode = eAVEncCommonRateControlMode_Quality.0 as u32;
            settings.SetValue(&CODECAPI_AVEncCommonRateControlMode, &VARIANT::from(mode))?;
            settings.SetValue(&CODECAPI_AVEncCommonQuality, &VARIANT::from(spec.quality))?;
            transform.SetOutputType(0, &output, 0)?;
            let input = media_type(spec)?;
            input.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_NV12)?;
            input.SetUINT32(&MF_MT_DEFAULT_STRIDE, spec.width)?;
            transform.SetInputType(0, &input, 0)?;
            let output_size = transform.GetOutputStreamInfo(0)?.cbSize;
            transform.ProcessMessage(MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, 0)?;
            transform.ProcessMessage(MFT_MESSAGE_NOTIFY_START_OF_STREAM, 0)?;
            Ok(Self {
                transform,
                output_size,
            })
        }
    }

    fn push(&self, data: &[u8], at: i64, lasts: i64) -> windows::core::Result<()> {
        let size = data.len() as u32;
        // SAFETY: the buffer holds `size` bytes, and we write exactly that
        // many between Lock and Unlock.
        unsafe {
            let buffer = MFCreateMemoryBuffer(size)?;
            let mut to = std::ptr::null_mut();
            buffer.Lock(&mut to, None, None)?;
            std::ptr::copy_nonoverlapping(data.as_ptr(), to, data.len());
            buffer.Unlock()?;
            buffer.SetCurrentLength(size)?;
            let sample = MFCreateSample()?;
            sample.AddBuffer(&buffer)?;
            sample.SetSampleTime(at)?;
            sample.SetSampleDuration(lasts)?;
            self.transform.ProcessInput(0, &sample, 0)
        }
    }

    fn drain(&self) -> windows::core::Result<()> {
        // SAFETY: plain messages to a transform we own.
        unsafe {
            self.transform
                .ProcessMessage(MFT_MESSAGE_NOTIFY_END_OF_STREAM, 0)?;
            self.transform.ProcessMessage(MFT_MESSAGE_COMMAND_DRAIN, 0)
        }
    }

    /// The next finished frame and its time, or `None` if more input is needed.
    fn pull(&self) -> windows::core::Result<Option<(i64, Vec<u8>)>> {
        // SAFETY: the encoder fills a sample that we own. The two fields that
        // are not released automatically are taken back right after the call,
        // and the locked bytes are copied before Unlock.
        unsafe {
            let sample = MFCreateSample()?;
            sample.AddBuffer(&MFCreateMemoryBuffer(self.output_size)?)?;
            let mut out = [MFT_OUTPUT_DATA_BUFFER {
                pSample: ManuallyDrop::new(Some(sample)),
                ..Default::default()
            }];
            let mut status = 0;
            let result = self.transform.ProcessOutput(0, &mut out, &mut status);
            let sample = ManuallyDrop::take(&mut out[0].pSample);
            drop(ManuallyDrop::take(&mut out[0].pEvents));
            match result {
                Err(e) if e.code() == MF_E_TRANSFORM_NEED_MORE_INPUT => return Ok(None),
                other => other?,
            }
            let sample = sample.ok_or_else(windows::core::Error::empty)?;
            let buffer = sample.ConvertToContiguousBuffer()?;
            let (mut from, mut size) = (std::ptr::null_mut(), 0);
            buffer.Lock(&mut from, None, Some(&mut size))?;
            let data = std::slice::from_raw_parts(from, size as usize).to_vec();
            buffer.Unlock()?;
            Ok(Some((sample.GetSampleTime()?, data)))
        }
    }
}
