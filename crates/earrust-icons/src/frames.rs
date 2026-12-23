//! Icon directories: the list of sizes an icon offers, and choosing among them.

/// One size of an icon.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Frame {
    /// The longer side in pixels.
    pub size: u32,
    pub bits_per_pixel: u16,
    /// Resource id of the image in a module, byte offset of it in an `.ico`.
    pub location: u32,
    /// Byte length of the image.
    pub len: u32,
}

/// Where a directory was read from; the entries differ in their last field.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum DirectoryKind {
    /// An `RT_GROUP_ICON` resource.
    Resource,
    /// The start of an `.ico` file.
    File,
}

/// Parses an icon directory. Truncated entries are left out.
pub(crate) fn parse_directory(data: &[u8], kind: DirectoryKind) -> Vec<Frame> {
    let u16_at = |entry: &[u8], at: usize| u16::from_le_bytes([entry[at], entry[at + 1]]);
    if data.len() < 6 || u16_at(data, 0) != 0 || u16_at(data, 2) != 1 {
        return Vec::new();
    }
    let entry_len = if kind == DirectoryKind::Resource { 14 } else { 16 };
    data[6..]
        .chunks_exact(entry_len)
        .take(usize::from(u16_at(data, 4)))
        .map(|entry| {
            // A stored 0 stands for 256.
            let side = |value: u8| if value == 0 { 256 } else { u32::from(value) };
            let low = u16_at(entry, 12);
            Frame {
                size: side(entry[0]).max(side(entry[1])),
                bits_per_pixel: match (u16_at(entry, 6), entry[2]) {
                    (0, 0) => 32,
                    (0, colors) => (8 - (colors - 1).leading_zeros()).max(1) as u16,
                    (bits, _) => bits,
                },
                location: match kind {
                    DirectoryKind::Resource => u32::from(low),
                    DirectoryKind::File => u32::from(low) | u32::from(u16_at(entry, 14)) << 16,
                },
                len: u32::from(u16_at(entry, 8)) | u32::from(u16_at(entry, 10)) << 16,
            }
        })
        .collect()
}

/// Orders frames from best to worst for drawing at `size` pixels: an exact
/// match, then the closest larger one, then the largest smaller one. Low color
/// depths lose unless the alternative is far too small.
pub(crate) fn rank_frames(frames: &mut [Frame], size: u32) {
    frames.sort_by_key(|frame| {
        let depth_cost = match frame.bits_per_pixel {
            32.. => 0,
            24..32 => 100,
            8..24 => 400,
            _ => 1200,
        };
        depth_cost + size_cost(frame.size, size)
    });
}

/// How badly an image of `native` pixels suits a request for `size` pixels.
pub(crate) fn size_cost(native: u32, size: u32) -> u32 {
    let (native, size) = (native.max(1), size.max(1));
    if native < size {
        // Scaling up blurs, so this outweighs any amount of scaling down.
        500 + 1000 * (size - native) / native
    } else {
        20 * (native - size) / size
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(size: u32, bits_per_pixel: u16) -> Frame {
        Frame { size, bits_per_pixel, location: 0, len: 0 }
    }

    fn best(frames: &[Frame], size: u32) -> Frame {
        let mut frames = frames.to_vec();
        rank_frames(&mut frames, size);
        frames[0]
    }

    #[test]
    fn prefers_exact_then_larger_then_smaller() {
        let frames = [16, 24, 32, 48, 256].map(|size| frame(size, 32));
        for (request, expected) in [(16, 16), (20, 24), (24, 24), (32, 32), (40, 48), (48, 48), (64, 256), (300, 256)] {
            assert_eq!(best(&frames, request).size, expected, "requested {request}");
        }
    }

    #[test]
    fn color_depth_matters_unless_the_size_is_hopeless() {
        assert_eq!(best(&[frame(32, 4), frame(32, 32), frame(32, 8)], 32).bits_per_pixel, 32);
        assert_eq!(best(&[frame(24, 8), frame(48, 32)], 24).size, 48);
        assert_eq!(best(&[frame(16, 32), frame(48, 8)], 48).size, 48);
    }

    #[test]
    fn parses_both_directory_kinds() {
        let entry = [0u8, 0, 0, 0, 1, 0, 32, 0, 0x10, 0x20, 0x01, 0, 7, 0];
        let mut group = vec![0, 0, 1, 0, 1, 0];
        group.extend(entry);
        let expected = Frame { size: 256, bits_per_pixel: 32, location: 7, len: 0x12010 };
        assert_eq!(parse_directory(&group, DirectoryKind::Resource), [expected]);

        let mut file = group.clone();
        file.extend([1, 0]);
        let expected = Frame { location: 0x1_0007, ..expected };
        assert_eq!(parse_directory(&file, DirectoryKind::File), [expected]);
    }

    #[test]
    fn missing_depth_is_derived_from_the_color_count() {
        let group = [0, 0, 1, 0, 1, 0, 32, 32, 16, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0];
        assert_eq!(parse_directory(&group, DirectoryKind::Resource)[0].bits_per_pixel, 4);
    }

    #[test]
    fn garbage_directories_are_empty() {
        assert!(parse_directory(&[], DirectoryKind::File).is_empty());
        assert!(parse_directory(b"MZ\x90\0\x03\0\0\0", DirectoryKind::File).is_empty());
        assert!(parse_directory(&[0, 0, 1, 0, 9, 0, 1, 2, 3], DirectoryKind::File).is_empty());
    }
}
