//! MPEG frame 解析與補頭計畫（[`Plan`]）。

use std::io::{self, Cursor, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

use tokio::io::{AsyncRead, AsyncReadExt, AsyncSeekExt};

/// kbps，MPEG1 / MPEG2(.5) Layer III。
const BITRATE1: [usize; 16] = [0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320, 0];
const BITRATE2: [usize; 16] = [0, 8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160, 0];
const SAMPLE_RATE1: [usize; 3] = [44100, 48000, 32000];
/// 超過就原樣提供，不整檔讀進記憶體。
const MAX_SCAN_SIZE: u64 = 512 << 20;

#[derive(Clone, Copy)]
pub(super) struct Frame {
    /// 整個 frame 的 bytes 數。
    pub len: usize,
    pub samples: usize,
    pub sample_rate: usize,
    mpeg1: bool,
    mono: bool,
    header: [u8; 4],
    bitrate_index: usize,
}

impl Frame {
    /// 解析 `b` 開頭的 MPEG audio Layer III frame header。
    pub fn parse(b: &[u8]) -> Option<Self> {
        let header: [u8; 4] = b.get(..4)?.try_into().ok()?;
        if header[0] != 0xFF || header[1] & 0xE0 != 0xE0 {
            return None;
        }
        let version = (header[1] >> 3) & 3; // 3 = MPEG1, 2 = MPEG2, 0 = MPEG2.5
        let layer = (header[1] >> 1) & 3;
        let bitrate_index = usize::from(header[2] >> 4);
        let si = usize::from((header[2] >> 2) & 3);
        // 保留的版本、不是 Layer III、free / 壞掉的位元率或取樣率
        if version == 1 || layer != 1 || bitrate_index == 0 || bitrate_index == 15 || si == 3 {
            return None;
        }
        let mpeg1 = version == 3;
        let sample_rate = SAMPLE_RATE1[si] / match version {
            3 => 1,
            2 => 2,
            _ => 4,
        };
        let mut f = Frame {
            len: 0,
            samples: if mpeg1 { 1152 } else { 576 },
            sample_rate,
            mpeg1,
            mono: header[3] >> 6 == 3,
            header,
            bitrate_index,
        };
        f.len = f.len_at(bitrate_index) + usize::from((header[2] >> 1) & 1);
        (f.len >= 4).then_some(f)
    }

    /// 該位元率下不含 padding 的長度。
    fn len_at(&self, index: usize) -> usize {
        let table = if self.mpeg1 { &BITRATE1 } else { &BITRATE2 };
        self.samples / 8 * table[index] * 1000 / self.sample_rate
    }

    pub fn side_info(&self) -> usize {
        match (self.mpeg1, self.mono) {
            (true, true) => 17,
            (true, false) => 32,
            (false, true) => 9,
            (false, false) => 17,
        }
    }

    /// Xing / Info 標記（若有）在 frame 起點 `at` 的 side info 之後。
    pub fn has_xing_tag(&self, data: &[u8], at: usize) -> bool {
        let off = at + 4 + self.side_info();
        matches!(data.get(off..off + 4), Some(b"Xing" | b"Info"))
    }
}

/// 開頭 ID3v2 標籤的長度（沒有就是 0）。
pub(super) fn id3v2_len(b: &[u8]) -> usize {
    if b.len() < 10 || &b[..3] != b"ID3" {
        return 0;
    }
    let n = b[6..10].iter().fold(0, |n, &x| n << 7 | usize::from(x & 0x7F));
    n + 10 + if b[5] & 0x10 != 0 { 10 } else { 0 } // footer
}

/// 第一個「後面緊接著另一個 frame」的 frame；容許前面有一點雜訊。
pub(super) fn first_frame(data: &[u8]) -> Option<(usize, Frame)> {
    let start = id3v2_len(data);
    (start..data.len().saturating_sub(4).min(start.saturating_add(4096))).find_map(|i| {
        let f = Frame::parse(&data[i..])?;
        Frame::parse(data.get(i + f.len..)?)?;
        Some((i, f))
    })
}

/// 提供一個檔案的方式：`head` 接上檔案的 `[off, off + n)`。原樣提供時 `head` 是空的。
#[derive(Debug)]
pub struct Plan {
    pub head: Vec<u8>,
    pub off: u64,
    pub n: u64,
    /// 有補標頭。
    #[cfg_attr(not(test), allow(dead_code))]
    pub fixed: bool,
    pub mtime: SystemTime,
}

impl Plan {
    /// 提供出去的總長度。
    pub fn size(&self) -> u64 {
        self.head.len() as u64 + self.n
    }

    /// 提供內容中 `[start, start + len)` 的讀取器。
    pub async fn open_range(&self, path: &Path, start: u64, len: u64) -> io::Result<impl AsyncRead + Send + 'static> {
        let head_len = self.head.len() as u64;
        let from = start.min(head_len) as usize;
        let to = start.saturating_add(len).min(head_len) as usize;
        let head = Cursor::new(self.head[from..to].to_vec());
        let mut file = tokio::fs::File::open(path).await?;
        file.seek(SeekFrom::Start(self.off + start.saturating_sub(head_len))).await?;
        Ok(head.chain(file.take(len - (to - from) as u64)))
    }
}

