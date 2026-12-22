#![forbid(unsafe_code)]

//! IMA/DVI ADPCM codec (4-bit) library.
//!
//! Port of the classic 1992 Intel/DVI ADPCM reference implementation by Jack
//! Jansen (CWI, Amsterdam), kept in `vendor/adpcm/` for bit-for-bit comparison
//! tests.

/// Step-index adjustment table indexed by a 4-bit ADPCM code (`0..=15`).
const INDEX_TABLE: [i8; 16] = [-1, -1, -1, -1, 2, 4, 6, 8, -1, -1, -1, -1, 2, 4, 6, 8];

/// Standard IMA/DVI 89-entry quantizer step-size table (matching `vendor/adpcm/adpcm.c`).
#[rustfmt::skip]
const STEP_SIZE_TABLE: [i32; 89] = [
    7, 8, 9, 10, 11, 12, 13, 14, 16, 17,
    19, 21, 23, 25, 28, 31, 34, 37, 41, 45,
    50, 55, 60, 66, 73, 80, 88, 97, 107, 118,
    130, 143, 157, 173, 190, 209, 230, 253, 279, 307,
    337, 371, 408, 449, 494, 544, 598, 658, 724, 796,
    876, 963, 1060, 1166, 1282, 1411, 1552, 1707, 1878, 2066,
    2272, 2499, 2749, 3024, 3327, 3660, 4026, 4428, 4871, 5358,
    5894, 6484, 7132, 7845, 8630, 9493, 10442, 11487, 12635, 13899,
    15289, 16818, 18500, 20350, 22385, 24623, 27086, 29794, 32767,
];

const MAX_STEP_INDEX: usize = STEP_SIZE_TABLE.len() - 1;

/// Codec state carried between calls to [`encode`] or [`decode`].
///
/// Both the encoder and decoder track the previously predicted 16-bit PCM
/// sample and the current index into the 89-entry IMA step-size table.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct AdpcmState {
    /// Previously predicted PCM output value (`-32768..=32767`).
    pub valprev: i16,
    /// Current index into the step-size table (`0..=88`).
    pub index: u8,
}

fn update_index(index: usize, code: u8) -> usize {
    let delta = isize::from(INDEX_TABLE[usize::from(code & 0x0f)]);
    (index as isize + delta).clamp(0, MAX_STEP_INDEX as isize) as usize
}

/// Encodes 16-bit signed mono PCM samples into packed 4-bit IMA/DVI ADPCM bytes.
///
/// # Format (matching `vendor/adpcm/adpcm.c`)
/// - Each input sample produces one 4-bit nibble (sign bit in bit 3, magnitude
///   in bits `0..=2`).
/// - Two nibbles are packed per byte, **high nibble first**: sample 0 goes in
///   bits `4..=7`, sample 1 goes in bits `0..=3`, and so on.
/// - If `input.len()` is odd, the final byte stores the last nibble in bits
///   `4..=7` and `0` in bits `0..=3`.
/// - The output length is always `input.len().div_ceil(2)`.
/// - `state` is updated in place to reflect the predictor and step index after
///   the last sample (and left unchanged when `input` is empty).
///
/// # Panics
/// Panics if `state.index > 88`.
pub fn encode(input: &[i16], state: &mut AdpcmState) -> Vec<u8> {
    let mut index = usize::from(state.index);
    assert!(index <= MAX_STEP_INDEX, "ADPCM index must be in 0..=88");

    let mut valpred = i32::from(state.valprev);
    let mut step = STEP_SIZE_TABLE[index];
    let mut output = Vec::with_capacity(input.len().div_ceil(2));
    let mut output_byte: u8 = 0;
    let mut high_nibble = true;

    for &sample in input {
        // Step 1: compute signed difference from the previous prediction.
        let mut diff = i32::from(sample) - valpred;
        let sign: u8 = if diff < 0 {
            diff = -diff;
            8
        } else {
            0
        };

        // Step 2: quantize difference into a 3-bit magnitude and accumulate
        // the reconstructed step delta (`vpdiff`). Uses shifts and adds so
        // rounding matches the C reference bit for bit.
        let mut code: u8 = 0;
        let mut vpdiff = step >> 3;

        if diff >= step {
            code = 4;
            diff -= step;
            vpdiff += step;
        }
        step >>= 1;
        if diff >= step {
            code |= 2;
            diff -= step;
            vpdiff += step;
        }
        step >>= 1;
        if diff >= step {
            code |= 1;
            vpdiff += step;
        }

        // Step 3 & 4: update predictor and clamp to signed 16-bit range.
        if sign != 0 {
            valpred -= vpdiff;
        } else {
            valpred += vpdiff;
        }
        valpred = valpred.clamp(i32::from(i16::MIN), i32::from(i16::MAX));

        // Step 5: combine sign and magnitude, then advance the step index.
        code |= sign;
        index = update_index(index, code);
        step = STEP_SIZE_TABLE[index];

        // Step 6: pack two 4-bit codes per byte, high nibble first.
        if high_nibble {
            output_byte = code << 4;
        } else {
            output.push(output_byte | (code & 0x0f));
        }
        high_nibble = !high_nibble;
    }

    // Flush the trailing high nibble with a zero low nibble for odd lengths.
    if !high_nibble {
        output.push(output_byte);
    }

    state.valprev = valpred as i16;
    state.index = index as u8;
    output
}

