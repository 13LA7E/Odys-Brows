//! The window icon on Linux comes from the same `.ico` file the Windows build puts in the exe;
//! its entries are PNG files, which CEF can load.

/// The PNG inside `ico` that is `size` pixels wide, if there is one.
pub fn png(ico: &[u8], size: u32) -> Option<&[u8]> {
    let word = |at: usize| Some(u16::from_le_bytes(ico.get(at..at + 2)?.try_into().ok()?));
    let long = |at: usize| Some(u32::from_le_bytes(ico.get(at..at + 4)?.try_into().ok()?));
    (0..usize::from(word(4)?)).find_map(|i| {
        let entry = 6 + 16 * i;
        // A width of 0 means 256.
        let width = match *ico.get(entry)? {
            0 => 256,
            w => u32::from(w),
        };
        if width != size {
            return None;
        }
        let (length, start) = (long(entry + 8)? as usize, long(entry + 12)? as usize);
        let data = ico.get(start..start.checked_add(length)?)?;
        data.starts_with(b"\x89PNG").then_some(data)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const APP_ICON: &[u8] = include_bytes!("../../shell/constellations.ico");

    #[test]
    fn the_app_icon_has_the_sizes_the_window_needs() {
        for size in [16, 32, 256] {
            let data = png(APP_ICON, size).expect("size present");
            assert_eq!(&data[16..20], &size.to_be_bytes(), "PNG width");
        }
    }

    #[test]
    fn a_missing_size_or_a_broken_file_gives_nothing() {
        assert_eq!(png(APP_ICON, 33), None);
        assert_eq!(png(&APP_ICON[..100], 256), None);
        assert_eq!(png(b"", 32), None);
    }
}
