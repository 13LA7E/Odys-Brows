//! "Save as picture" (Q-06): writes a captured page into the downloads folder.

use base64::Engine as _;
use std::path::{Path, PathBuf};

pub struct Saved {
    pub path: PathBuf,
    pub bytes: i64,
    /// The page was longer than a picture can be.
    pub cut: bool,
}

/// `answer` is what the engine sent: `{"data": "<base64 JPEG>"}` or an error.
pub fn save(answer: &str, title: &str, dir: &Path) -> Result<Saved, String> {
    let failed = || "The page could not be captured.".to_string();
    let answer: serde_json::Value = serde_json::from_str(answer).map_err(|_| failed())?;
    let data = answer["data"].as_str().ok_or_else(failed)?;
    let jpeg = base64::engine::general_purpose::STANDARD
        .decode(data)
        .map_err(|_| failed())?;
    let title: String = title.split_whitespace().collect::<Vec<_>>().join(" ");
    let title: String = title.chars().take(80).collect();
    let name = if title.is_empty() { "Page" } else { &title };
    let path = segdl::unique_path(dir, &format!("{name}.jpg"));
    std::fs::write(&path, &jpeg).map_err(|e| format!("Not saved: {e}"))?;
    Ok(Saved {
        path,
        bytes: i64::try_from(jpeg.len()).unwrap_or(0),
        cut: height(&jpeg).is_some_and(|h| f64::from(h) >= engine_cef::SHARP_MAX_HEIGHT),
    })
}

/// The height written in a JPEG's frame header.
fn height(jpeg: &[u8]) -> Option<u16> {
    let mut at = 2;
    loop {
        let head = jpeg.get(at..at + 7)?;
        if head[0] != 0xFF {
            return None;
        }
        // SOF0 to SOF15, without the three markers in between that are something else.
        if matches!(head[1], 0xC0..=0xCF) && !matches!(head[1], 0xC4 | 0xC8 | 0xCC) {
            return Some(u16::from_be_bytes([head[5], head[6]]));
        }
        at += 2 + usize::from(u16::from_be_bytes([head[2], head[3]]));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_gets_the_pages_name_and_says_when_it_is_cut() {
        let dir = std::env::temp_dir().join(format!("ody-picture-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let jpeg = |h: u16| {
            let [a, b] = h.to_be_bytes();
            let bytes = [
                0xFF, 0xD8, 0xFF, 0xE0, 0, 4, 1, 2, 0xFF, 0xC0, 0, 11, 8, a, b, 0, 9, 1, 0, 0, 0,
            ];
            let data = base64::engine::general_purpose::STANDARD.encode(bytes);
            format!("{{\"data\":\"{data}\"}}")
        };
        let one = save(&jpeg(900), " A / story\n", &dir).unwrap();
        assert_eq!(one.path.file_name().unwrap(), "A _ story.jpg");
        assert!(!one.cut);
        let two = save(&jpeg(16_000), "", &dir).unwrap();
        assert!(two.cut);
        assert!(save("{\"error\":\"x\"}", "", &dir).is_err());
        assert!(save("no", "", &dir).is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
