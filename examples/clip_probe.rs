fn main() {
    let mut cb = arboard::Clipboard::new().expect("clipboard");
    cb.set_text("rustpassxc-probe".to_owned()).expect("set_text");
    std::thread::sleep(std::time::Duration::from_millis(300));
    let got = cb.get_text().unwrap_or_default();
    println!("roundtrip: {got:?}");
    let _ = cb.set_text(String::new());
    println!("cleared: {:?}", cb.get_text().unwrap_or_default());
}