/// Decodes packed 4-bit IMA/DVI ADPCM bytes into `sample_count` 16-bit PCM samples.
///
/// # Format (matching `vendor/adpcm/adpcm.c`)
/// - Nibbles are read **high nibble first** from each byte: bits `4..=7` first,
///   then bits `0..=3`.
/// - If `sample_count` is odd, the low nibble of the last byte is ignored.
/// - `state` is updated in place to reflect the predictor and step index after
///   the last decoded sample (and left unchanged when `sample_count` is 0).
///
/// # Panics
/// Panics if `state.index > 88` or if `input.len() < sample_count.div_ceil(2)`.
pub fn decode(input: &[u8], sample_count: usize, state: &mut AdpcmState) -> Vec<i16> {
    let mut index = usize::from(state.index);
    assert!(index <= MAX_STEP_INDEX, "ADPCM index must be in 0..=88");
    assert!(
        input.len() >= sample_count.div_ceil(2),
        "input buffer too short for sample_count"
    );

    let mut valpred = i32::from(state.valprev);
    let mut step = STEP_SIZE_TABLE[index];
    let mut output = Vec::with_capacity(sample_count);

    for i in 0..sample_count {
        // Step 1: unpack the next 4-bit code (high nibble first).
        let byte = input[i / 2];
        let code = if i.is_multiple_of(2) {
            (byte >> 4) & 0x0f
        } else {
            byte & 0x0f
        };

        // Step 2: compute the next step index (applied after computing vpdiff).
        index = update_index(index, code);

        // Step 3: split into sign bit and 3-bit magnitude.
        let sign = code & 8;
        let magnitude = code & 7;

        // Step 4: reconstruct the difference and update the predictor.
        let mut vpdiff = step >> 3;
        if magnitude & 4 != 0 {
            vpdiff += step;
        }
        if magnitude & 2 != 0 {
            vpdiff += step >> 1;
        }
        if magnitude & 1 != 0 {
            vpdiff += step >> 2;
        }

        if sign != 0 {
            valpred -= vpdiff;
        } else {
            valpred += vpdiff;
        }

        // Step 5: clamp output to signed 16-bit range.
        valpred = valpred.clamp(i32::from(i16::MIN), i32::from(i16::MAX));

        // Step 6 & 7: update step size and emit sample.
        step = STEP_SIZE_TABLE[index];
        output.push(valpred as i16);
    }

    state.valprev = valpred as i16;
    state.index = index as u8;
    output
}
