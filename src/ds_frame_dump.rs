/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */
//! Desktop launcher diagnostics. A sample is a composed game viewport before
//! swap, not a displayed panel refresh. F7 issue capture is independent.
use std::fs::OpenOptions;
use std::io::{self, BufWriter, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

const LIMIT: usize = 512 * 1024 * 1024;
const MAX_SAMPLES: usize = 16_384;
type View = (u32, u32, u32, u32);

#[derive(PartialEq, Eq)]
enum Mode {
    Periodic,
    Single,
    Burst,
    Timing,
    Pixels,
}

struct Recorder {
    dir: PathBuf,
    mode: Mode,
    previous: Option<u64>,
    remaining: u8,
    used: usize,
    started: Option<Instant>,
    samples: Vec<(u64, u64, View)>,
    pictures: Vec<Vec<u8>>,
    buffered: usize,
    stopped: bool,
}

fn recorder() -> Option<&'static Mutex<Recorder>> {
    static CONFIG: OnceLock<Option<Mutex<Recorder>>> = OnceLock::new();
    CONFIG
        .get_or_init(|| {
            let dir = PathBuf::from(std::env::var_os("TOUCHHLE_DS_FRAME_DUMP_DIR")?);
            if !dir.is_absolute() {
                return None;
            }
            let mode = std::env::var("TOUCHHLE_DS_FRAME_DUMP_MODE").ok()?;
            Some(Mutex::new(Recorder::new(dir, &mode)?))
        })
        .as_ref()
}

static REQUEST: AtomicBool = AtomicBool::new(false);

pub(crate) fn trigger() -> bool {
    if recorder().is_none() {
        return false;
    }
    REQUEST.store(true, Ordering::Relaxed);
    true
}

#[cfg(not(test))]
pub(crate) fn present(view: View, read: impl FnOnce(&mut [u8])) {
    let Some(recorder) = recorder() else { return };
    let Ok(mut r) = recorder.lock() else { return };
    if r.stopped {
        return;
    }
    let frame = crate::window::DS_FRAME_COUNTER.load(Ordering::Relaxed);
    if frame == 0 || r.previous == Some(frame) {
        return;
    }
    r.previous = Some(frame);
    let trigger = REQUEST.swap(false, Ordering::Relaxed);
    match r.tick(frame, view, Instant::now(), trigger, read) {
        Ok(Some(path)) => echo!("[DSframeDump] saved {}", path.display()),
        Ok(None) => {}
        Err(e) => {
            r.pictures.clear();
            r.stopped = true;
            echo!("[DSframeDump] stopped for this session: {}", e);
        }
    }
}

impl Recorder {
    fn new(dir: PathBuf, mode: &str) -> Option<Self> {
        Some(Self {
            dir,
            mode: match mode {
                "periodic" => Mode::Periodic,
                "single" => Mode::Single,
                "burst" => Mode::Burst,
                "timing" => Mode::Timing,
                "pixels" => Mode::Pixels,
                _ => return None,
            },
            previous: None,
            remaining: 0,
            used: 0,
            started: None,
            samples: Vec::new(),
            pictures: Vec::new(),
            buffered: 0,
            stopped: false,
        })
    }

