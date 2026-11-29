//! Runs a .tflite model on one backend, reports latency, and optionally
//! checks its outputs against the CPU.
//!
//! marathon-nn-bench MODEL [--backend cpu|gpu] [--fp16] [--threads N]
//!                         [--runs N] [--input RAW] [--compare] [--top K]
#![allow(
    clippy::print_stdout,
    clippy::print_stderr,
    reason = "command-line tool"
)]

use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Instant;

use marathon_nn::{Backend, ElementType, Interpreter};

struct Args {
    model: PathBuf,
    backend: Backend,
    runs: usize,
    input: Option<PathBuf>,
    compare: bool,
    top: usize,
}

fn parse() -> Result<Args, String> {
    let mut model = None;
    let mut backend = "cpu".to_owned();
    let mut fp16 = false;
    let mut threads = 4;
    let mut runs = 50;
    let mut input = None;
    let mut compare = false;
    let mut top = 0;
    let mut it = std::env::args().skip(1);
    while let Some(a) = it.next() {
        let mut value = || it.next().ok_or_else(|| format!("{a} needs a value"));
        match a.as_str() {
            "--backend" => backend = value()?,
            "--fp16" => fp16 = true,
            "--threads" => threads = value()?.parse().map_err(|e| format!("--threads: {e}"))?,
            "--runs" => runs = value()?.parse().map_err(|e| format!("--runs: {e}"))?,
            "--input" => input = Some(PathBuf::from(value()?)),
            "--compare" => compare = true,
            "--top" => top = value()?.parse().map_err(|e| format!("--top: {e}"))?,
            _ if model.is_none() && !a.starts_with('-') => model = Some(PathBuf::from(a)),
            _ => return Err(format!("unknown argument {a}")),
        }
    }
    let backend = match backend.as_str() {
        "cpu" => Backend::Cpu { threads },
        "gpu" => Backend::Gpu { fp16 },
        other => return Err(format!("unknown backend {other}")),
    };
    Ok(Args {
        model: model.ok_or("no model given")?,
        backend,
        runs: runs.max(1),
        input,
        compare,
        top,
    })
}

/// Deterministic test data in the tensor's natural range.
fn synthetic(len: usize, ty: ElementType) -> Vec<u8> {
    let mut x: u32 = 0x1234_5678;
    let mut next = move || {
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        x
    };
    match ty {
        ElementType::Float32 => (0..len / 4)
            .flat_map(|_| {
                #[allow(clippy::cast_precision_loss, reason = "test data")]
                let v = (next() >> 8) as f32 / 8_388_608.0 - 1.0;
                v.to_ne_bytes()
            })
            .collect(),
        _ => (0..len).map(|_| next().to_le_bytes()[0]).collect(),
    }
}

fn run_once(interp: &mut Interpreter, data: &[u8]) -> Result<Vec<f32>, String> {
    interp
        .input(0)
        .ok_or("model has no input")?
        .write(data)
        .map_err(|e| e.to_string())?;
    interp.invoke().map_err(|e| e.to_string())?;
    Ok(interp.output(0).ok_or("model has no output")?.to_f32())
}

fn top_k(v: &[f32], k: usize) -> Vec<(usize, f32)> {
    let mut idx: Vec<(usize, f32)> = v.iter().copied().enumerate().collect();
    idx.sort_by(|a, b| b.1.total_cmp(&a.1));
    idx.truncate(k);
    idx
}

fn main() -> ExitCode {
    match real_main() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("marathon-nn-bench: {e}");
            ExitCode::FAILURE
        }
    }
}

fn real_main() -> Result<(), String> {
    let args = parse()?;
    let t0 = Instant::now();
    let mut interp = Interpreter::new(&args.model, args.backend).map_err(|e| e.to_string())?;
    let init = t0.elapsed();

    let (len, ty, shape, name) = {
        let t = interp.input(0).ok_or("model has no input")?;
        (t.bytes().len(), t.element_type(), t.shape(), t.name())
    };
    println!(
        "model {} on {:?}: init {:.1} ms",
        args.model.display(),
        args.backend,
        init.as_secs_f64() * 1e3
    );
    println!(
        "input 0 {name:?} {ty:?} {shape:?}, {} inputs, {} outputs",
        interp.inputs(),
        interp.outputs()
    );
    let data = match &args.input {
        Some(p) => std::fs::read(p).map_err(|e| format!("{}: {e}", p.display()))?,
        None => synthetic(len, ty),
    };

    let first = Instant::now();
    let out = run_once(&mut interp, &data)?;
    let first = first.elapsed();
    for _ in 0..3 {
        run_once(&mut interp, &data)?;
    }
    let mut times: Vec<f64> = (0..args.runs)
        .map(|_| {
            let t = Instant::now();
            run_once(&mut interp, &data).map(|_| t.elapsed().as_secs_f64() * 1e3)
        })
        .collect::<Result<_, _>>()?;
    times.sort_by(f64::total_cmp);
    #[allow(clippy::cast_precision_loss, reason = "run counts are small")]
    let mean = times.iter().sum::<f64>() / times.len() as f64;
    println!(
        "latency over {} runs: min {:.2} ms, median {:.2} ms, mean {:.2} ms, p90 {:.2} ms (first run {:.1} ms)",
        times.len(),
        times[0],
        times[times.len() / 2],
        mean,
        times[times.len() * 9 / 10],
        first.as_secs_f64() * 1e3
    );
    if args.top > 0 {
        for (i, s) in top_k(&out, args.top) {
            println!("  class {i}: {s:.4}");
        }
    }
    if args.compare {
        let mut cpu = Interpreter::new(&args.model, Backend::Cpu { threads: 4 })
            .map_err(|e| e.to_string())?;
        let reference = run_once(&mut cpu, &data)?;
        let max_ref = reference.iter().fold(0f32, |m, v| m.max(v.abs()));
        let max_err = out
            .iter()
            .zip(&reference)
            .fold(0f32, |m, (a, b)| m.max((a - b).abs()));
        let same_top =
            top_k(&out, 1).first().map(|t| t.0) == top_k(&reference, 1).first().map(|t| t.0);
        println!(
            "against CPU: {} values, max abs diff {max_err:.5} (max |cpu| {max_ref:.4}), same top-1: {same_top}",
            reference.len()
        );
    }
    Ok(())
}
