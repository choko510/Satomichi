//! 動かないときに、理由を画面に出す。何も言わずに窓が消えると、遊ぶ人には手がかりがないため。

use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

/// 途中で落ちたとき、内容を `game.exe` の隣の `error.txt` に書く。`show` なら窓でも知らせる。
pub fn watch(show: bool) {
    static TOLD: AtomicBool = AtomicBool::new(false);
    let old = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |e| {
        old(e);
        // 1つ落ちると、待っていたほかのスレッドも続けて落ちる。最初の1つが原因
        if TOLD.swap(true, Relaxed) {
            return;
        }
        let path = std::env::current_exe().unwrap_or_default().with_file_name("error.txt");
        let kept = std::fs::write(&path, format!("里道 -SATOMICHI- {}\n{e}\n", env!("CARGO_PKG_VERSION"))).is_ok();
        let more = if kept { format!("\n\n同じ内容を書いておきました：\n{}", path.display()) } else { String::new() };
        tell(&format!("続けられなくなりました。\n\n{e}{more}"), show);
    }));
}

/// 知らせの窓を出し、閉じるまで待つ。
#[cfg(windows)]
pub fn tell(text: &str, show: bool) {
    #[link(name = "user32")]
    unsafe extern "system" {
        fn MessageBoxW(owner: *const u8, text: *const u16, title: *const u16, kind: u32) -> i32;
    }
    eprintln!("{text}");
    if show {
        let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
        let (text, title) = (wide(text), wide("里道 -SATOMICHI-"));
        // 0x10 は「エラー」の印。文字列はどちらも 0 で終わり、呼び出しのあいだ生きている
        unsafe { MessageBoxW(std::ptr::null(), text.as_ptr(), title.as_ptr(), 0x10) };
    }
}
#[cfg(not(windows))]
pub fn tell(text: &str, _show: bool) {
    eprintln!("{text}");
}
