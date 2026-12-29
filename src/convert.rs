//! Animated (or still) WebP to GIF.

use image_webp::WebPDecoder;
use std::io::Cursor;

/// Most pixels, over all frames, worth converting: about 900 frames of 1080p.
const MAX_PIXELS: u64 = 2_000_000_000;

/// The kind of picture `b` is, from its first bytes: file extension and MIME type.
pub fn picture_kind(b: &[u8]) -> Option<(&'static str, &'static str)> {
    if b.starts_with(b"GIF87a") || b.starts_with(b"GIF89a") {
        Some(("gif", "image/gif"))
    } else if b.len() >= 12 && b.starts_with(b"RIFF") && &b[8..12] == b"WEBP" {
        Some(("webp", "image/webp"))
    } else if b.starts_with(b"\x89PNG") {
        Some(("png", "image/png"))
    } else if b.starts_with(&[0xff, 0xd8, 0xff]) {
        Some(("jpg", "image/jpeg"))
    } else {
        None
    }
}

struct Shot {
    rgba: Vec<u8>,
    /// How long it shows, in the hundredths of a second GIF counts in.
    delay: u16,
}

/// Reads the animation as finished pictures, timed for GIF. Frames too short for a GIF
/// (under 2/100 s) are dropped and their time goes to the next one, so the speed stays right.
struct Shots<'a> {
    dec: WebPDecoder<Cursor<&'a [u8]>>,
    left: u32,
    elapsed_ms: u64,
    given_cs: u64,
}

impl Shots<'_> {
    fn read(&mut self) -> Result<Option<Shot>, String> {
        while self.left > 0 {
            self.left -= 1;
            let size = self.dec.output_buffer_size().ok_or("that WebP is too large")?;
            let mut buf = vec![0; size];
            let ms = if self.dec.is_animated() {
                self.dec.read_frame(&mut buf).map_err(|e| format!("that WebP is damaged: {e}"))?
            } else {
                self.dec.read_image(&mut buf).map_err(|e| format!("that WebP is damaged: {e}"))?;
                100
            };
            // Browsers show frames marked 10 ms or less for 100 ms.
            self.elapsed_ms += if ms <= 10 { 100 } else { u64::from(ms) };
            let delay = ((self.elapsed_ms + 5) / 10).saturating_sub(self.given_cs);
            if delay < 2 && self.left > 0 {
                continue;
            }
            let delay = delay.clamp(2, u64::from(u16::MAX));
            self.given_cs += delay;
            let mut rgba = if self.dec.has_alpha() {
                buf
            } else {
                buf.as_chunks::<3>().0.iter().flat_map(|p| [p[0], p[1], p[2], 255]).collect()
            };
            // GIF pixels are either there or not.
            for p in rgba.as_chunks_mut::<4>().0 {
                if p[3] < 128 {
                    p.fill(0);
                } else {
                    p[3] = 255;
                }
            }
            return Ok(Some(Shot { rgba, delay: delay as u16 }));
        }
        Ok(None)
    }
}

