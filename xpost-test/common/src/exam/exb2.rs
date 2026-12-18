//! EXB2 inputs and independent expected responses.
//!
//! One sample invokes the engine once with the whole 8258-byte buffer.
//! Both the input and output digests include the scratch and padding.

use serde_json::{Value, json};

pub(super) const PROGRAMS: [&str; 8] = [
    "noop",
    "prime",
    "log2",
    "copy",
    "fletcher32",
    "bsort",
    "strcmp",
    "matmul",
];
// Maps have separate standalone plans. The published compute matrix stays fixed.
pub(super) const MAP_PROGRAMS: [&str; 2] = ["map_array", "map_hash"];

pub(super) fn task(program: &str) -> usize {
    PROGRAMS
        .iter()
        .chain(&MAP_PROGRAMS)
        .position(|&name| name == program)
        .expect("planned EXB2 workload")
}

pub(super) const BUF: usize = 8258;
const HEADER: usize = 64;
pub(super) const ROUNDS: u32 = 3;
pub(super) const SEED: u32 = 1;
pub(super) const ANALYSIS_VERSION: &str = "exb2-equality/nms1-v1";

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Sampling {
    pub(super) runs: i32,
    pub(super) samples: i32,
}

impl Sampling {
    pub(super) const MEDIUM: Self = Self {
        runs: 2,
        samples: 1,
    };
    pub(super) const FULL: Self = Self {
        runs: 5,
        samples: 100,
    };
    pub(super) const SCALE: Self = Self {
        runs: 3,
        samples: 5,
    };

    pub(super) fn name(self) -> &'static str {
        match self {
            Self::MEDIUM => "medium",
            Self::FULL => "full",
            _ => "scale",
        }
    }
}

struct Vector<'a> {
    n: u32,
    input: &'a [u8],
    scratch: &'a [u8],
    result: [u32; 2],
    digest: u32,
}

// Tasks 0 through 6 use tests/exb2-host-vectors.md at Gitea b7af1ff.
const VECTORS: [Vector<'static>; 8] = [
    Vector {
        n: 0,
        input: &[],
        scratch: &[],
        result: [0, 0],
        digest: 0x91efd7d5,
    },
    Vector {
        n: 19,
        input: &[],
        scratch: &[],
        result: [8, 19],
        digest: 0x91efb91a,
    },
    Vector {
        n: 4,
        input: b"\0\0\0\0\x01\0\0\0\x04\0\0\0\xff\0\0\0",
        scratch: &[],
        result: [9, 0x48a],
        digest: 0x91fe55a4,
    },
    Vector {
        n: 4,
        input: b"\x44\x20\x82\x3c",
        scratch: b"\x44\x20\x82\x3c",
        result: [4, 0],
        digest: 0x91efe859,
    },
    Vector {
        n: 3,
        input: b"\x01\x02\x03",
        scratch: &[],
        result: [0x04050204, 0],
        digest: 0x199d264a,
    },
    Vector {
        n: 4,
        input: b"\x08\0\0\0\x02\0\0\0\x01\0\0\0\x08\0\0\0",
        scratch: b"\x01\0\0\0\x02\0\0\0\x08\0\0\0\x08\0\0\0",
        result: [1, 8],
        digest: 0x91efbaee,
    },
    Vector {
        n: 4,
        input: b"abcz\0abdz\0",
        scratch: &[],
        result: [u32::MAX, 3],
        digest: 0x664ce84e,
    },
    Vector {
        n: 2,
        input: b"\x01\0\0\0\x02\0\0\0\x03\0\0\0\x04\0\0\0\x05\0\0\0\x06\0\0\0\x07\0\0\0\x08\0\0\0",
        scratch: b"\x13\0\0\0\x16\0\0\0\x2b\0\0\0\x32\0\0\0",
        result: [19, 50],
        digest: 0x91eee432,
    },
];

