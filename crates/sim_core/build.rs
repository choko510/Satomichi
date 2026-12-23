//! 計算のソース全体の照合値を作る。とっておいた地形（`cache.rs`）が、今の計算で作ったものかを見分けるために使う。
fn main() {
    println!("cargo:rerun-if-changed=src");
    println!("cargo:rerun-if-changed=build.rs");
    let mut files: Vec<_> = std::fs::read_dir("src").unwrap().map(|f| f.unwrap().path()).collect();
    files.sort();
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for b in files.iter().flat_map(|f| std::fs::read(f).unwrap()) {
        h = (h ^ b as u64).wrapping_mul(0x0000_0100_0000_01B3);
    }
    println!("cargo:rustc-env=SIM_SOURCE={h}");
}