/// Converts at full size, keeping timing, transparency and looping.
pub fn webp_to_gif(bytes: &[u8]) -> Result<Vec<u8>, String> {
    let dec = WebPDecoder::new(Cursor::new(bytes)).map_err(|_| "that file isn't a WebP image")?;
    let (w, h) = dec.dimensions();
    let (gw, gh) = match (u16::try_from(w), u16::try_from(h)) {
        (Ok(a), Ok(b)) if a > 0 && b > 0 => (a, b),
        _ => return Err("that WebP is too large for a GIF".into()),
    };
    let frames = if dec.is_animated() { dec.num_frames().max(1) } else { 1 };
    if u64::from(w) * u64::from(h) * u64::from(frames) > MAX_PIXELS {
        return Err("that WebP is too long or too large to convert".into());
    }
    let repeat = match dec.loop_count() {
        image_webp::LoopCount::Forever => gif::Repeat::Infinite,
        image_webp::LoopCount::Times(n) if n.get() > 1 => gif::Repeat::Finite(n.get() - 1),
        image_webp::LoopCount::Times(_) => gif::Repeat::Finite(0),
    };
    let mut out = Vec::new();
    let mut enc = gif::Encoder::new(&mut out, gw, gh, &[]).map_err(|e| e.to_string())?;
    if frames > 1 && repeat != gif::Repeat::Finite(0) {
        enc.set_repeat(repeat).map_err(|e| e.to_string())?;
    }

    let workers = std::thread::available_parallelism().map_or(2, |n| n.get()).saturating_sub(1).clamp(1, 8);
    let mut shots = Shots { dec, left: frames, elapsed_ms: 0, given_cs: 0 };
    let mut cur = shots.read()?;
    // The picture already on screen, which the next frame only has to change.
    let mut screen: Option<Vec<u8>> = None;
    let mut batch: Vec<(Vec<u8>, u16, gif::DisposalMethod)> = Vec::new();
    while let Some(shot) = cur {
        let next = shots.read()?;
        // Pixels that turn transparent can only be cleared by wiping the frame afterwards.
        let wipe = next.as_ref().is_some_and(|n| {
            shot.rgba.as_chunks::<4>().0.iter().zip(n.rgba.as_chunks::<4>().0).any(|(a, b)| a[3] != 0 && b[3] == 0)
        });
        let mut changed = shot.rgba.clone();
        if let Some(prev) = &screen {
            for (p, old) in changed.as_chunks_mut::<4>().0.iter_mut().zip(prev.as_chunks::<4>().0) {
                if p == old {
                    p.fill(0);
                }
            }
        }
        let dispose = if wipe { gif::DisposalMethod::Background } else { gif::DisposalMethod::Keep };
        batch.push((changed, shot.delay, dispose));
        screen = if wipe { None } else { Some(shot.rgba) };
        cur = next;
        if batch.len() >= workers || cur.is_none() {
            let done: Vec<gif::Frame> = std::thread::scope(|s| {
                let jobs: Vec<_> = batch
                    .drain(..)
                    .map(|(mut rgba, delay, dispose)| {
                        s.spawn(move || {
                            let mut f = gif::Frame::from_rgba_speed(gw, gh, &mut rgba, 8);
                            f.delay = delay;
                            f.dispose = dispose;
                            f.make_lzw_pre_encoded();
                            f
                        })
                    })
                    .collect();
                jobs.into_iter().map(|j| j.join().map_err(|_| "converting failed".to_string())).collect::<Result<_, _>>()
            })?;
            for f in &done {
                enc.write_lzw_pre_encoded_frame(f).map_err(|e| e.to_string())?;
            }
        }
    }
    drop(enc);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn still_webp() {
        let mut webp = Vec::new();
        // Left pixel red, right one transparent.
        image_webp::WebPEncoder::new(&mut webp).encode(&[255, 0, 0, 255, 0, 0, 0, 0], 2, 1, image_webp::ColorType::Rgba8).unwrap();
        assert_eq!(picture_kind(&webp).unwrap().0, "webp");
        assert_eq!(crate::sources::image_size(&webp), Some((2, 1)));
        let out = webp_to_gif(&webp).unwrap();
        let mut o = gif::DecodeOptions::new();
        o.set_color_output(gif::ColorOutput::RGBA);
        let mut d = o.read_info(&out[..]).unwrap();
        assert_eq!((d.width(), d.height()), (2, 1));
        let f = d.read_next_frame().unwrap().unwrap();
        assert_eq!(&f.buffer[..4], &[255, 0, 0, 255]);
        assert_eq!(f.buffer[7], 0);
    }

    #[test]
    fn not_webp() {
        assert!(webp_to_gif(b"GIF89a....").is_err());
        assert!(webp_to_gif(b"RIFF\x04\0\0\0WEBP").is_err());
        assert_eq!(picture_kind(b"<html>"), None);
    }
}
