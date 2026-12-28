//! Plays videos with Windows' own decoder. Its files are missing from some editions of
//! Windows, so they are only looked for when a video is opened.
use super::Frame;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use std::time::Duration;
use windows::core::{s, w, Interface, Result, GUID, HRESULT, PCSTR, PCWSTR};
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32};

const STREAM: u32 = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
const WIDEST: u32 = 1920;

pub struct Video {
    reader: IMFSourceReader,
    size: [usize; 2],
    /// Bytes from one line to the next, when the picture's memory doesn't say.
    stride: i32,
    /// Quarter turns it needs, clockwise.
    turns: u32,
    /// Time taken by the loops so far, and the end of the newest frame in this one.
    before: i64,
    end: i64,
    shown: usize,
}

type Startup = unsafe extern "system" fn(u32, u32) -> HRESULT;
type Attributes = unsafe extern "system" fn(*mut Option<IMFAttributes>, u32) -> HRESULT;
type MediaType = unsafe extern "system" fn(*mut Option<IMFMediaType>) -> HRESULT;
type Reader = unsafe extern "system" fn(PCWSTR, *mut core::ffi::c_void, *mut Option<IMFSourceReader>) -> HRESULT;

unsafe fn find<T: Copy>(file: PCWSTR, name: PCSTR) -> Option<T> {
    let f = GetProcAddress(LoadLibraryExW(file, None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?, name)?;
    Some(std::mem::transmute_copy(&f))
}

impl Video {
    pub fn open(path: &Path) -> std::result::Result<Video, String> {
        let parts = unsafe {
            let p = w!("mfplat.dll");
            (|| Some((find::<Startup>(p, s!("MFStartup"))?, find::<Attributes>(p, s!("MFCreateAttributes"))?, find::<MediaType>(p, s!("MFCreateMediaType"))?, find::<Reader>(w!("mfreadwrite.dll"), s!("MFCreateSourceReaderFromURL"))?)))()
        };
        let Some(parts) = parts else {
            return Err("needs Windows' Media Feature Pack. Add it in Windows Settings, under Optional features, or use a GIF".into());
        };
        unsafe { Self::begin(path, parts) }.map_err(|_| "can't be played by Windows. Save it as an MP4 (H.264) and try again".into())
    }

    unsafe fn begin(path: &Path, (startup, attributes, media_type, reader): (Startup, Attributes, MediaType, Reader)) -> Result<Video> {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        // Counted by Windows, and undone when SongLight closes.
        startup(MF_VERSION, MFSTARTUP_LITE).ok()?;
        let missing = || windows::core::Error::from(windows::Win32::Foundation::E_POINTER);
        let mut a = None;
        attributes(&mut a, 1).ok()?;
        let a = a.ok_or_else(missing)?;
        // Changes the colours and size for us.
        a.SetUINT32(&MF_SOURCE_READER_ENABLE_ADVANCED_VIDEO_PROCESSING, 1)?;
        let name: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
        let mut r = None;
        reader(PCWSTR(name.as_ptr()), a.as_raw(), &mut r).ok()?;
        let r = r.ok_or_else(missing)?;
        // The clip's own sound would get in the way of the music.
        r.SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false)?;
        r.SetStreamSelection(STREAM, true)?;
        let native = r.GetNativeMediaType(STREAM, 0)?;
        let of = |t: &IMFMediaType| t.GetUINT64(&MF_MT_FRAME_SIZE).map(|s| ((s >> 32) as u32, s as u32));
        let (w, h) = of(&native)?;
        let mut m = None;
        media_type(&mut m).ok()?;
        let m = m.ok_or_else(missing)?;
        m.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
        m.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32)?;
        let longest = w.max(h);
        if longest > WIDEST {
            let fit = |v: u32| (v as u64 * WIDEST as u64 / longest as u64) as u32 & !1;
            m.SetUINT64(&MF_MT_FRAME_SIZE, (fit(w) as u64) << 32 | fit(h) as u64)?;
        }
        r.SetCurrentMediaType(STREAM, None, &m)?;
        let mut v = Video { reader: r, size: [0; 2], stride: 0, turns: 0, before: 0, end: 0, shown: 0 };
        v.learn()?;
        Ok(v)
    }

    /// Notes the shape of the frames to come.
    unsafe fn learn(&mut self) -> Result<()> {
        let t = self.reader.GetCurrentMediaType(STREAM)?;
        let s = t.GetUINT64(&MF_MT_FRAME_SIZE)?;
        self.size = [(s >> 32) as usize, s as u32 as usize];
        self.stride = t.GetUINT32(&MF_MT_DEFAULT_STRIDE).map_or(self.size[0] as i32 * 4, |s| s as i32);
        // Phones film sideways and leave a note of how to turn it. It counts anticlockwise.
        self.turns = (4 - t.GetUINT32(&MF_MT_VIDEO_ROTATION).unwrap_or(0) / 90 % 4) % 4;
        Ok(())
    }

    pub fn next(&mut self) -> std::result::Result<Frame, String> {
        unsafe { self.read() }.map_err(|e| format!("stopped playing ({})", crate::why(&e)))
    }

    unsafe fn read(&mut self) -> Result<Frame> {
        loop {
            let (mut flags, mut at, mut sample) = (0u32, 0i64, None);
            self.reader.ReadSample(STREAM, 0, None, Some(&mut flags), Some(&mut at), Some(&mut sample))?;
            if flags & MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED.0 as u32 != 0 {
                self.learn()?;
            }
            if let Some(s) = sample {
                let long = s.GetSampleDuration().ok().filter(|d| *d > 0).unwrap_or(333_333);
                let time = self.before + at.max(0);
                self.end = self.end.max(at.max(0) + long);
                self.shown += 1;
                let (size, dots) = self.copy(&s)?;
                // Windows counts in ten-millionths of a second.
                return Ok(Frame { size, dots, at: Duration::from_nanos(time as u64 * 100) });
            }
            if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 {
                if self.shown == 0 {
                    return Err(windows::Win32::Foundation::E_FAIL.into());
                }
                (self.before, self.end, self.shown) = (self.before + self.end, 0, 0);
                self.reader.SetCurrentPosition(&GUID::zeroed(), &0i64.into())?;
            }
        }
    }

    unsafe fn copy(&self, s: &IMFSample) -> Result<([usize; 2], Vec<u8>)> {
        let [w, h] = self.size;
        let b = s.ConvertToContiguousBuffer()?;
        if let Ok(flat) = b.cast::<IMF2DBuffer>() {
            let (mut top, mut stride) = (std::ptr::null_mut(), 0);
            flat.Lock2D(&mut top, &mut stride)?;
            let out = turned(top, stride as isize, w, h, self.turns);
            flat.Unlock2D()?;
            return Ok(out);
        }
        let (mut start, mut len) = (std::ptr::null_mut(), 0);
        b.Lock(&mut start, None, Some(&mut len))?;
        let step = self.stride as isize;
        let whole = step.unsigned_abs() >= w * 4 && len as usize >= step.unsigned_abs() * h;
        let out = whole.then(|| {
            // Below nothing, the lines are stored from the bottom up.
            let top = if step < 0 { start.offset(-step * (h as isize - 1)) } else { start };
            turned(top, step, w, h, self.turns)
        });
        b.Unlock()?;
        out.ok_or_else(|| windows::Win32::Foundation::E_FAIL.into())
    }
}

/// Copies a picture stored as blue, green, red and nothing, turning it clockwise.
unsafe fn turned(top: *const u8, stride: isize, w: usize, h: usize, turns: u32) -> ([usize; 2], Vec<u8>) {
    let size = if turns % 2 == 1 { [h, w] } else { [w, h] };
    let mut out = vec![255u8; w * h * 4];
    for y in 0..h {
        let line = std::slice::from_raw_parts(top.offset(stride * y as isize), w * 4);
        for (x, d) in line.chunks_exact(4).enumerate() {
            let i = match turns {
                0 => y * w + x,
                1 => x * h + (h - 1 - y),
                2 => (h - 1 - y) * w + (w - 1 - x),
                _ => (w - 1 - x) * h + y,
            };
            out[i * 4..i * 4 + 3].copy_from_slice(&[d[2], d[1], d[0]]);
        }
    }
    (size, out)
}
