//! The chips' answers to register reads: frames of `AA 55`, the register's 4 bytes, the chip's
//! address, the register's address, then a CRC5 in the low bits of the last byte (9 bytes), or
//! two more bytes before it (11 bytes).

/// A register's value as one chip answered it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Frame {
    pub value: u32,
    /// The chip's address on the chain.
    pub chip: u8,
    /// The register's address.
    pub register: u8,
    /// Whether the frame's CRC5 holds.
    pub crc: bool,
}

/// The CRC5 of the chips' frames (polynomial x⁵ + x² + 1, from all ones), over whole bytes; over
/// a frame with its CRC it is 0.
pub fn crc5(data: &[u8]) -> u8 {
    let mut crc: u8 = 0x1F;
    for &byte in data {
        let mut byte = byte;
        for _ in 0..8 {
            let bit = (byte >> 7) & 1;
            byte <<= 1;
            let new_bit = ((crc >> 4) ^ bit) & 1;
            crc = (((crc << 1) | new_bit) ^ (new_bit << 2)) & 0x1F;
        }
    }
    crc
}

/// The bytes of a hex string (checked by the report's parse).
pub fn bytes(hex: &str) -> Vec<u8> {
    (0..hex.len() / 2)
        .filter_map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).ok())
        .collect()
}

/// The frames of an answer, `length` bytes each; `None` when it is not made of them.
pub fn frames(answer: &[u8], length: u8) -> Option<Vec<Frame>> {
    let length = usize::from(length);
    if length < 9 || answer.is_empty() || !answer.len().is_multiple_of(length) {
        return None;
    }
    answer
        .chunks(length)
        .map(|f| {
            (f[0] == 0xAA && f[1] == 0x55).then(|| Frame {
                value: u32::from_be_bytes([f[2], f[3], f[4], f[5]]),
                chip: f[6],
                register: f[7],
                crc: crc5(&f[2..]) == 0,
            })
        })
        .collect()
}

/// The frame length of an answer: 9 or 11 when it is made of such frames, as register 0x00's
/// answer tells for a scan whose frame length is not known.
pub fn frame_length(answer: &[u8]) -> Option<u8> {
    [9u8, 11]
        .into_iter()
        .find(|&l| frames(answer, l).is_some_and(|f| f.iter().all(|f| f.crc)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_chips_frames_carry_their_crc() {
        // BM1366 chip id after reset, and a command frame (CRC5 in its last byte)
        assert_eq!(crc5(&bytes("1366000000000c")), 0);
        assert_eq!(crc5(&bytes("13700000000006")), 0);
        assert_eq!(crc5(&[0x52, 0x05, 0x00, 0x00]), 0x0A);
    }

    #[test]
    fn an_answer_splits_into_frames() {
        let one = bytes("aa551366000000000c");
        let f = frames(&one, 9).unwrap();
        assert_eq!(f.len(), 1);
        assert_eq!(f[0].value, 0x1366_0000);
        assert_eq!((f[0].chip, f[0].register, f[0].crc), (0, 0, true));
        let two = bytes("aa5513720000000017aa5513720000000017");
        assert_eq!(frames(&two, 9).unwrap().len(), 2);
        assert_eq!(frame_length(&two), Some(9));
        assert!(frames(&two, 11).is_none());
        assert!(frames(&bytes("aa5513"), 9).is_none());
        assert!(frames(&bytes("ab551366000000000c"), 9).is_none());
    }
}