fn buffers(task: usize, vector: &Vector<'_>) -> (Vec<u8>, Vec<u8>) {
    let mut request = vec![0xcc; BUF];
    request[..HEADER].fill(0);
    request[..8].copy_from_slice(b"EXB2\x02\0\x40\0");
    let fields = [
        task as u32,
        vector.n,
        ROUNDS,
        0,
        SEED,
        vector.input.len() as u32,
        vector.scratch.len() as u32,
        u32::MAX,
    ];
    for (out, field) in request[8..40].chunks_exact_mut(4).zip(fields) {
        out.copy_from_slice(&field.to_le_bytes());
    }
    let scratch = HEADER + vector.input.len();
    request[HEADER..scratch].copy_from_slice(vector.input);
    request[scratch..scratch + vector.scratch.len()].fill(0xa5);
    let mut expected = request.clone();
    for (out, field) in expected[36..56].chunks_exact_mut(4).zip([
        0,
        ROUNDS,
        vector.result[0],
        vector.result[1],
        vector.digest,
    ]) {
        out.copy_from_slice(&field.to_le_bytes());
    }
    expected[scratch..scratch + vector.scratch.len()].copy_from_slice(vector.scratch);
    (request, expected)
}

pub(super) fn conditions(sampling: Sampling, programs: &[&str]) -> Value {
    let workloads = programs.iter().map(|&program| {
        let task = task(program);
        let vector = &VECTORS[task];
        let (request, expected) = buffers(task, vector);
        let mut input = json!({ "program": program, "task": task, "n": vector.n, "seed": SEED, "variant": 0,
            "batch_count": ROUNDS, "input_bytes": vector.input.len(), "scratch_bytes": vector.scratch.len(),
            "request_sha256": crate::db::protocol::digest(&request),
            "response_sha256": crate::db::protocol::digest(&expected),
            "expected_status": 0, "expected_completed": ROUNDS, "expected_result": vector.result,
            "expected_digest": vector.digest,
        });
        // Preserve existing medium workload identities for resume.
        if sampling != Sampling::MEDIUM {
            input["sampling"] = json!({ "runs": sampling.runs, "samples_per_run": sampling.samples });
            input["analysis_version"] = json!(ANALYSIS_VERSION);
        }
        input
    }).collect::<Vec<_>>();
    json!({ "buffer_bytes": BUF, "header_bytes": HEADER, "workloads": workloads,
        "runs_per_program": sampling.runs, "samples_per_run": sampling.samples,
        "batches_per_program": sampling.runs * sampling.samples })
}

pub(super) fn request(task: usize) -> (u32, Vec<u8>, Vec<u8>) {
    let vector = &VECTORS[task];
    let (input, expected) = buffers(task, vector);
    (vector.n, input, expected)
}

pub(super) fn requests(program: &str, sampling: Sampling) -> Vec<(u32, Vec<u8>, Vec<u8>)> {
    if MAP_PROGRAMS.contains(&program) {
        let sizes: &[u32] = if sampling == Sampling::SCALE {
            &[8, 32, 128]
        } else {
            &[32]
        };
        return sizes
            .iter()
            .flat_map(|&n| [false, true].map(|write| map_request(program, n, write)))
            .collect();
    }
    if sampling != Sampling::SCALE || program == "noop" {
        return vec![request(task(program))];
    }
    let sizes = match program {
        "prime" => [19, 64, 127],
        "log2" => [4, 16, 64],
        "copy" => [4, 64, 256],
        "fletcher32" => [3, 31, 127],
        "bsort" => [4, 12, 24],
        "strcmp" => [4, 32, 128],
        "matmul" => [2, 4, 8],
        _ => unreachable!("unknown EXB2 workload"),
    };
    sizes
        .into_iter()
        .map(|size| scale_request(program, size))
        .collect()
}

pub(super) fn operation(program: &str, input: &[u8]) -> Option<&'static str> {
    MAP_PROGRAMS.contains(&program).then(|| match input[20] {
        0 => "read",
        1 => "write",
        _ => unreachable!("unexpected map variant"),
    })
}

fn map_request(program: &str, n: u32, write: bool) -> (u32, Vec<u8>, Vec<u8>) {
    // All selected sizes visit each key equally often. The last write to key k is n + 3 + k.
    assert!(n > 0 && n <= 128 && n % 8 == 0);
    let result = if write {
        [n * (n + 21) / 2, 204 + 36 * (n + 2)]
    } else {
        [36 * (n / 8), 204]
    };
    let digest = (0..ROUNDS).fold(SEED ^ 0x811c9dc5, |digest, round| {
        (digest.rotate_left(5) ^ result[0]).wrapping_add(result[1] ^ round ^ 0x9e3779b9)
    });
    let (mut input, mut expected) = buffers(
        task(program),
        &Vector {
            n,
            input: &[],
            scratch: &[],
            result,
            digest,
        },
    );
    input[20] = u8::from(write);
    expected[20] = input[20];
    (n, input, expected)
}

