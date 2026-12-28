use std::io;
use std::path::Path;
use std::time::Duration;

use super::mp3::{Frame, first_frame};

/// 累加 frame 算出 MP3 的播放時間。開頭的 Xing / Info 標頭 frame 不是音訊，不計。
pub fn duration(path: &Path) -> io::Result<Duration> {
    let data = std::fs::read(path)?;
    let bad = || io::Error::new(io::ErrorKind::InvalidData, format!("{}: 找不到 MP3 frame", path.display()));
    let (first, f0) = first_frame(&data).ok_or_else(bad)?;
    let mut samples = 0u64;
    let mut pos = first;
    while let Some(f) = data.get(pos..).and_then(Frame::parse) {
        if pos + f.len > data.len() {
            break;
        }
        if !(pos == first && f.has_xing_tag(&data, pos)) {
            samples += f.samples as u64;
        }
        pos += f.len;
    }
    if samples == 0 {
        return Err(bad());
    }
    let nanos = u128::from(samples) * 1_000_000_000 / f0.sample_rate as u128;
    Ok(Duration::from_nanos(nanos as u64))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::testutil::{synth_mp3, write_tmp};

    #[test]
    fn info_frame_is_not_audio() {
        let want = 1000 * 1152 * 1000 / 44100; // 毫秒，捨去
        for (n, xing) in [(1000, false), (1001, true)] {
            let (_dir, p) = write_tmp(&synth_mp3(n, true, xing));
            assert_eq!(duration(&p).unwrap().as_millis(), want, "xing={xing}");
        }
        let (_dir, p) = write_tmp(b"not audio");
        assert!(duration(&p).is_err());
    }
}