    fn tick(
        &mut self,
        frame: u64,
        view: View,
        now: Instant,
        trigger: bool,
        read: impl FnOnce(&mut [u8]),
    ) -> io::Result<Option<PathBuf>> {
        if self.mode == Mode::Timing || self.mode == Mode::Pixels {
            // Record the pre-swap instant, then read the pixels. All writes
            // and conversions happen after the last timestamp. GL readback
            // itself still synchronizes the GPU. Timing mode never reads it.
            let pixels = self.mode == Mode::Pixels;
            if self.started.is_none() && !trigger {
                return Ok(None);
            }
            let start = *self.started.get_or_insert(now);
            let elapsed = now.duration_since(start);
            let ns = elapsed.as_nanos() as u64;
            let (duration, prefix) = if pixels {
                (2, "pixels")
            } else {
                (10, "timing")
            };
            if pixels {
                let size = Self::byte_count(view)?;
                if self.buffered + self.used + size + 54 > LIMIT
                    || self.buffered + size + 54 > 256 * 1024 * 1024
                {
                    if self.samples.is_empty() {
                        return Err(io::Error::other("512 MiB image budget reached"));
                    }
                    return self.finish(prefix);
                }
                self.pictures.push(Self::read_image(size, read)?);
                self.buffered += size + 54;
            }
            self.samples.push((frame, ns, view));
            if (trigger && self.samples.len() > 1)
                || elapsed >= Duration::from_secs(duration)
                || self.samples.len() >= MAX_SAMPLES
            {
                return self.finish(prefix);
            }
            return Ok(None);
        }
        if trigger && self.remaining == 0 {
            self.remaining = if self.mode == Mode::Burst { 12 } else { 1 };
        }
        if self.remaining == 0 && !(self.mode == Mode::Periodic && frame % 120 == 0) {
            return Ok(None);
        }
        self.remaining = self.remaining.saturating_sub(1);
        let size = Self::byte_count(view)?;
        if self.used + size + 54 > LIMIT {
            return Err(io::Error::other("512 MiB image budget reached"));
        }
        self.save_image(frame, view, Self::read_image(size, read)?)
            .map(Some)
    }

