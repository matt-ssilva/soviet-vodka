//! Hashes every decoded byte of synthetic chunks, for comparing the AVX2,
//! SSE4.1 and scalar paths: `FAST_BCPACK_SIMD=sse41 cargo run --release --example simd_parity`.
use fast_bcpack::format::Mode;
use fast_bcpack::{decode_chunk, encode};

fn main() {
    let tables = encode::tables(1);
    let mut total = 0xcbf2_9ce4_8422_2325u64;
    for mode in Mode::ALL {
        let mut h = 0xcbf2_9ce4_8422_2325u64;
        let mut bytes = 0usize;
        for seed in 0..24u64 {
            for blocks in [1usize, 3, 7, 16, 63, 256, 1000, 4096, 16_385] {
                for chunk in [64usize, 512, 4096] {
                    let stream = encode::synthetic(mode, seed, blocks, chunk, &tables).0;
                    let out = decode_chunk(mode, &stream, blocks, &tables).unwrap();
                    bytes += out.blocks.len();
                    for &b in out.blocks.iter() {
                        h = (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3);
                    }
                }
            }
        }
        println!("{:>4} {bytes:>10} bytes {h:016x}", mode.name());
        total = (total ^ h).wrapping_mul(0x100_0000_01b3);
    }
    println!("all {total:016x}");
}
