// SPDX-FileCopyrightText: 2026 Patrick Quinn
// SPDX-License-Identifier: GPL-3.0-only

//! A pipe that plays back a session in the trace format `--trace` writes:
//! `> hex` is what the host must send, `< hex` what the phone answers.

#![allow(
    clippy::panic,
    reason = "test support: a trace that does not match fails the test"
)]

use std::collections::VecDeque;
use std::io;
use std::time::Duration;

use crate::usb::{hex, Pipe};

enum Step {
    Host(Vec<u8>),
    /// `> *`: one send of anything, such as a timestamp.
    AnyHost,
    Phone(Vec<u8>),
}

pub struct Replay {
    steps: VecDeque<Step>,
}

fn unhex(s: &str) -> Vec<u8> {
    let s: String = s.split_whitespace().collect();
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap_or_else(|_| panic!("bad hex {s}")))
        .collect()
}

impl Replay {
    pub fn new(trace: &str) -> Self {
        let steps = trace
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
            .map(|l| match l.split_at(1) {
                (">", rest) if rest.trim() == "*" => Step::AnyHost,
                (">", rest) => Step::Host(unhex(rest)),
                ("<", rest) => Step::Phone(unhex(rest)),
                _ => panic!("bad trace line {l}"),
            })
            .collect();
        Self { steps }
    }

    /// The text form of one message, for building traces in tests.
    pub fn line(dir: char, bytes: &[u8]) -> String {
        format!("{dir} {}\n", hex(bytes))
    }

    pub fn assert_done(&self) {
        assert!(
            self.steps.is_empty(),
            "{} trace steps were not played",
            self.steps.len()
        );
    }
}

impl Pipe for Replay {
    fn send(&mut self, data: &[u8]) -> io::Result<()> {
        let mut data = data;
        if let Some(Step::AnyHost) = self.steps.front() {
            self.steps.pop_front();
            return Ok(());
        }
        loop {
            match self.steps.front_mut() {
                Some(Step::Host(want)) if data.is_empty() && want.is_empty() => {
                    self.steps.pop_front();
                    return Ok(());
                }
                Some(Step::Host(want)) => {
                    let n = want.len().min(data.len());
                    assert_eq!(
                        hex(&data[..n]),
                        hex(&want[..n]),
                        "the host sent other bytes"
                    );
                    want.drain(..n);
                    data = &data[n..];
                    if want.is_empty() {
                        self.steps.pop_front();
                    }
                    if data.is_empty() {
                        return Ok(());
                    }
                }
                _ => panic!(
                    "the host sent {} where the trace has the phone talk",
                    hex(data)
                ),
            }
        }
    }

    fn recv(&mut self, len: usize, _timeout: Duration) -> io::Result<Vec<u8>> {
        let mut out = Vec::with_capacity(len);
        while out.len() < len {
            let Some(Step::Phone(have)) = self.steps.front_mut() else {
                return Err(io::ErrorKind::TimedOut.into());
            };
            let n = have.len().min(len - out.len());
            out.extend(have.drain(..n));
            if have.is_empty() {
                self.steps.pop_front();
            }
        }
        Ok(out)
    }

    fn discard(&mut self) {
        if let Some(Step::Phone(_)) = self.steps.front() {
            self.steps.pop_front();
        }
    }

    fn max_packet_size(&self) -> usize {
        512
    }
}