    fn finish(&mut self, prefix: &str) -> io::Result<Option<PathBuf>> {
        self.started = None;
        self.buffered = 0;
        let samples = std::mem::take(&mut self.samples);
        let pictures = std::mem::take(&mut self.pictures);
        let path = self.dir.join(format!("{prefix}-{:09}.csv", samples[0].0));
        // The CSV is the index of a complete sequence. Never advertise it
        // if a frame write failed.
        for (&(frame, _, view), bitmap) in samples.iter().zip(pictures) {
            self.save_image(frame, view, bitmap)?;
        }
        let mut file = BufWriter::new(
            OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&path)?,
        );
        writeln!(file, "game_frame,elapsed_ns,delta_ns,x,y,width,height")?;
        let mut last = 0;
        for (id, ns, (x, y, w, h)) in samples {
            writeln!(file, "{id},{ns},{},{x},{y},{w},{h}", ns - last)?;
            last = ns;
        }
        file.flush()?;
        Ok(Some(path))
    }

    fn byte_count(view: View) -> io::Result<usize> {
        let (_, _, w, h) = view;
        if w == 0 || h == 0 || w > 8192 || h > 8192 || u64::from(w) * u64::from(h) > 33_554_432 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "invalid or oversized viewport",
            ));
        }
        Ok((w as usize) * (h as usize) * 4)
    }

    fn read_image(size: usize, read: impl FnOnce(&mut [u8])) -> io::Result<Vec<u8>> {
        let mut pixels = vec![0xa5; size];
        read(&mut pixels);
        if pixels.iter().all(|v| *v == 0xa5) {
            return Err(io::Error::other("framebuffer read failed"));
        }
        Ok(pixels)
    }

    fn save_image(
        &mut self,
        frame: u64,
        (_, _, w, h): View,
        mut pixels: Vec<u8>,
    ) -> io::Result<PathBuf> {
        // A positive-height 32-bit BMP shares GL's bottom-up row order.
        let size = pixels.len();
        for pixel in pixels.chunks_exact_mut(4) {
            pixel.swap(0, 2);
            pixel[3] = 255;
        }
        let mut header = [0u8; 54];
        header[0..2].copy_from_slice(b"BM");
        header[2..6].copy_from_slice(&((size + 54) as u32).to_le_bytes());
        header[10] = 54;
        header[14] = 40;
        header[18..22].copy_from_slice(&w.to_le_bytes());
        header[22..26].copy_from_slice(&h.to_le_bytes());
        header[26] = 1;
        header[28] = 32;
        let path = self.dir.join(format!("frame-{frame:09}.bmp"));
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)?;
        file.write_all(&header)?;
        file.write_all(&pixels)?;
        file.flush()?;
        self.used += size + 54;
        Ok(path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn setup(mode: &str) -> Recorder {
        let dir = std::env::temp_dir().join(format!(
            "ds-dump-{}-{}-{}",
            std::process::id(),
            mode,
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&dir).unwrap();
        Recorder::new(dir, mode).unwrap()
    }
    const VIEW: View = (0, 0, 3, 1);
    fn fill(buf: &mut [u8]) {
        buf.fill(0);
        buf[0..4].copy_from_slice(&[10, 20, 30, 0]);
    }
    fn no_image(_: &mut [u8]) {
        panic!("unexpected GL readback")
    }
    #[test]
    fn sizes_budget_and_no_clobber() {
        let mut r = setup("single");
        let now = Instant::now();
        assert!(r.tick(1, VIEW, now, false, no_image).unwrap().is_none());
        assert!(r.tick(2, (0, 0, 0, 0), now, true, no_image).is_err());
        assert!(r.tick(3, (0, 0, 8192, 8192), now, true, no_image).is_err());
        let path = r.tick(4, VIEW, now, true, fill).unwrap().unwrap();
        let bmp = std::fs::read(&path).unwrap();
        assert_eq!(bmp.len(), 66);
        assert_eq!(&bmp[54..58], &[30, 20, 10, 255]);
        assert!(r.tick(4, VIEW, now, true, fill).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), bmp);
        r.used = LIMIT - 1;
        assert!(r.tick(5, VIEW, now, true, no_image).is_err());
        std::fs::remove_file(path).unwrap();
        std::fs::remove_dir(r.dir).unwrap();
    }
    #[test]
    fn every_120_and_burst_are_bounded() {
        for mode in ["burst", "periodic"] {
            let mut r = setup(mode);
            let mut got = vec![];
            for id in 1..=241 {
                if let Some(path) = r
                    .tick(
                        id,
                        VIEW,
                        Instant::now(),
                        mode == "burst" && (id == 7 || id == 8),
                        fill,
                    )
                    .unwrap()
                {
                    got.push(id);
                    std::fs::remove_file(path).unwrap();
                }
            }
            let expected: Vec<u64> = if mode == "burst" {
                (7..19).collect()
            } else {
                vec![120, 240]
            };
            assert_eq!(got, expected);
            std::fs::remove_dir(r.dir).unwrap();
        }
    }
    #[test]
    fn timing_never_reads_pixels_and_uses_real_deltas() {
        let mut r = setup("timing");
        let now = Instant::now();
        for i in 0..3600 {
            assert!(r
                .tick(
                    1 + i,
                    VIEW,
                    now + Duration::from_nanos(i * 1_000_000_000 / 360),
                    i == 0,
                    no_image
                )
                .unwrap()
                .is_none());
        }
        let path = r
            .tick(3601, VIEW, now + Duration::from_secs(10), false, no_image)
            .unwrap()
            .unwrap();
        let csv = std::fs::read_to_string(&path).unwrap();
        assert_eq!(csv.lines().count(), 3602);
        assert_eq!(
            csv.lines().last().unwrap(),
            "3601,10000000000,2777778,0,0,3,1"
        );
        std::fs::remove_file(path).unwrap();
        std::fs::remove_dir(r.dir).unwrap();
    }
    #[test]
    fn pixels_flush_after_sampling_and_allow_early_stop() {
        let mut r = setup("pixels");
        let now = Instant::now();
        r.tick(100, VIEW, now, true, fill).unwrap();
        r.tick(101, VIEW, now + Duration::from_millis(4), false, fill)
            .unwrap();
        assert_eq!(std::fs::read_dir(&r.dir).unwrap().count(), 0);
        let path = r
            .tick(102, VIEW, now + Duration::from_millis(8), true, fill)
            .unwrap()
            .unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap().lines().count(), 4);
        assert_eq!(r.used, 198);
        for i in 100..103 {
            std::fs::remove_file(r.dir.join(format!("frame-{i:09}.bmp"))).unwrap();
        }
        std::fs::remove_file(path).unwrap();
        std::fs::remove_dir(r.dir).unwrap();
    }
}
