//! Bit-for-bit comparison tests against the C reference in `vendor/adpcm/`.
//!
//! All `unsafe` code in this repository is confined to the small FFI wrapper
//! functions (`c_encode` and `c_decode`) in this test harness.

use std::f64::consts::TAU;
use std::ffi::{c_char, c_int, c_short};

use adpcm_rs::{decode, encode, AdpcmState};

#[repr(C)]
struct CAdpcmState {
    valprev: c_short,
    index: c_char,
}

extern "C" {
    fn adpcm_coder(indata: *mut c_short, outdata: *mut c_char, len: c_int, state: *mut CAdpcmState);

    fn adpcm_decoder(
        indata: *mut c_char,
        outdata: *mut c_short,
        len: c_int,
        state: *mut CAdpcmState,
    );
}

fn c_encode(input: &[i16], state: &mut AdpcmState) -> Vec<u8> {
    assert!(state.index <= 88, "ADPCM index must be in 0..=88");
    let len = c_int::try_from(input.len()).expect("input length exceeds c_int::MAX");
    let mut output = vec![0u8; input.len().div_ceil(2)];
    let mut c_state = CAdpcmState {
        valprev: state.valprev,
        index: state.index as c_char,
    };

    // SAFETY: `input` has `len` valid `i16` elements (K&R `adpcm_coder` never
    // mutates `indata`), `output` has `ceil(len / 2)` writable bytes, and
    // `c_state` is a valid `#[repr(C)]` struct with `index` in `0..=88`.
    unsafe {
        adpcm_coder(
            input.as_ptr().cast_mut(),
            output.as_mut_ptr().cast::<c_char>(),
            len,
            &raw mut c_state,
        );
    }

    state.valprev = c_state.valprev;
    state.index = c_state.index as u8;
    output
}

fn c_decode(input: &[u8], sample_count: usize, state: &mut AdpcmState) -> Vec<i16> {
    assert!(state.index <= 88, "ADPCM index must be in 0..=88");
    assert!(
        input.len() >= sample_count.div_ceil(2),
        "input buffer too short for sample_count"
    );
    let len = c_int::try_from(sample_count).expect("sample_count exceeds c_int::MAX");
    let mut output = vec![0i16; sample_count];
    let mut c_state = CAdpcmState {
        valprev: state.valprev,
        index: state.index as c_char,
    };

    // SAFETY: `input` has at least `ceil(sample_count / 2)` readable bytes
    // (K&R `adpcm_decoder` never mutates `indata`), `output` has `sample_count`
    // writable `i16` elements, and `c_state` is valid with `index` in `0..=88`.
    unsafe {
        adpcm_decoder(
            input.as_ptr().cast_mut().cast::<c_char>(),
            output.as_mut_ptr(),
            len,
            &raw mut c_state,
        );
    }

    state.valprev = c_state.valprev;
    state.index = c_state.index as u8;
    output
}

fn assert_matches_c(signal: &[i16], initial_state: AdpcmState) {
    let mut rust_enc_state = initial_state;
    let mut c_enc_state = initial_state;
    let rust_encoded = encode(signal, &mut rust_enc_state);
    let c_encoded = c_encode(signal, &mut c_enc_state);
    assert_eq!(rust_encoded, c_encoded, "encoded bytes differ from C");
    assert_eq!(
        rust_enc_state, c_enc_state,
        "encoder final state differs from C"
    );

    let mut rust_dec_state = initial_state;
    let mut c_dec_state = initial_state;
    let rust_decoded = decode(&c_encoded, signal.len(), &mut rust_dec_state);
    let c_decoded = c_decode(&c_encoded, signal.len(), &mut c_dec_state);
    assert_eq!(rust_decoded, c_decoded, "decoded samples differ from C");
    assert_eq!(
        rust_dec_state, c_dec_state,
        "decoder final state differs from C"
    );
}

fn sine_wave(len: usize, sample_rate: f64, freq: f64, amplitude: f64) -> Vec<i16> {
    (0..len)
        .map(|i| {
            let t = i as f64 / sample_rate;
            (amplitude * (TAU * freq * t).sin()).round() as i16
        })
        .collect()
}

fn full_scale_square_wave(len: usize, half_period: usize) -> Vec<i16> {
    (0..len)
        .map(|i| {
            if (i / half_period).is_multiple_of(2) {
                i16::MAX
            } else {
                i16::MIN
            }
        })
        .collect()
}

#[test]
fn c_reference_sanity_check() {
    let silence = vec![0i16; 32];
    let mut enc_state = AdpcmState::default();
    let encoded = c_encode(&silence, &mut enc_state);
    assert_eq!(encoded.len(), 16);

    let mut dec_state = AdpcmState::default();
    let decoded = c_decode(&encoded, silence.len(), &mut dec_state);
    assert_eq!(decoded.len(), silence.len());
    assert!(decoded.iter().all(|&s| s == 0));
}

#[test]
fn silence_matches_c() {
    let signal = vec![0i16; 64];
    assert_matches_c(&signal, AdpcmState::default());
}

#[test]
fn sine_wave_matches_c() {
    let signal = sine_wave(256, 8_000.0, 440.0, 16_000.0);
    assert_matches_c(&signal, AdpcmState::default());
}

#[test]
fn full_scale_square_wave_matches_c() {
    let signal = full_scale_square_wave(128, 8);
    assert_matches_c(&signal, AdpcmState::default());
}

#[test]
fn odd_length_sine_wave_matches_c() {
    let signal = sine_wave(101, 8_000.0, 440.0, 12_000.0);
    assert_matches_c(&signal, AdpcmState::default());
}

#[test]
fn empty_input_matches_c() {
    assert_matches_c(&[], AdpcmState::default());
}

#[test]
fn nonzero_initial_state_matches_c() {
    let signal = sine_wave(80, 8_000.0, 1_000.0, 20_000.0);
    let initial = AdpcmState {
        valprev: -1234,
        index: 25,
    };
    assert_matches_c(&signal, initial);
}
