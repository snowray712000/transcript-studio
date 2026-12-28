//! 提供音檔，讓瀏覽器的跳轉時間符合實際時間。自 sermon-proof 的 `internal/audio`（Go）移植。
//!
//! 沒有 Xing / Info 標頭的 MP3，瀏覽器用「檔案大小 / 標稱位元率」估算長度。辨識流程產出的檔
//! （每個 frame 156 bytes、無 padding）會估短約 0.47%，17 分鐘處偏掉約 5 秒，逐字稿的時間戳
//! 全部對不準。所以提供這種檔案時在音訊 frame 前面補一個合成的標頭 frame；磁碟上的檔案不動。

mod duration;
mod mp3;
mod range;

pub use duration::duration;
pub use mp3::Cache;
#[cfg(test)]
pub use mp3::build_plan;
pub use range::serve;

#[cfg(test)]
mod testutil {
    /// n 個 MPEG1 Layer III 單聲道 48 kbps 44.1 kHz 的 frame，每個 156 bytes（無 padding），
    /// 和辨識流程的檔案一樣。`xing`：第一個 frame 放 `Info` 標記。
    pub fn synth_mp3(n: usize, id3: bool, xing: bool) -> Vec<u8> {
        let mut out = Vec::new();
        if id3 {
            out.extend([b'I', b'D', b'3', 3, 0, 0, 0, 0, 0, 10]);
            out.extend([0u8; 10]);
        }
        for i in 0..n {
            let mut fr = [0u8; 156];
            fr[..4].copy_from_slice(&[0xFF, 0xFB, 0x30, 0xC4]);
            fr[10] = i as u8;
            if xing && i == 0 {
                fr[21..25].copy_from_slice(b"Info");
            }
            out.extend(fr);
        }
        out
    }

    pub fn write_tmp(data: &[u8]) -> (tempfile::TempDir, std::path::PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("a.mp3");
        std::fs::write(&p, data).unwrap();
        (dir, p)
    }
}