/// 檢查音檔。不是「沒有 Xing / Info / VBRI 標頭的一般 MP3」就原樣提供。
pub fn build_plan(path: &Path) -> io::Result<Plan> {
    let meta = std::fs::metadata(path)?;
    let plain = Plan { head: Vec::new(), off: 0, n: meta.len(), fixed: false, mtime: meta.modified()? };
    if meta.len() > MAX_SCAN_SIZE {
        return Ok(plain);
    }
    let data = std::fs::read(path)?;
    Ok(fix(&data, plain.mtime).unwrap_or(plain))
}

/// 需要且能夠補標頭才回 Some。
fn fix(data: &[u8], mtime: SystemTime) -> Option<Plan> {
    let (first, f0) = first_frame(data)?;
    if f0.has_xing_tag(data, first) || data.get(first + 36..first + 40) == Some(b"VBRI") {
        return None;
    }
    let mut offsets = Vec::new();
    let mut per_index = [0usize; 16];
    let mut pos = first;
    while let Some(f) = data.get(pos..).and_then(Frame::parse) {
        if pos + f.len > data.len() {
            break;
        }
        per_index[f.bitrate_index] += 1;
        offsets.push(pos);
        pos += f.len;
    }
    if offsets.len() < 100 {
        return None;
    }
    // 語料裡有整檔固定位元率、只有一個 frame 不同的檔；當成 VBR 套 TOC 會偏掉近 2 秒
    let cbr = per_index.iter().max().is_some_and(|&n| n * 100 >= offsets.len() * 99);
    let audio_bytes = pos - first;
    let head = tag_frame(f0, cbr, audio_bytes, &offsets)?;
    Some(Plan { head, off: first as u64, n: audio_bytes as u64, fixed: true, mtime })
}

/// 用 `f0` 的串流參數做出標頭 frame。
///
/// CBR 只放 frames + bytes：解碼器會線性跳轉，剛好精確。TOC 在這裡反而有害，
/// 它的刻度是檔案的 1/256（17 分鐘的講道約 4 秒）。VBR 另外帶真實的 TOC。
///
/// 標記一律用 `Xing`。CBR 照慣例該用 `Info`（原 Go 版如此），但 WebKit（Safari）看到 `Info`
/// 會改用標稱位元率估時間，17 分鐘處偏約 5 秒；`Xing` 在 WebKit 和 Chromium 都準。
fn tag_frame(f0: Frame, cbr: bool, audio_bytes: usize, offsets: &[usize]) -> Option<Vec<u8>> {
    let toc_len = if cbr { 0 } else { 100 };
    let need = 4 + f0.side_info() + 16 + toc_len;
    // 第一個 frame 太小放不下時，調高（無關緊要的）位元率
    let index = (f0.bitrate_index..=14).find(|&i| f0.len_at(i) >= need)?;
    let len = f0.len_at(index);

    let mut header = f0.header;
    header[1] |= 1; // 無 CRC
    header[2] = header[2] & 0x0F | (index as u8) << 4;
    header[2] &= !0x02; // 無 padding

    let mut buf = vec![0u8; len];
    buf[..4].copy_from_slice(&header);
    let o = 4 + f0.side_info();
    let flags: u32 = if cbr { 0x03 } else { 0x07 };
    buf[o..o + 4].copy_from_slice(b"Xing");
    buf[o + 4..o + 8].copy_from_slice(&flags.to_be_bytes());
    buf[o + 8..o + 12].copy_from_slice(&(offsets.len() as u32).to_be_bytes());
    buf[o + 12..o + 16].copy_from_slice(&((audio_bytes + len) as u32).to_be_bytes());
    for i in 0..toc_len {
        let at = offsets[i * offsets.len() / 100] - offsets[0];
        buf[o + 16 + i] = (256 * at / audio_bytes).min(255) as u8;
    }
    Some(buf)
}

type CacheKey = (PathBuf, SystemTime, u64);

/// 依（路徑、mtime、大小）記住最後一個檔案的計畫。會讀整個檔，請在 blocking 執行緒呼叫。
#[derive(Default)]
pub struct Cache(Mutex<Option<(CacheKey, Arc<Plan>)>>);