fn scale_request(program: &str, n: usize) -> (u32, Vec<u8>, Vec<u8>) {
    let word_bytes = |words: &[u32]| {
        words
            .iter()
            .flat_map(|word| word.to_le_bytes())
            .collect::<Vec<_>>()
    };
    let bytes = |n| {
        (0..n)
            .map(|index| ((index * 41 + 17) % 251) as u8)
            .collect::<Vec<_>>()
    };
    let (input, scratch, result) = match program {
        "prime" => {
            let primes = (2..=n)
                .filter(|&p| (2..p).all(|factor| p % factor != 0))
                .collect::<Vec<_>>();
            (
                vec![],
                vec![],
                [primes.len() as u32, *primes.last().unwrap() as u32],
            )
        }
        "log2" => {
            let words = (0..n as u32)
                .map(|i| (i * 61 + 3).rotate_left(i % 7))
                .collect::<Vec<_>>();
            let (sum, hash) = words
                .iter()
                .enumerate()
                .fold((0, 0u32), |(sum, hash), (i, word)| {
                    let log = word.ilog2();
                    (sum + log, hash.rotate_left(5) ^ (log + i as u32))
                });
            (word_bytes(&words), vec![], [sum, hash])
        }
        "copy" => (bytes(n), bytes(n), [n as u32, 0]),
        "fletcher32" => {
            let input = bytes(n);
            let (low, high) = input.chunks(2).fold((0u64, 0u64), |(a, b), word| {
                let next = a + u64::from(u16::from_le_bytes([word[0], *word.get(1).unwrap_or(&0)]));
                (next, b + next)
            });
            let fold = |value| 1 + ((value - 1) % 65535) as u32;
            (input, vec![], [(fold(high) << 16) | fold(low), 0])
        }
        "bsort" => {
            let words = (1..=n as u32).rev().map(|i| i * 17).collect::<Vec<_>>();
            let mut sorted = words.clone();
            sorted.sort_unstable();
            (
                word_bytes(&words),
                word_bytes(&sorted),
                [sorted[0], sorted[n - 1]],
            )
        }
        "strcmp" => {
            let mut left = vec![b'a'; n];
            let mut right = left.clone();
            right[n - 1] = b'b';
            left.push(0);
            right.push(0);
            left.extend(right);
            (left, vec![], [u32::MAX, n as u32])
        }
        "matmul" => {
            let left = (0..n * n)
                .map(|i| ((i * 3 + 1) % 29) as u32)
                .collect::<Vec<_>>();
            let right = (0..n * n)
                .map(|i| ((i * 7 + 5) % 31) as u32)
                .collect::<Vec<_>>();
            let output = (0..n * n)
                .map(|i| {
                    (0..n)
                        .map(|k| left[i / n * n + k] * right[k * n + i % n])
                        .sum::<u32>()
                })
                .collect::<Vec<_>>();
            let result = [output[0], output[n * n - 1]];
            let mut input = word_bytes(&left);
            input.extend(word_bytes(&right));
            (input, word_bytes(&output), result)
        }
        _ => unreachable!("unscalable EXB2 workload"),
    };
    let digest = (0..ROUNDS).fold(SEED ^ 0x811c9dc5, |digest, round| {
        (digest.rotate_left(5) ^ result[0]).wrapping_add(result[1] ^ round ^ 0x9e3779b9)
    });
    let vector = Vector {
        n: n as u32,
        input: &input,
        scratch: &scratch,
        result,
        digest,
    };
    let (request, expected) = buffers(task(program), &vector);
    (vector.n, request, expected)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_sampling_changes_identity_without_changing_workload_vectors() {
        let medium = conditions(Sampling::MEDIUM, &PROGRAMS);
        let full = conditions(Sampling::FULL, &PROGRAMS);
        assert_eq!(medium["batches_per_program"], 2);
        assert_eq!(full["batches_per_program"], 500);
        assert_eq!(medium["runs_per_program"], 2);
        assert_eq!(full["runs_per_program"], 5);
        for task in 0..PROGRAMS.len() {
            let mut full_input = full["workloads"][task].as_object().unwrap().clone();
            assert_eq!(
                full_input.remove("sampling"),
                Some(json!({ "runs": 5, "samples_per_run": 100 }))
            );
            assert_eq!(
                full_input.remove("analysis_version"),
                Some(json!(ANALYSIS_VERSION))
            );
            assert_eq!(Value::Object(full_input), medium["workloads"][task]);
        }
    }

    #[test]
    fn map_vectors_agree_with_the_scale_reference() {
        for (id, name) in [(8, "map_array"), (9, "map_hash")] {
            assert_eq!(task(name), id);
            let sizes = requests(name, Sampling::SCALE);
            assert_eq!(sizes.len(), 6);
            assert_eq!(requests(name, Sampling::FULL), sizes[2..4]);
            for ((n, request, expected), (variant, sum, weighted)) in sizes.into_iter().zip([
                (0, 36u32, 204u32),
                (1, 116, 564),
                (0, 144, 204),
                (1, 848, 1428),
                (0, 576, 204),
                (1, 9536, 4884),
            ]) {
                assert_eq!(request[20], variant);
                assert_eq!(expected[20], variant);
                assert_eq!(&request[8..12], &(id as u32).to_le_bytes());
                assert_eq!(&request[12..16], &n.to_le_bytes());
                assert_eq!(&expected[44..48], &sum.to_le_bytes());
                assert_eq!(&expected[48..52], &weighted.to_le_bytes());
                assert_eq!(request[56..], expected[56..]);
            }
        }
    }

    #[test]
    fn copy_vector_separates_input_scratch_and_padding() {
        let (input, output) = buffers(3, &VECTORS[3]);
        assert_eq!(input.len(), 8258);
        assert_eq!(&input[0..8], b"EXB2\x02\0\x40\0");
        assert_eq!(&input[36..40], &[0xff; 4]);
        assert_eq!(
            &output[36..56],
            &[
                0, 0, 0, 0, 3, 0, 0, 0, 4, 0, 0, 0, 0, 0, 0, 0, 0x59, 0xe8, 0xef, 0x91
            ]
        );
        assert_eq!(
            &input[64..72],
            &[0x44, 0x20, 0x82, 0x3c, 0xa5, 0xa5, 0xa5, 0xa5]
        );
        assert_eq!(
            &output[64..72],
            &[0x44, 0x20, 0x82, 0x3c, 0x44, 0x20, 0x82, 0x3c]
        );
        assert!(output[72..].iter().all(|&b| b == 0xcc));
    }

    #[test]
    fn matmul_complete_response_matches_the_pinned_producer_fixture() {
        let (_, _, expected) = request(task("matmul"));
        assert_eq!(expected.len(), BUF);
        // libbpf-mcu v0.1.3 tests/fixtures/exb2/matmul.expected.bin.
        assert_eq!(
            crate::db::protocol::digest(&expected),
            "d120e10dd238fb672275debbc681d5fa145d2d188411ca1b219af2b19c002e60"
        );
        assert_eq!(
            &expected[96..112],
            &[19, 0, 0, 0, 22, 0, 0, 0, 43, 0, 0, 0, 50, 0, 0, 0]
        );
    }

    #[test]
    fn matrix_scale_requests_use_asymmetric_inputs_and_complete_scratch() {
        let inputs = requests("matmul", Sampling::SCALE);
        assert_eq!(inputs.iter().map(|v| v.0).collect::<Vec<_>>(), [2, 4, 8]);
        let (n, request, expected) = &inputs[1];
        let start = HEADER + 8 * (*n as usize).pow(2);
        let end = start + 4 * (*n as usize).pow(2);
        let output = expected[start..end]
            .chunks_exact(4)
            .map(|word| u32::from_le_bytes(word.try_into().unwrap()))
            .collect::<Vec<_>>();
        assert_eq!(
            output,
            [
                493, 120, 274, 428, 1261, 480, 970, 1460, 376, 579, 999, 1419, 941, 330, 680, 1030
            ]
        );
        assert_eq!(&expected[HEADER..start], &request[HEADER..start]);
        assert_eq!(&expected[end..], &request[end..]);
        assert!(!requests("noop", Sampling::SCALE).is_empty());
    }
}
