//! 安全寫回與勾選狀態 sidecar。

use std::collections::BTreeMap;
use std::fs::{self, OpenOptions, Permissions};
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Deserializer, Serialize};
use sha2::{Digest, Sha256};

use super::Error;
use super::pair::{is_vtt_name, split_ext};

/// sha256（十六進位小寫）。
pub fn hash(data: &[u8]) -> String {
    Sha256::digest(data).iter().map(|b| format!("{b:02x}")).collect()
}

fn with_name(path: &Path, f: impl FnOnce(&str, &str) -> String) -> PathBuf {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let (stem, ext) = split_ext(&name);
    path.with_file_name(f(stem, ext))
}

/// 第一次存檔的備份：`X.md` → `X.orig.md`，`X.vtt` → `X.orig.vtt`。
pub fn orig_path(transcript: &Path) -> PathBuf {
    with_name(transcript, |stem, ext| format!("{stem}.orig{ext}"))
}

/// 有初稿 `.orig` 而且內容已經不同（改過）。
pub fn was_edited(transcript: &Path) -> bool {
    match (std::fs::read(orig_path(transcript)), std::fs::read(transcript)) {
        (Ok(orig), Ok(current)) => orig != current,
        _ => false,
    }
}

/// 勾選狀態：`X.md` → `X.review.json`，`X.vtt` → `X.vtt.review.json`
/// （保留副檔名，同名的 .md 與 .vtt 才不會共用一份）。
pub fn review_path(transcript: &Path) -> PathBuf {
    let vtt = is_vtt_name(transcript);
    with_name(transcript, |stem, ext| format!("{stem}{}.review.json", if vtt { ext } else { "" }))
}

/// 檔案內容仍是 `expect_hash` 才覆寫。第一次寫入前先把磁碟上的檔案複製成 `.orig`（之後絕不覆蓋），
/// 再用同資料夾的暫存檔 + rename 寫入。回傳新內容的 hash。
pub fn save(path: &Path, data: &[u8], expect_hash: &str) -> Result<String, Error> {
    let current = fs::read(path)?;
    if hash(&current) != expect_hash {
        return Err(Error::Conflict);
    }
    let perms = fs::metadata(path)?.permissions();
    backup(&orig_path(path), &current, &perms)?;
    write_atomic(path, data, Some(perms))?;
    Ok(hash(data))
}

/// 已經有備份就不動它。寫到一半失敗會刪掉，免得殘缺的檔案之後被當成備份保留。
fn backup(path: &Path, data: &[u8], perms: &Permissions) -> std::io::Result<()> {
    let mut file = match OpenOptions::new().write(true).create_new(true).open(path) {
        Ok(f) => f,
        Err(e) if e.kind() == ErrorKind::AlreadyExists => return Ok(()),
        Err(e) => return Err(e),
    };
    let done = file
        .write_all(data)
        .and_then(|()| file.set_permissions(perms.clone()))
        .and_then(|()| file.sync_all());
    if done.is_err() {
        drop(file);
        let _ = fs::remove_file(path);
    }
    done
}

/// 透過同資料夾的暫存檔 + rename 寫入，讀者不會看到寫一半的檔。
/// `perms` 為 None 時用一般新檔的 0644。
pub fn write_atomic(path: &Path, data: &[u8], perms: Option<Permissions>) -> std::io::Result<()> {
    let dir = path.parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    // 失敗時暫存檔由 tempfile 自動刪除
    let mut tmp = tempfile::Builder::new().prefix(&format!(".{name}.tmp-")).tempfile_in(dir)?;
    tmp.write_all(data)?;
    #[cfg(unix)]
    let perms = perms.or_else(|| Some(std::os::unix::fs::PermissionsExt::from_mode(0o644)));
    if let Some(p) = perms {
        tmp.as_file().set_permissions(p)?;
    }
    tmp.as_file().sync_all()?;
    tmp.persist(path).map_err(|e| e.error)?;
    Ok(())
}

/// 使用者勾選的段落與存疑處；鍵是起始毫秒（十進位字串）。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Review {
    #[serde(default, deserialize_with = "null_as_empty")]
    pub segments: BTreeMap<String, bool>,
    #[serde(default, deserialize_with = "null_as_empty")]
    pub suspects: BTreeMap<String, bool>,
}

fn null_as_empty<'de, D: Deserializer<'de>>(d: D) -> Result<BTreeMap<String, bool>, D::Error> {
    Ok(Option::deserialize(d)?.unwrap_or_default())
}

/// 沒有或讀不懂 sidecar 就是空的。
pub fn load_review(transcript: &Path) -> Review {
    fs::read(review_path(transcript))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

pub fn save_review(transcript: &Path, review: &Review) -> std::io::Result<()> {
    let mut json = serde_json::to_vec_pretty(review)?;
    json.push(b'\n');
    write_atomic(&review_path(transcript), &json, None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn save_backs_up_once_and_detects_conflict() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("a-ver1.md");
        let orig = b"**[00:00.000]** a\n";
        fs::write(&p, orig).unwrap();
        #[cfg(unix)]
        fs::set_permissions(&p, std::os::unix::fs::PermissionsExt::from_mode(0o640)).unwrap();

        let h = save(&p, b"**[00:00.000]** b\n", &hash(orig)).unwrap();
        assert_eq!(fs::read(orig_path(&p)).unwrap(), orig);
        assert_eq!(fs::read(&p).unwrap(), b"**[00:00.000]** b\n");
        assert_eq!(hash(&fs::read(&p).unwrap()), h);
        #[cfg(unix)]
        for f in [p.clone(), orig_path(&p)] {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(fs::metadata(f).unwrap().permissions().mode() & 0o777, 0o640);
        }

        // 第二次存檔不可覆蓋備份
        save(&p, b"c\n", &h).unwrap();
        assert_eq!(fs::read(orig_path(&p)).unwrap(), orig);

        // hash 過期 → 衝突，檔案不動
        assert!(matches!(save(&p, b"d\n", &h), Err(Error::Conflict)));
        assert_eq!(fs::read(&p).unwrap(), b"c\n");

        let names: Vec<_> = fs::read_dir(dir.path()).unwrap().map(|e| e.unwrap().file_name()).collect();
        assert_eq!(names.len(), 2, "不該留下暫存檔: {names:?}");
    }

    #[test]
    fn sidecar_names() {
        assert_eq!(orig_path(Path::new("a/X-ver1.vtt")), Path::new("a/X-ver1.orig.vtt"));
        assert_eq!(orig_path(Path::new("a/X-ver1.md")), Path::new("a/X-ver1.orig.md"));
        assert_eq!(review_path(Path::new("a/X-ver1.md")), Path::new("a/X-ver1.review.json"));
        assert_eq!(review_path(Path::new("a/X-ver1.vtt")), Path::new("a/X-ver1.vtt.review.json"));
    }

    #[test]
    fn review_round_trip_matches_go_format() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("a.md");
        assert_eq!(load_review(&p), Review::default());
        let r = Review { segments: BTreeMap::from([("0".into(), true)]), ..Default::default() };
        save_review(&p, &r).unwrap();
        assert_eq!(load_review(&p), r);
        let text = fs::read_to_string(review_path(&p)).unwrap();
        assert_eq!(text, "{\n  \"segments\": {\n    \"0\": true\n  },\n  \"suspects\": {}\n}\n");
        fs::write(review_path(&p), r#"{"segments":null,"suspects":{"5":true}}"#).unwrap();
        assert_eq!(load_review(&p).suspects.len(), 1);
    }
}
