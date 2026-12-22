#![forbid(unsafe_code)]

use std::env;
use std::error::Error;
use std::fs;

use adpcm_rs::{decode, encode, AdpcmState};
use hound::{SampleFormat, WavReader, WavSpec, WavWriter};

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = env::args().collect();
    let args_refs: Vec<&str> = args.iter().map(String::as_str).collect();
    let program = args_refs.first().copied().unwrap_or("adpcm-rs");

    match args_refs.as_slice() {
        [_, "encode", input, output] => encode_file(input, output),
        [_, "decode", input, output, sample_rate] => decode_file(input, output, sample_rate),
        [_, "encode" | "decode", ..] => Err(usage(program).into()),
        [_, input, output] => round_trip(input, output),
        _ => Err(usage(program).into()),
    }
}

fn usage(program: &str) -> String {
    format!(
        "Usage:\n\
         \x20 {program} <input.wav> <output.wav>                 (encode + decode round-trip)\n\
         \x20 {program} encode <input.wav> <output.adpcm>        (encode WAV to raw ADPCM)\n\
         \x20 {program} decode <input.adpcm> <output.wav> <rate> (decode raw ADPCM to WAV)"
    )
}

fn encode_file(input_path: &str, output_path: &str) -> Result<(), Box<dyn Error>> {
    let (samples, spec) = read_mono_i16_wav(input_path)?;
    let mut state = AdpcmState::default();
    let encoded = encode(&samples, &mut state);
    fs::write(output_path, &encoded)?;

    let pcm_bytes = samples.len() * 2;
    println!(
        "Encoded {} samples ({} bytes PCM -> {} bytes ADPCM) at {} Hz -> {}",
        samples.len(),
        pcm_bytes,
        encoded.len(),
        spec.sample_rate,
        output_path
    );
    Ok(())
}

fn decode_file(
    input_path: &str,
    output_path: &str,
    sample_rate_str: &str,
) -> Result<(), Box<dyn Error>> {
    let sample_rate: u32 = sample_rate_str
        .parse()
        .map_err(|_| format!("Invalid sample rate: {sample_rate_str}"))?;
    if sample_rate == 0 {
        return Err("Sample rate must be greater than 0".into());
    }

    let encoded = fs::read(input_path)?;
    let sample_count = encoded
        .len()
        .checked_mul(2)
        .ok_or("Input file is too large")?;
    let mut state = AdpcmState::default();
    let decoded = decode(&encoded, sample_count, &mut state);

    let spec = WavSpec {
        channels: 1,
        sample_rate,
        bits_per_sample: 16,
        sample_format: SampleFormat::Int,
    };
    write_wav(output_path, spec, &decoded)?;

    println!(
        "Decoded {} bytes ADPCM -> {} samples at {} Hz -> {}",
        encoded.len(),
        decoded.len(),
        sample_rate,
        output_path
    );
    Ok(())
}

fn round_trip(input_path: &str, output_path: &str) -> Result<(), Box<dyn Error>> {
    let (samples, spec) = read_mono_i16_wav(input_path)?;

    let mut enc_state = AdpcmState::default();
    let encoded = encode(&samples, &mut enc_state);

    let mut dec_state = AdpcmState::default();
    let decoded = decode(&encoded, samples.len(), &mut dec_state);

    write_wav(output_path, spec, &decoded)?;

    println!(
        "Processed {} samples ({} bytes encoded) -> {}",
        samples.len(),
        encoded.len(),
        output_path
    );
    match calculate_snr_db(&samples, &decoded) {
        Some(snr) if snr.is_infinite() && snr.is_sign_positive() => {
            println!("SNR: inf dB (exact match)");
        }
        Some(snr) if snr.is_infinite() => {
            println!("SNR: -inf dB (zero signal with nonzero noise)");
        }
        Some(snr) => println!("SNR: {snr:.2} dB"),
        None => println!("SNR: N/A (empty input or length mismatch)"),
    }

    Ok(())
}

fn read_mono_i16_wav(path: &str) -> Result<(Vec<i16>, WavSpec), Box<dyn Error>> {
    let mut reader = WavReader::open(path)?;
    let spec = reader.spec();
    if spec.channels != 1 || spec.bits_per_sample != 16 || spec.sample_format != SampleFormat::Int {
        return Err(format!(
            "Expected 16-bit signed mono PCM WAV, got {} ch, {}-bit {:?}",
            spec.channels, spec.bits_per_sample, spec.sample_format
        )
        .into());
    }

    let samples: Vec<i16> = reader.samples::<i16>().collect::<Result<_, _>>()?;
    Ok((samples, spec))
}

fn write_wav(path: &str, spec: WavSpec, samples: &[i16]) -> Result<(), Box<dyn Error>> {
    let mut writer = WavWriter::create(path, spec)?;
    for &sample in samples {
        writer.write_sample(sample)?;
    }
    writer.finalize()?;
    Ok(())
}

fn calculate_snr_db(original: &[i16], decoded: &[i16]) -> Option<f64> {
    if original.is_empty() || original.len() != decoded.len() {
        return None;
    }

    let signal_energy: f64 = original
        .iter()
        .map(|&s| {
            let x = f64::from(s);
            x * x
        })
        .sum();
    let noise_energy: f64 = original
        .iter()
        .zip(decoded.iter())
        .map(|(&o, &d)| {
            let err = f64::from(o) - f64::from(d);
            err * err
        })
        .sum();

    if noise_energy == 0.0 {
        return Some(f64::INFINITY);
    }
    if signal_energy == 0.0 {
        return Some(f64::NEG_INFINITY);
    }

    Some(10.0 * (signal_energy / noise_energy).log10())
}