impl Cache {
    pub fn get(&self, path: &Path) -> io::Result<Arc<Plan>> {
        let meta = std::fs::metadata(path)?;
        let key = (path.to_path_buf(), meta.modified()?, meta.len());
        let mut last = self.0.lock().unwrap();
        if let Some((k, plan)) = last.as_ref()
            && *k == key
        {
            return Ok(plan.clone());
        }
        let plan = Arc::new(build_plan(path)?);
        *last = Some((key, plan.clone()));
        Ok(plan)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::testutil::{synth_mp3, write_tmp};

    async fn read(plan: &Plan, path: &Path, start: u64, len: u64) -> Vec<u8> {
        let mut out = Vec::new();
        plan.open_range(path, start, len).await.unwrap().read_to_end(&mut out).await.unwrap();
        out
    }

    fn be32(b: &[u8], at: usize) -> u32 {
        u32::from_be_bytes(b[at..at + 4].try_into().unwrap())
    }

    #[tokio::test]
    async fn fixed_stream_has_tag_and_same_audio() {
        let src = synth_mp3(1000, true, false);
        let (_dir, p) = write_tmp(&src);
        let plan = build_plan(&p).unwrap();
        assert!(plan.fixed);
        let out = read(&plan, &p, 0, plan.size()).await;
        assert_eq!(out.len() as u64, plan.size());
        let head = plan.head.len();
        assert_eq!(&out[21..25], b"Xing");
        assert_eq!(be32(&out, 25), 3, "CBR 只放 frames | bytes");
        assert_eq!(be32(&out, 29), 1000);
        assert_eq!(be32(&out, 33) as usize, 1000 * 156 + head);
        assert_eq!(out[head..], src[20..]); // 去掉 ID3
        assert_eq!(Frame::parse(&out).unwrap().len, head);
    }

    #[tokio::test]
    async fn ranges_match_the_whole_stream() {
        let (_dir, p) = write_tmp(&synth_mp3(500, false, false));
        let plan = build_plan(&p).unwrap();
        let all = read(&plan, &p, 0, plan.size()).await;
        let head = plan.head.len();
        for (off, n) in [(0, 10), (head - 3, 10), (head, 1), (all.len() - 5, 5), (1234, 4000)] {
            assert_eq!(read(&plan, &p, off as u64, n as u64).await, all[off..off + n], "{off}+{n}");
        }
    }

    #[test]
    fn pass_through() {
        for (name, data) in [
            ("has info", synth_mp3(500, false, true)),
            ("too short", synth_mp3(10, false, false)),
            ("not mp3", b"hello".repeat(1000)),
            ("empty", Vec::new()),
            ("id3 longer than file", vec![b'I', b'D', b'3', 3, 0, 0, 0x7F, 0x7F, 0x7F, 0x7F]),
        ] {
            let (_dir, p) = write_tmp(&data);
            let plan = build_plan(&p).unwrap();
            assert!(!plan.fixed && plan.size() == data.len() as u64, "{name}");
        }
    }

    #[test]
    fn vbr_gets_xing_with_toc() {
        let mut data = Vec::new();
        for i in 0..400 {
            let index = 3 + i % 3;
            let mut fr = vec![0u8; 144 * BITRATE1[index] * 1000 / 44100];
            fr[..4].copy_from_slice(&[0xFF, 0xFB, (index as u8) << 4, 0xC4]);
            data.extend(fr);
        }
        let (_dir, p) = write_tmp(&data);
        let plan = build_plan(&p).unwrap();
        assert!(plan.fixed);
        assert_eq!(&plan.head[21..25], b"Xing");
        assert_eq!(be32(&plan.head, 25), 7);
        let toc = &plan.head[37..137];
        assert!(toc.is_sorted(), "{toc:?}");
    }

    #[test]
    fn a_single_odd_frame_is_still_cbr() {
        let mut data = synth_mp3(500, false, false);
        let mut odd = vec![0u8; 182]; // 56 kbps
        odd[..4].copy_from_slice(&[0xFF, 0xFB, 0x40, 0xC4]);
        data.extend(odd);
        let (_dir, p) = write_tmp(&data);
        let plan = build_plan(&p).unwrap();
        assert_eq!(be32(&plan.head, 25), 3, "不放 TOC");
        assert_eq!(be32(&plan.head, 29), 501);
    }

    #[test]
    fn cache_follows_file_changes() {
        let (_dir, p) = write_tmp(&synth_mp3(500, false, false));
        let cache = Cache::default();
        let a = cache.get(&p).unwrap();
        assert!(Arc::ptr_eq(&a, &cache.get(&p).unwrap()));
        std::fs::write(&p, synth_mp3(600, false, false)).unwrap();
        assert!(cache.get(&p).unwrap().size() > a.size());
    }
}
