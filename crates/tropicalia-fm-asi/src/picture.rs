//! Pictures for the wheel icon: any image Windows can decode (PNG, JPEG), cropped to its middle square and scaled to
//! 256 x 256 RGBA8, with Windows' own imaging API.

use crate::game::addr::ICON_SIDE;

const SIDE: u32 = ICON_SIDE as u32;

/// Scaled size and offset that crop a `w` x `h` picture to its middle square of `SIDE` pixels:
/// (scaled width, scaled height, x, y).
pub fn crop(w: u32, h: u32) -> (u32, u32, u32, u32) {
    let short = w.min(h).max(1) as u64;
    let sw = ((w as u64 * SIDE as u64 + short / 2) / short).max(SIDE as u64) as u32;
    let sh = ((h as u64 * SIDE as u64 + short / 2) / short).max(SIDE as u64) as u32;
    (sw, sh, (sw - SIDE) / 2, (sh - SIDE) / 2)
}

/// FNV-1a over the bytes (to tell pictures apart cheaply).
pub fn fingerprint(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &b| (h ^ b as u64).wrapping_mul(0x0100_0000_01b3))
}

#[cfg(windows)]
pub use live::*;

#[cfg(windows)]
mod live {
    use super::*;
    use crate::game::addr::ICON_BYTES;

    const MAX_SIDE: u32 = 8192;
    use crate::media::wait;
    use std::time::{Duration, Instant};
    use windows::Graphics::Imaging::{
        BitmapAlphaMode, BitmapBounds, BitmapDecoder, BitmapInterpolationMode, BitmapPixelFormat, BitmapTransform,
        ColorManagementMode, ExifOrientationMode,
    };
    use windows::Storage::Streams::{DataWriter, IRandomAccessStream, InMemoryRandomAccessStream};
    use windows_core::Interface;
    use windows_future::AsyncStatus;

    const T: Duration = Duration::from_secs(3);

    /// Decode `bytes` to 256 x 256 RGBA8. `opaque`: alpha forced to 255 (album covers).
    pub fn decode(bytes: &[u8], opaque: bool) -> Option<Vec<u8>> {
        crate::win::com_init();
        let stream = InMemoryRandomAccessStream::new().ok()?;
        let writer = DataWriter::CreateDataWriter(&stream).ok()?;
        writer.WriteBytes(bytes).ok()?;
        wait!(writer.StoreAsync().ok()?, T)?;
        writer.DetachStream().ok()?;
        let s: IRandomAccessStream = stream.cast().ok()?;
        s.Seek(0).ok()?;
        let dec = wait!(BitmapDecoder::CreateAsync(&s).ok()?, T)?;
        let (w, h) = (dec.PixelWidth().ok()?, dec.PixelHeight().ok()?);
        if w == 0 || h == 0 || w > MAX_SIDE || h > MAX_SIDE || w.max(h) > 4 * w.min(h) {
            return None;
        }
        let (sw, sh, x, y) = crop(w, h);
        let t = BitmapTransform::new().ok()?;
        t.SetScaledWidth(sw).ok()?;
        t.SetScaledHeight(sh).ok()?;
        t.SetInterpolationMode(BitmapInterpolationMode::Fant).ok()?;
        t.SetBounds(BitmapBounds { X: x, Y: y, Width: SIDE, Height: SIDE }).ok()?;
        let op = dec
            .GetPixelDataTransformedAsync(
                BitmapPixelFormat::Rgba8,
                BitmapAlphaMode::Straight,
                &t,
                ExifOrientationMode::IgnoreExifOrientation,
                ColorManagementMode::DoNotColorManage,
            )
            .ok()?;
        let data = wait!(op, T)?.DetachPixelData().ok()?;
        if data.len() != ICON_BYTES {
            return None;
        }
        let mut px = data.to_vec();
        if opaque {
            px.iter_mut().skip(3).step_by(4).for_each(|a| *a = 255);
        }
        Some(px)
    }

    /// The station's own icon (assets/icon.png, built in).
    pub fn station_icon() -> Option<Vec<u8>> {
        decode(include_bytes!("../../../assets/icon.png"), false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crops_to_the_middle_square() {
        assert_eq!(crop(300, 300), (256, 256, 0, 0));
        assert_eq!(crop(600, 300), (512, 256, 128, 0));
        assert_eq!(crop(300, 400), (256, 341, 0, 42));
        assert_eq!(crop(1, 1), (256, 256, 0, 0));
    }

    #[test]
    fn fingerprints_differ() {
        assert_ne!(fingerprint(b"a"), fingerprint(b"b"));
        assert_eq!(fingerprint(b""), 0xcbf2_9ce4_8422_2325);
    }

    #[cfg(windows)]
    #[test]
    fn the_built_in_icon_decodes_to_its_reference_pixels() {
        let px = station_icon().expect("decodes");
        assert_eq!(px.len(), crate::game::addr::ICON_BYTES);
        assert!(px.iter().skip(3).step_by(4).any(|&a| a < 255), "transparency kept");
    }
}
